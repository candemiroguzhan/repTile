//! Lossless native COG creation with cooperative cancellation and atomic publication.
use super::*;
use gdal::Metadata;
use std::{
    ffi::{c_char, c_void},
    time::Instant,
};

pub(super) fn validate(o: &Options) -> Result<usize> {
    ensure!(
        matches!(o.format.as_str(), "deflate" | "lzw" | "zstd"),
        "Select DEFLATE, LZW or ZSTD compression"
    );
    ensure!(
        matches!(o.tile_size, 256 | 512 | 1024),
        "Invalid COG block size"
    );
    ensure!(
        matches!(
            o.resampling.as_str(),
            "near" | "nearest" | "average" | "bilinear" | "cubic" | "lanczos"
        ),
        "Invalid overview resampling"
    );
    ensure!(
        o.output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff")),
        "Choose a .tif or .tiff destination"
    );
    ensure!(
        !o.output.exists(),
        "Destination already exists. Choose a new file."
    );
    ensure!(o.threads <= 256, "Too many compression workers");
    let src = open(&o.input)?;
    if o.mode == "reproject" {
        src.spatial_ref().context("Input needs a valid CRS")?;
        src.geo_transform().context("Input needs a geotransform")?;
        let _ = projection::reference(o.output_epsg.context("Enter an output EPSG code")?)?;
    }
    let cpu = std::thread::available_parallelism()?.get();
    Ok(if o.threads == 0 {
        cpu.min(4)
    } else {
        cpu.min(o.threads)
    })
}
struct Monitor<'a> {
    stop: &'a AtomicU8,
    emit: &'a (dyn Fn(&Progress) + Sync),
    start: Instant,
    last: Mutex<f64>,
    workers: usize,
}
unsafe extern "C" fn progress(fraction: f64, _msg: *const c_char, ptr: *mut c_void) -> i32 {
    // GDALCreateCopy is synchronous and the monitor outlives the call.
    let m = unsafe { &*ptr.cast::<Monitor<'_>>() };
    if m.stop.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut last = m.last.lock().unwrap();
        let elapsed = m.start.elapsed().as_secs_f64();
        if elapsed - *last >= 0.2 {
            *last = elapsed;
            (m.emit)(&Progress {
                zoom_total: 1000,
                zoom_done: (fraction.clamp(0., 0.999) * 1000.) as u64,
                workers: m.workers,
                elapsed,
                ..Default::default()
            });
        }
    }))
    .is_ok() as i32
}
pub(super) fn run(
    o: &Options,
    stop: &AtomicU8,
    emit: impl Fn(&Progress) + Sync,
) -> Result<Progress> {
    let workers = validate(o)?;
    let src = open(&o.input)?;
    let output = std::path::absolute(&o.output)?;
    let parent = output.parent().context("Missing destination directory")?;
    std::fs::create_dir_all(parent)?;
    let staging = tempfile::tempdir_in(parent)?;
    let path = staging.path().join("output.tif");
    let name = CString::new(path.to_str().context("Invalid output path")?)?;
    let resampling = match o.resampling.as_str() {
        "near" | "nearest" => "nearest",
        x => x,
    };
    let options = args(&format!(
        "COMPRESS={} BLOCKSIZE={} BIGTIFF=IF_SAFER NUM_THREADS={} OVERVIEWS=IGNORE_EXISTING RESAMPLING={}",
        o.format.to_ascii_uppercase(),
        o.tile_size,
        workers,
        resampling.to_ascii_uppercase()
    ));
    let monitor = Monitor {
        stop,
        emit: &emit,
        start: Instant::now(),
        last: Mutex::new(-1.),
        workers,
    };
    ensure!(stop.load(Ordering::Relaxed) == 0, "Conversion cancelled");
    // GDAL owns the destination handle until close. No native pointer escapes this call.
    unsafe {
        if o.mode == "reproject" {
            let code = o.output_epsg.context("Missing EPSG")?;
            let alpha = if src.rasterband(1)?.no_data_value().is_none()
                && src.rasterband(src.raster_count())?.color_interpretation()
                    != gdal::raster::ColorInterpretation::AlphaBand
            {
                "-dstalpha"
            } else {
                ""
            };
            let method = if resampling == "nearest" {
                "near"
            } else {
                resampling
            };
            let a = args(&format!(
                "-of GTiff -t_srs EPSG:{code} -r {method} -et 0 -wm 64 -co TILED=YES -co COMPRESS=DEFLATE -co BIGTIFF=IF_SAFER {alpha}"
            ));
            let opt = ffi::GDALWarpAppOptionsNew(pointers(&a).as_mut_ptr(), null_mut());
            ensure!(!opt.is_null(), "Invalid reprojection options");
            ffi::GDALWarpAppOptionsSetProgress(
                opt,
                Some(progress),
                std::ptr::from_ref(&monitor).cast_mut().cast(),
            );
            let dst = ffi::GDALWarp(
                name.as_ptr(),
                null_mut(),
                1,
                &mut src.c_dataset(),
                opt,
                null_mut(),
            );
            ffi::GDALWarpAppOptionsFree(opt);
            ensure!(
                !dst.is_null(),
                "Reprojection failed: {}",
                CStr::from_ptr(ffi::CPLGetLastErrorMsg()).to_string_lossy()
            );
            Dataset::from_c_dataset(dst).close()?;
        } else {
            let driver = ffi::GDALGetDriverByName(c"COG".as_ptr());
            ensure!(!driver.is_null(), "GDAL COG driver unavailable");
            let dst = ffi::GDALCreateCopy(
                driver,
                name.as_ptr(),
                src.c_dataset(),
                0,
                pointers(&options).as_mut_ptr(),
                Some(progress),
                std::ptr::from_ref(&monitor).cast_mut().cast(),
            );
            ensure!(
                !dst.is_null(),
                "COG creation failed: {}",
                CStr::from_ptr(ffi::CPLGetLastErrorMsg()).to_string_lossy()
            );
            Dataset::from_c_dataset(dst).close()?;
        }
    }
    let result = open(&path)?;
    if o.mode == "reproject" {
        ensure!(
            result.spatial_ref()?.auth_code()? as u32 == o.output_epsg.unwrap()
                && result.raster_count() >= src.raster_count(),
            "Output CRS or band verification failed"
        );
    } else {
        ensure!(
            result.metadata_item("LAYOUT", "IMAGE_STRUCTURE").as_deref() == Some("COG"),
            "GDAL did not identify a valid COG layout"
        );
        ensure!(
            result.raster_size() == src.raster_size()
                && result.raster_count() == src.raster_count(),
            "Raster dimensions changed"
        );
    }
    for i in 1..=src.raster_count() {
        ensure!(
            src.rasterband(i)?.band_type() == result.rasterband(i)?.band_type(),
            "Data type changed on band {i}"
        )
    }
    drop(result);
    ensure!(stop.load(Ordering::Relaxed) == 0, "Conversion cancelled");
    let bytes = path.metadata()?.len();
    tempfile::TempPath::try_from_path(path)?.persist_noclobber(&output)?;
    let report = Progress {
        workers,
        bytes,
        zoom_done: 1000,
        zoom_total: 1000,
        elapsed: monitor.start.elapsed().as_secs_f64(),
        ..Default::default()
    };
    emit(&report);
    Ok(report)
}

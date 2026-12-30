use anyhow::{Context, Result, ensure};
use gdal::{
    Dataset, GeoTransformEx,
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
};
use gdal_sys as ffi;
use image::{ImageFormat, Rgba, RgbaImage};
use reptile_core::*;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString},
    io::Cursor,
    path::{Path, PathBuf},
    ptr::null_mut,
};
pub fn version() -> String {
    gdal::version::version_info("RELEASE_NAME")
}
pub fn proj_version() -> String {
    let (mut major, mut minor, mut patch) = (0, 0, 0);
    // PROJ writes three integers into the supplied output slots.
    unsafe { ffi::OSRGetPROJVersion(&mut major, &mut minor, &mut patch) };
    format!("{major}.{minor}.{patch}")
}
pub fn init() {
    if let Ok(exe) = std::env::current_exe() {
        let root = exe.parent().unwrap();
        for (key, sub) in [("GDAL_DATA", "gdal-data"), ("PROJ_DATA", "proj")] {
            if root.join(sub).is_dir() {
                let _ = gdal::config::set_config_option(key, &root.join(sub).to_string_lossy());
            }
        }
    }
    for (k, v) in [
        ("GDAL_NUM_THREADS", "1"),
        ("PROJ_NETWORK", "OFF"),
        ("GDAL_VRT_ENABLE_PYTHON", "NO"),
        ("GDAL_PAM_ENABLED", "NO"),
        ("GDAL_CACHEMAX", "128"),
    ] {
        let _ = gdal::config::set_config_option(k, v);
    }
}
fn open(path: &Path) -> Result<Dataset> {
    ensure!(path.is_file(), "Select a local raster file");
    let ds = Dataset::open_ex(
        path,
        gdal::DatasetOptions {
            allowed_drivers: Some(&["GTiff", "VRT"]),
            ..Default::default()
        },
    )?;
    ensure!(ds.raster_count() > 0, "No raster bands");
    Ok(ds)
}
struct Source(Dataset);
fn args(s: &str) -> Vec<CString> {
    s.split_whitespace()
        .map(|v| CString::new(v).unwrap())
        .collect()
}
fn pointers(a: &[CString]) -> Vec<*mut i8> {
    a.iter()
        .map(|s| s.as_ptr().cast_mut())
        .chain([null_mut()])
        .collect()
}
impl RasterSource for Source {
    fn metadata(&self, stats: bool) -> Result<Value> {
        let ds = &self.0;
        let a = args(if stats { "-json -stats -hist" } else { "-json" });
        // Options live through the call. GDAL owns the returned string until VSIFree.
        let mut data: Value = unsafe {
            let opts = ffi::GDALInfoOptionsNew(pointers(&a).as_mut_ptr(), null_mut());
            ensure!(!opts.is_null(), "Invalid info options");
            let raw = ffi::GDALInfo(ds.c_dataset(), opts);
            ffi::GDALInfoOptionsFree(opts);
            ensure!(!raw.is_null(), "GDAL metadata unavailable");
            let v = serde_json::from_slice(CStr::from_ptr(raw).to_bytes());
            ffi::VSIFree(raw.cast());
            v?
        };
        if let Ok(mut s) = ds.spatial_ref() {
            s.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            data["crs"] = json!(s.name());
            data["epsg"] = json!(s.auth_code().ok());
            data["units"] = json!(if s.is_geographic() {
                s.angular_units_name()
            } else {
                s.linear_units_name()
            });
            if let Ok(gt) = ds.geo_transform() {
                let mut target = SpatialRef::from_epsg(4326)?;
                target.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
                let tr = CoordTransform::new(&s, &target)?;
                let (w, h) = ds.raster_size();
                let mut xs = vec![];
                let mut ys = vec![];
                for i in 0..=256 {
                    let f = i as f64 / 256.;
                    for (x, y) in [(f, 0.), (f, 1.), (0., f), (1., f)] {
                        let (x, y) = gt.apply(x * w as f64, y * h as f64);
                        xs.push(x);
                        ys.push(y);
                    }
                }
                let bounds = |x: &[f64], y: &[f64]| {
                    [
                        x.iter().copied().fold(f64::INFINITY, f64::min),
                        y.iter().copied().fold(f64::INFINITY, f64::min),
                        x.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        y.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    ]
                };
                data["nativeBounds"] = json!(bounds(&xs, &ys));
                if tr.transform_coords(&mut xs, &mut ys, &mut []).is_ok() {
                    let b = bounds(&xs, &ys);
                    data["bounds"] = json!(b);
                    let (l, t) = project(b[0], b[3]);
                    let (r, d) = project(b[2], b[1]);
                    data["nativeZoom"] = json!(
                        (2. * HALF / 256. / ((r - l) / w as f64).max((t - d) / h as f64))
                            .log2()
                            .round()
                            .clamp(0., 24.) as u32
                    );
                }
            }
        }
        data["statisticsMode"] = json!(if stats {
            "Requested GDAL statistics"
        } else {
            "Stored metadata only"
        });
        Ok(data)
    }
}
pub fn info(path: &Path, stats: bool) -> Result<Value> {
    let mut data = Source(open(path)?).metadata(stats)?;
    data["bytes"] = json!(path.metadata()?.len());
    data["path"] = json!(std::path::absolute(path)?);
    Ok(data)
}
mod cog;
#[cfg(windows)]
mod gpu;
pub mod obj;
fn disabled(b: &bool) -> bool {
    !*b
}
mod mesh;
pub mod models;
mod projection;
mod tiles3d;
fn warp(ds: &Dataset, b: BoundingBox, w: u32, h: u32, method: &str) -> Result<Dataset> {
    warp_to(ds, b, w, h, method, 3857)
}
fn warp_to(
    ds: &Dataset,
    b: BoundingBox,
    w: u32,
    h: u32,
    method: &str,
    epsg: u32,
) -> Result<Dataset> {
    let [l, d, r, t] = b;
    let target = if epsg == 0 {
        String::new()
    } else {
        format!("-t_srs EPSG:{epsg}")
    };
    let a = args(&format!(
        "-of MEM {target} -ts {w} {h} -te {l} {d} {r} {t} -et 0 -wm 16 -r {method} -dstalpha -wo DST_ALPHA_MAX=255 -ot Float64"
    ));
    // One owned MEM destination per operation. Borrow the source only on this thread.
    unsafe {
        let opt = ffi::GDALWarpAppOptionsNew(pointers(&a).as_mut_ptr(), null_mut());
        ensure!(!opt.is_null(), "Invalid warp options");
        let out = ffi::GDALWarp(
            c"".as_ptr(),
            null_mut(),
            1,
            &mut ds.c_dataset(),
            opt,
            null_mut(),
        );
        ffi::GDALWarpAppOptionsFree(opt);
        ensure!(
            !out.is_null(),
            "GDAL warp failed: {}",
            CStr::from_ptr(ffi::CPLGetLastErrorMsg()).to_string_lossy()
        );
        Ok(Dataset::from_c_dataset(out))
    }
}
fn pixels(
    ds: &Dataset,
    size: (usize, usize),
    mode: &str,
    scale: f64,
    offset: f64,
    range: [f64; 2],
) -> Result<RgbaImage> {
    let mut out = RgbaImage::new(size.0 as u32, size.1 as u32);
    let n = ds.raster_count();
    let alpha =
        ds.rasterband(n)?.color_interpretation() == gdal::raster::ColorInterpretation::AlphaBand;
    let read = |i| -> Result<_> {
        Ok(ds
            .rasterband(i)?
            .read_as::<f64>((0, 0), ds.raster_size(), size, None)?
            .into_shape_and_vec()
            .1)
    };
    let a = if alpha { Some(read(n)?) } else { None };
    let red = read(1)?;
    let rgb = mode == "image" && n - usize::from(alpha) >= 3;
    let green = if rgb { read(2)? } else { vec![] };
    let blue = if rgb { read(3)? } else { vec![] };
    for (i, p) in out.pixels_mut().enumerate() {
        let opacity = a.as_ref().map_or(255, |a| a[i] as u8);
        if opacity == 0 || !red[i].is_finite() {
            continue;
        }
        let h = red[i] * scale + offset;
        let [r, g, b] = match mode {
            "terrain" => terrain(h).context("Elevation outside Terrain-RGB range")?,
            "gray" | "ramp" => {
                let v = ((h - range[0]) / (range[1] - range[0]) * 255.) as u8;
                if mode == "gray" {
                    [v; 3]
                } else {
                    [v, 255 - v.abs_diff(128).saturating_mul(2), 255 - v]
                }
            }
            _ if rgb => [red[i] as u8, green[i] as u8, blue[i] as u8],
            _ => [red[i] as u8; 3],
        };
        *p = Rgba([r, g, b, opacity]);
    }
    Ok(out)
}
/// Scan only on explicit request. Report physical values after scale and offset.
pub fn elevation_range(path: &Path) -> Result<[f64; 2]> {
    let ds = open(path)?;
    ensure!(
        ds.raster_count() == 1,
        "Choose a single-band elevation raster"
    );
    let band = ds.rasterband(1)?;
    let mask = band.open_mask_band()?;
    let (w, h) = ds.raster_size();
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let scale = band.scale().unwrap_or(1.);
    let offset = band.offset().unwrap_or(0.);
    for y in (0..h).step_by(512) {
        for x in (0..w).step_by(512) {
            let origin = (x as isize, y as isize);
            let size = ((w - x).min(512), (h - y).min(512));
            let values = band.read_as::<f64>(origin, size, size, None)?;
            let valid = mask.read_as::<u8>(origin, size, size, None)?;
            for (&raw, &flag) in values.data().iter().zip(valid.data()) {
                let v = raw * scale + offset;
                if flag != 0 && v.is_finite() {
                    lo = lo.min(v);
                    hi = hi.max(v)
                }
            }
        }
    }
    ensure!(lo <= hi, "No valid elevation samples");
    Ok([lo, hi])
}
#[derive(serde::Deserialize)]
pub struct PreviewStyle {
    pub mode: String,
    pub range: [f64; 2],
}
pub fn preview(path: &Path, tile: Option<[u32; 3]>) -> Result<Vec<u8>> {
    preview_with_style(path, tile, None)
}
pub fn preview_with_style(
    path: &Path,
    tile: Option<[u32; 3]>,
    style: Option<PreviewStyle>,
) -> Result<Vec<u8>> {
    let src = open(path)?;
    let warped;
    let (ds, size) = if let Some([z, x, y]) = tile {
        ensure!(z <= 24 && x < 1 << z && y < 1 << z, "Invalid tile");
        warped = warp(
            &src,
            TileCoordinate { z, x, y }.bounds(1, 1),
            256,
            256,
            "bilinear",
        )?;
        (&warped, (256, 256))
    } else {
        let (w, h) = src.raster_size();
        let f = 384. / w.max(h) as f64;
        (
            &src,
            (
                ((w as f64 * f) as usize).max(1),
                ((h as f64 * f) as usize).max(1),
            ),
        )
    };
    let mut buf = Cursor::new(vec![]);
    let band = src.rasterband(1)?;
    if let Some(style) = style {
        ensure!(
            matches!(style.mode.as_str(), "gray" | "ramp") && style.range[0] < style.range[1],
            "Invalid elevation preview"
        );
        pixels(
            ds,
            size,
            &style.mode,
            band.scale().unwrap_or(1.),
            band.offset().unwrap_or(0.),
            style.range,
        )?
        .write_to(&mut buf, ImageFormat::Png)?;
        return Ok(buf.into_inner());
    }
    let numerical = band.band_type() != gdal::raster::GdalDataType::UInt8;
    let range = if numerical {
        let (w, h) = src.raster_size();
        let sample = band.read_as::<f64>((0, 0), (w, h), (w.min(96), h.min(96)), None)?;
        let (lo, hi) = sample
            .data()
            .iter()
            .copied()
            .filter(|v| v.is_finite() && Some(*v) != band.no_data_value())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            });
        if hi > lo {
            [lo, hi]
        } else if lo.is_finite() {
            [lo - 1., lo + 1.]
        } else {
            [0., 255.]
        }
    } else {
        [0., 255.]
    };
    pixels(
        ds,
        size,
        if numerical { "gray" } else { "image" },
        1.,
        0.,
        range,
    )?
    .write_to(&mut buf, ImageFormat::Png)?;
    Ok(buf.into_inner())
}
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::{
    Mutex,
    atomic::{AtomicU8, Ordering},
};
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ortho: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_epsg: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<models::Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obj: Option<obj::Settings>,
    pub input: PathBuf,
    pub output: PathBuf,
    pub format: String,
    pub scheme: String,
    pub tile_size: u32,
    pub min_zoom: u32,
    pub max_zoom: u32,
    pub quality: u8,
    pub lossless: bool,
    #[serde(skip_serializing_if = "disabled")]
    pub gpu: bool,
    pub threads: usize,
    pub memory_limit: usize,
    pub cache: usize,
    pub metatile: u32,
    pub skip_empty: bool,
    pub resume: bool,
    pub overwrite: bool,
    pub resampling: String,
    pub mode: String,
    pub low: f64,
    pub high: f64,
    pub background: String,
    pub transparent: bool,
    pub extent: Option<BoundingBox>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            ortho: None,
            output_epsg: None,
            placement: None,
            obj: None,
            input: PathBuf::new(),
            output: PathBuf::new(),
            format: "webp".into(),
            scheme: "xyz".into(),
            tile_size: 256,
            min_zoom: 0,
            max_zoom: 5,
            quality: 90,
            lossless: false,
            gpu: false,
            threads: 0,
            memory_limit: 2048,
            cache: 128,
            metatile: 2,
            skip_empty: true,
            resume: false,
            overwrite: false,
            resampling: "bilinear".into(),
            mode: "image".into(),
            low: 0.,
            high: 3000.,
            background: "#ffffff".into(),
            transparent: true,
            extent: None,
        }
    }
}
fn bounds(o: &Options, meta: &Value) -> Result<BoundingBox> {
    let mut b: BoundingBox = serde_json::from_value(meta["bounds"].clone())
        .context("Raster needs a valid geotransform and CRS")?;
    if let Some(e) = o.extent {
        b = [
            b[0].max(e[0]),
            b[1].max(e[1]),
            b[2].min(e[2]),
            b[3].min(e[3]),
        ]
    }
    Ok(b)
}
pub fn estimate(o: &Options) -> Result<Vec<TileGrid>> {
    ensure!(
        o.min_zoom <= o.max_zoom && o.max_zoom <= 24,
        "Choose zooms between 0 and 24 in ascending order"
    );
    let meta = info(&o.input, false)?;
    let b = bounds(o, &meta)?;
    if o.mode == "tiles3d" {
        tiles3d::intersection(o, b)?;
        return Ok((0..=o.max_zoom)
            .map(|z| {
                let n = 1u32 << z;
                TileGrid {
                    z,
                    left: 0,
                    top: 0,
                    right: n,
                    bottom: n,
                    count: u64::from(n) * u64::from(n),
                }
            })
            .collect());
    }
    if o.mode == "mesh" {
        return mesh::grids(b, o.max_zoom);
    }
    if let Some(matrix) = projection::Matrix::resolve(o, &meta, b)? {
        return (o.min_zoom..=o.max_zoom).map(|z| matrix.grid(z)).collect();
    }
    (o.min_zoom..=o.max_zoom)
        .map(|z| Ok(TileGrid::new(b, z)?))
        .collect()
}
pub fn identity(o: &Options) -> Result<Value> {
    let mut config = serde_json::to_value(o)?;
    for k in ["resume", "overwrite", "threads", "memoryLimit", "cache"] {
        config.as_object_mut().unwrap().remove(k);
    }
    if let Some(photo) = &o.ortho {
        let canonical = photo.canonicalize()?;
        let f = canonical.metadata()?;
        config["orthoIdentity"] =
            json!({"path":canonical,"bytes":f.len(),"modified":f.modified()?});
    }
    let path = o.input.canonicalize()?;
    let file = path.metadata()?;
    Ok(
        json!({"path":path,"size":file.len(),"modified":file.modified()?,"config":config,"engine":env!("CARGO_PKG_VERSION"),"gdal":version()}),
    )
}
pub fn validate(o: &Options) -> Result<usize> {
    if matches!(o.mode.as_str(), "cog" | "reproject") {
        return cog::validate(o);
    }
    if o.mode == "model" {
        return models::validate(o);
    }
    ensure!(
        !o.output.as_os_str().is_empty() && (!o.output.exists() || o.output.is_dir()),
        "Select an output directory"
    );
    ensure!(
        matches!(o.tile_size, 256 | 512)
            && matches!(o.metatile, 1 | 2 | 4 | 8)
            && o.quality <= 100
            && o.quality > 0,
        "Invalid size or quality"
    );
    ensure!(
        matches!(o.scheme.as_str(), "xyz" | "tms")
            && matches!(o.format.as_str(), "jpeg" | "webp" | "png"),
        "Invalid tile format or scheme"
    );
    ensure!(
        matches!(
            o.mode.as_str(),
            "tiles3d" | "mesh" | "terrain" | "gray" | "ramp" | "image"
        ) && o.low < o.high,
        "Invalid visualization mode or range"
    );
    ensure!(
        matches!(
            o.resampling.as_str(),
            "near" | "nearest" | "bilinear" | "cubic" | "lanczos" | "average"
        ),
        "Unsupported resampling"
    );
    ensure!(
        o.mode != "terrain" || (o.format == "png" && o.transparent),
        "Terrain-RGB requires transparent PNG"
    );
    ensure!(
        o.background.len() == 7
            && o.background.starts_with('#')
            && o.background[1..].bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid background color"
    );
    let ds = open(&o.input)?;
    ensure!(ds.raster_count() <= 4, "Select a VRT with up to four bands");
    ensure!(
        !matches!(o.mode.as_str(), "terrain" | "mesh" | "tiles3d") || ds.raster_count() == 1,
        "Terrain requires one elevation band"
    );
    ensure!(
        o.mode != "image" || ds.rasterband(1)?.band_type() == gdal::raster::GdalDataType::UInt8,
        "Select gray, ramp or terrain for numerical rasters"
    );
    ensure!(!(o.resume && o.overwrite), "Select resume or overwrite");
    ensure!(
        o.memory_limit <= 1048576 && o.cache < o.memory_limit && o.threads <= 256,
        "Invalid worker count or memory budget"
    );
    let worker = 48 + ((o.tile_size * o.metatile + 8) as usize).pow(2) * 80 / 1048576;
    let cap = (o.memory_limit - o.cache).saturating_sub(64) / worker;
    ensure!(
        cap > 0,
        "Memory budget too small for a metatile; reduce metatile size"
    );
    let cpu = std::thread::available_parallelism()?.get();
    Ok(cap
        .min(cpu)
        .min(if o.threads == 0 { cpu } else { o.threads }))
}
#[derive(Default, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub zoom_done: u64,
    pub zoom_total: u64,
    pub failed: u64,
    pub total: u64,
    pub generated: u64,
    pub skipped: u64,
    pub bytes: u64,
    pub elapsed: f64,
    pub gpu_device: Option<String>,
    pub gpu_metatiles: u64,
    pub workers: usize,
    pub z: u32,
    pub x: u32,
    pub y: u32,
    pub error: Option<String>,
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().context("Invalid output path")?;
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.persist(path)?;
    Ok(())
}
fn encode(mut img: RgbaImage, o: &Options) -> Result<Vec<u8>> {
    if !o.transparent || o.format == "jpeg" {
        let color = u32::from_str_radix(&o.background[1..], 16)?.to_be_bytes();
        for p in img.pixels_mut() {
            let a = p[3] as u32;
            for i in 0..3 {
                p[i] = ((p[i] as u32 * a + color[i + 1] as u32 * (255 - a) + 127) / 255) as u8
            }
            p[3] = 255;
        }
    }
    let mut buf = Cursor::new(vec![]);
    match o.format.as_str() {
        "webp" => {
            let enc = webp::Encoder::from_rgba(&img, img.width(), img.height());
            return Ok(if o.lossless {
                enc.encode_lossless()
            } else {
                enc.encode(o.quality as f32)
            }
            .to_vec());
        }
        "jpeg" => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, o.quality)
            .encode_image(&image::DynamicImage::ImageRgba8(img).to_rgb8())?,
        _ => img.write_to(&mut buf, ImageFormat::Png)?,
    }
    Ok(buf.into_inner())
}
fn write_tile(o: &Options, t: TileCoordinate, img: RgbaImage) -> Result<Option<u64>> {
    let y = if o.scheme == "tms" { t.flip().y } else { t.y };
    let path = o.output.join(format!("{}/{}/{}.{}", t.z, t.x, y, o.format));
    if path.exists() {
        ensure!(o.resume || o.overwrite, "Tile exists: {}", path.display());
        if o.resume
            && image::open(&path)
                .is_ok_and(|i| i.width() == o.tile_size && i.height() == o.tile_size)
        {
            return Ok(None);
        }
    }
    if o.skip_empty && img.pixels().all(|p| p[3] == 0) && !path.exists() {
        return Ok(None);
    }
    let buf = encode(img, o)?;
    atomic(&path, &buf)?;
    Ok(Some(buf.len() as u64))
}
pub fn run(o: &Options, stop: &AtomicU8, emit: impl Fn(&Progress) + Sync) -> Result<Progress> {
    if matches!(o.mode.as_str(), "cog" | "reproject") {
        return cog::run(o, stop, emit);
    }
    if o.mode == "model" {
        return models::run(o, stop, emit);
    }
    let workers = validate(o)?;
    let grids = estimate(o)?;
    let meta = info(&o.input, false)?;
    let b = bounds(o, &meta)?;
    let b = if o.mode == "tiles3d" {
        tiles3d::intersection(o, b)?
    } else {
        b
    };
    let matrix = projection::Matrix::resolve(o, &meta, b)?;
    let records = tiles3d::Contents::default();
    let id = identity(o)?;
    let marker = o.output.join("metadata.json");
    if marker.exists() {
        let old: Value = serde_json::from_slice(&std::fs::read(&marker)?)?;
        ensure!(
            old["identity"] == id,
            "Destination belongs to a different source or configuration"
        );
        ensure!(
            o.resume || o.overwrite,
            "Destination already processed. Select resume or overwrite."
        );
    } else if o.output.exists() {
        ensure!(
            o.output.read_dir()?.next().is_none(),
            "Choose an empty output folder"
        )
    }
    let file = |name: &str, value: Value| {
        atomic(&o.output.join(name), &serde_json::to_vec_pretty(&value)?)
    };
    file(
        "metadata.json",
        json!({"identity":id,"bounds":b,"raster":meta,"matrix":matrix}),
    )?;
    let mesh_layer = if o.mode == "tiles3d" {
        None
    } else if o.mode == "mesh" {
        Some(mesh::layer(&grids, b))
    } else {
        file(
            if matrix.is_some() {
                "tilematrix.json"
            } else {
                "tilejson.json"
            },
            if let Some(m) = matrix {
                json!({"matrix":m,"bounds":b,"scheme":o.scheme,"tileSize":o.tile_size,"format":o.format,"minzoom":o.min_zoom,"maxzoom":o.max_zoom,"levels":grids})
            } else {
                json!({"tilejson":"3.0.0","tiles":[format!("{{z}}/{{x}}/{{y}}.{}",o.format)],"scheme":o.scheme,"bounds":b,"minzoom":o.min_zoom,"maxzoom":o.max_zoom})
            },
        )?;
        None
    };
    unsafe { ffi::GDALSetCacheMax64((o.cache * 1048576) as i64) };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()?;
    let start = std::time::Instant::now();
    #[cfg(windows)]
    let gpu = gpu::Gpu::new(o).map(Mutex::new);
    let state = Mutex::new(Progress {
        #[cfg(windows)]
        gpu_device: gpu.as_ref().map(|g| g.lock().unwrap().name()),
        workers,
        total: grids.iter().map(|g| g.count).sum(),
        ..Default::default()
    });
    let m = if matches!(o.mode.as_str(), "mesh" | "tiles3d") {
        1
    } else {
        o.metatile
    };
    let size = o.tile_size;
    tracing::info!(workers, "Processing raster");
    let result: Result<()> = pool.install(|| {
        for g in grids {
            {
                let mut p = state.lock().unwrap();
                p.zoom_done = 0;
                p.zoom_total = g.count;
                p.z = g.z;
            }
            let nx = (g.right - g.left).div_ceil(m);
            let ny = (g.bottom - g.top).div_ceil(m);
            (0..nx as u64 * ny as u64)
                .into_par_iter()
                .try_for_each_init(
                    || open(&o.input),
                    |src, k| -> Result<()> {
                        ensure!(stop.load(Ordering::Relaxed) == 0, "Processing stopped");
                        let src = src.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
                        let x = g.left + (k % nx as u64) as u32 * m;
                        let y = g.top + (k / nx as u64) as u32 * m;
                        let w = m.min(g.right - x);
                        let h = m.min(g.bottom - y);
                        let tile = TileCoordinate { z: g.z, x, y };
                        let img = if matches!(o.mode.as_str(), "mesh" | "tiles3d") {
                            None
                        } else {
                            let mut bbox =
                                matrix.map_or_else(|| tile.bounds(w, h), |m| m.bounds(tile, w, h));
                            let margin = (bbox[2] - bbox[0]) / (w * size) as f64 * 4.;
                            for (v, d) in bbox.iter_mut().zip([-margin, -margin, margin, margin]) {
                                *v += d
                            }
                            #[cfg(windows)]
                            let accelerated = gpu.as_ref().and_then(|g| {
                                gpu::sample(
                                    g,
                                    src,
                                    bbox,
                                    w * size + 8,
                                    h * size + 8,
                                    o.output_epsg.unwrap_or(3857),
                                )
                            });
                            #[cfg(not(windows))]
                            let accelerated: Option<RgbaImage> = None;
                            if let Some(img) = accelerated {
                                state.lock().unwrap().gpu_metatiles += 1;
                                Some(img)
                            } else {
                                let warped = warp_to(
                                    src,
                                    bbox,
                                    w * size + 8,
                                    h * size + 8,
                                    if o.resampling == "nearest" {
                                        "near"
                                    } else {
                                        &o.resampling
                                    },
                                    o.output_epsg.unwrap_or(3857),
                                )?;
                                let band = src.rasterband(1)?;
                                Some(pixels(
                                    &warped,
                                    warped.raster_size(),
                                    &o.mode,
                                    band.scale().unwrap_or(1.),
                                    band.offset().unwrap_or(0.),
                                    [o.low, o.high],
                                )?)
                            }
                        };
                        for j in 0..h {
                            for i in 0..w {
                                ensure!(stop.load(Ordering::Relaxed) == 0, "Processing stopped");
                                let t = TileCoordinate {
                                    z: g.z,
                                    x: x + i,
                                    y: y + j,
                                };
                                let bytes = if let Some(img) = &img {
                                    write_tile(
                                        o,
                                        t,
                                        image::imageops::crop_imm(
                                            img,
                                            i * size + 4,
                                            j * size + 4,
                                            size,
                                            size,
                                        )
                                        .to_image(),
                                    )?
                                } else {
                                    if o.mode == "tiles3d" {
                                        tiles3d::write(
                                            src,
                                            o,
                                            t,
                                            b,
                                            &records,
                                            #[cfg(windows)]
                                            gpu.as_ref(),
                                            &state,
                                        )?
                                    } else {
                                        mesh::write(src, o, t, b)?
                                    }
                                };
                                let mut p = state.lock().unwrap();
                                if let Some(n) = bytes {
                                    p.generated += 1;
                                    p.bytes += n
                                } else {
                                    p.skipped += 1
                                }
                                p.x = t.x;
                                p.y = t.y;
                                p.zoom_done += 1;
                                p.z = t.z;
                                let now = start.elapsed().as_secs_f64();
                                if now - p.elapsed >= 0.2 {
                                    p.elapsed = now;
                                    emit(&p)
                                }
                            }
                        }
                        Ok(())
                    },
                )?;
        }
        Ok(())
    });
    let mut p = state.into_inner().unwrap();
    p.elapsed = start.elapsed().as_secs_f64();
    p.error = result.as_ref().err().map(|e| format!("{e:#}"));
    p.failed = u64::from(result.is_err() && stop.load(Ordering::Relaxed) == 0);
    emit(&p);
    file("processing-report.json", json!(p))?;
    result?;
    if o.mode == "tiles3d" {
        file("tileset.json", tiles3d::manifest(records, o.max_zoom)?)?;
    }
    if let Some(layer) = mesh_layer {
        file("layer.json", layer)?;
    }
    Ok(p)
}

#[cfg(test)]
mod encoder_tests {
    use super::*;
    #[test]
    fn quality_changes_only_lossy_encodings() -> Result<()> {
        let image = RgbaImage::from_fn(128, 128, |x, y| {
            Rgba([(x * 2) as u8, (y * 2) as u8, (x * y) as u8, 255])
        });
        for (format, lossless, changes) in [
            ("jpeg", false, true),
            ("webp", false, true),
            ("webp", true, false),
            ("png", false, false),
        ] {
            let mut options = Options {
                format: format.into(),
                quality: 10,
                lossless,
                ..Default::default()
            };
            let low = encode(image.clone(), &options)?;
            options.quality = 95;
            let high = encode(image.clone(), &options)?;
            assert_eq!(low != high, changes, "{format} lossless={lossless}");
            if changes {
                assert!(high.len() > low.len());
            }
        }
        Ok(())
    }
}

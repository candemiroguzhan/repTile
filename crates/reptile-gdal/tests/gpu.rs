#![cfg(windows)]
use gdal::{DriverManager, raster::Buffer, spatial_ref::SpatialRef};
use reptile_gdal::*;
use std::sync::atomic::AtomicU8;
#[test]
fn compare_bilinear_to_gdal() -> anyhow::Result<()> {
    init();
    let d = tempfile::tempdir()?;
    let input = d.path().join("rgb.tif");
    let mut ds = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type::<u8, _>(&input, 395, 351, 3)?;
    ds.set_geo_transform(&[500000., 1., 0., 4400000., 0., -1.])?;
    ds.set_spatial_ref(&SpatialRef::from_epsg(32636)?)?;
    for i in 1..=3 {
        let mut b = Buffer::new(
            (395, 351),
            (0..395 * 351)
                .map(|j| ((j * i * 13 + j / 395) % 256) as u8)
                .collect(),
        );
        ds.rasterband(i)?.write((0, 0), (395, 351), &mut b)?;
    }
    ds.close()?;
    let mut o = Options {
        input,
        output: d.path().join("cpu"),
        output_epsg: Some(32636),
        format: "png".into(),
        min_zoom: 2,
        max_zoom: 2,
        metatile: 2,
        resampling: "bilinear".into(),
        ..Default::default()
    };
    let stop = AtomicU8::new(0);
    run(&o, &stop, |_| {})?;
    o.gpu = true;
    o.output = d.path().join("gpu");
    let rep = run(&o, &stop, |_| {})?;
    eprintln!(
        "Device {:?}, {} metatiles",
        rep.gpu_device, rep.gpu_metatiles
    );
    if std::env::var_os("REQUIRE_CUDA").is_some() {
        assert!(rep.gpu_device.as_deref().unwrap_or("").starts_with("CUDA"));
        assert!(rep.gpu_metatiles > 0);
    }
    if std::env::var_os("REQUIRE_GPU").is_some() {
        assert!(rep.gpu_metatiles > 0)
    }
    for x in 0..4 {
        for y in 0..4 {
            let path = format!("2/{x}/{y}.png");
            let a = image::open(d.path().join("cpu").join(&path))?.into_rgba8();
            let b = image::open(o.output.join(&path))?.into_rgba8();
            for (i, (a, b)) in a.as_raw().iter().zip(b.as_raw()).enumerate() {
                assert!(
                    a.abs_diff(*b) <= u8::from(i % 4 != 3),
                    "{path} {i}: {a} vs {b}"
                );
            }
        }
    }
    Ok(())
}

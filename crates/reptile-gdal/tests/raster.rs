use anyhow::Result;
use gdal::{DriverManager, raster::ColorInterpretation, spatial_ref::SpatialRef};
use reptile_core::HALF;
use reptile_gdal::*;
use std::sync::atomic::{AtomicU8, Ordering};
#[test]
fn pipeline() -> Result<()> {
    init();
    let dir = tempfile::tempdir()?;
    let driver = DriverManager::get_driver_by_name("GTiff")?;
    for (epsg, x, y) in [
        (4326, 32., 40.),
        (3857, 0., 0.),
        (32636, 500000., 4400000.),
        (5254, 500000., 4400000.),
    ] {
        let f = dir.path().join(format!("sample {epsg}.tif"));
        let mut d = driver.create_with_band_type::<u16, _>(&f, 32, 64, 1)?;
        d.set_spatial_ref(&SpatialRef::from_epsg(epsg)?)?;
        d.set_geo_transform(&[x, 0.01, 0.002, y, 0.001, -0.02])?;
        d.rasterband(1)?.fill(500., None)?;
        drop(d);
        let v = info(&f, false)?;
        assert_eq!(v["epsg"], epsg);
        assert!(v["bounds"].is_array());
        assert!(!preview(&f, None)?.is_empty());
    }
    let input = dir.path().join("Türkiye örtü.tif");
    let mut d = driver.create_with_band_type::<u8, _>(&input, 512, 512, 4)?;
    d.set_spatial_ref(&SpatialRef::from_epsg(3857)?)?;
    let gt = [-HALF, HALF / 256., 0., HALF, 0., -HALF / 256.];
    d.set_geo_transform(&gt)?;
    for i in 1..=4 {
        d.rasterband(i)?.fill((i * 60) as f64, None)?;
    }
    d.rasterband(4)?
        .set_color_interpretation(ColorInterpretation::AlphaBand)?;
    drop(d);
    assert!(!preview(&input, Some([1, 0, 0]))?.is_empty());
    let mut o = Options {
        input,
        output: dir.path().join("out"),
        format: "png".into(),
        min_zoom: 1,
        max_zoom: 1,
        ..Default::default()
    };
    assert_eq!(estimate(&o)?[0].count, 4);
    let stop = AtomicU8::new(0);
    assert_eq!(run(&o, &stop, |_| {})?.generated, 4);
    let path = o.output.join("1/0/0.png");
    let img = image::open(&path)?.to_rgba8();
    assert_eq!(img.get_pixel(128, 128).0, [60, 120, 180, 240]);
    o.resume = true;
    std::fs::write(&path, b"corrupt")?;
    assert_eq!(run(&o, &stop, |_| {})?.skipped, 3);
    o.quality = 30;
    assert!(run(&o, &stop, |_| {}).is_err());
    o.output = dir.path().join("single");
    o.metatile = 1;
    assert_eq!(run(&o, &stop, |_| {})?.generated, 4);
    assert_eq!(img, image::open(o.output.join("1/0/0.png"))?.to_rgba8());
    stop.store(2, Ordering::Relaxed);
    assert!(run(&o, &stop, |_| {}).is_err());
    o.tile_size = 100;
    assert!(validate(&o).is_err());
    let dem = dir.path().join("elevation.tif");
    let mut d = driver.create_with_band_type::<f32, _>(&dem, 512, 512, 1)?;
    d.set_geo_transform(&gt)?;
    d.set_spatial_ref(&SpatialRef::from_epsg(3857)?)?;
    let mut band = d.rasterband(1)?;
    band.fill(-2., None)?;
    band.set_no_data_value(Some(-9999.))?;
    band.set_scale(0.5)?;
    drop(d);
    stop.store(0, Ordering::Relaxed);
    assert_eq!(elevation_range(&dem)?, [-1., -1.]);
    let bytes = preview_with_style(
        &dem,
        Some([1, 0, 0]),
        Some(PreviewStyle {
            mode: "gray".into(),
            range: [-2., 0.],
        }),
    )?;
    assert_eq!(
        image::load_from_memory(&bytes)?
            .to_rgba8()
            .get_pixel(50, 50)
            .0,
        [127, 127, 127, 255]
    );
    o.input = dem;
    o.output = dir.path().join("dem");
    o.mode = "terrain".into();
    o.tile_size = 256;
    run(&o, &stop, |_| {})?;
    assert_eq!(
        image::open(o.output.join("1/0/0.png"))?
            .to_rgba8()
            .get_pixel(1, 1)
            .0,
        [1, 134, 150, 255]
    );

    o.mode = "mesh".into();
    o.output = dir.path().join("mesh");
    o.min_zoom = 0;
    o.max_zoom = 1;
    let report = run(&o, &stop, |_| {})?;
    assert_eq!(report.generated, 10);
    let layer: serde_json::Value =
        serde_json::from_slice(&std::fs::read(o.output.join("layer.json"))?)?;
    assert_eq!(layer["available"][0][0]["endX"], 1);
    let path = o.output.join("1/0/0.terrain");
    let mut data = vec![];
    std::io::Read::read_to_end(
        &mut flate2::read::GzDecoder::new(std::fs::File::open(&path)?),
        &mut data,
    )?;
    assert_eq!(u32::from_le_bytes(data[88..92].try_into()?), 65 * 65);
    assert_eq!(f32::from_le_bytes(data[24..28].try_into()?), -1.);
    std::fs::write(&path, b"truncated")?;
    o.resume = true;
    let resumed = run(&o, &stop, |_| {})?;
    assert_eq!((resumed.generated, resumed.skipped), (1, 9));
    o.mode = "tiles3d".into();
    o.output = dir.path().join("textured");
    o.ortho = Some(dir.path().join("Türkiye örtü.tif"));
    o.extent = Some([32., 39., 33., 40.]);
    o.resume = false;
    assert_eq!(run(&o, &stop, |_| {})?.generated, 5);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(o.output.join("tileset.json"))?)?;
    assert_eq!(manifest["root"]["children"].as_array().unwrap().len(), 4);
    let glb = std::fs::read(o.output.join("0/0/0.glb"))?;
    assert_eq!(&glb[..4], b"glTF");
    assert_eq!(
        u32::from_le_bytes(glb[8..12].try_into()?) as usize,
        glb.len()
    );
    assert!(glb.windows(4).any(|w| w == b"\x89PNG"));
    o.ortho = None;
    o.output = dir.path().join("shaded");
    assert_eq!(run(&o, &stop, |_| {})?.generated, 5);
    gltf::Gltf::open(o.output.join("0/0/0.glb"))?;
    Ok(())
}

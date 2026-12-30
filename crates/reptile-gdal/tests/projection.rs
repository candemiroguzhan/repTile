use gdal::{Dataset, DriverManager, spatial_ref::SpatialRef};
use reptile_gdal::*;
use std::sync::atomic::AtomicU8;
#[test]
fn local_and_global_matrices() -> anyhow::Result<()> {
    init();
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("örnek alan.tif");
    let mut ds = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type::<u8, _>(&input, 512, 256, 1)?;
    ds.set_spatial_ref(&SpatialRef::from_epsg(32636)?)?;
    ds.set_geo_transform(&[500000., 2., 0., 4400000., 0., -2.])?;
    ds.rasterband(1)?.fill(91., None)?;
    ds.close()?;
    let stop = AtomicU8::new(0);
    let mut o = Options {
        input,
        output: dir.path().join("local"),
        format: "png".into(),
        output_epsg: Some(32636),
        min_zoom: 1,
        max_zoom: 1,
        scheme: "tms".into(),
        ..Default::default()
    };
    assert_eq!(estimate(&o)?[0].count, 2);
    assert_eq!(run(&o, &stop, |_| {})?.generated, 2);
    let img = image::open(o.output.join("1/1/1.png"))?.to_rgba8();
    assert_eq!(img.get_pixel(128, 128).0, [91, 91, 91, 255]);
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(o.output.join("tilematrix.json"))?)?;
    assert_eq!(m["matrix"]["rootSpan"], 1024.);
    o.output_epsg = Some(4326);
    o.output = dir.path().join("geo");
    o.min_zoom = 14;
    o.max_zoom = 14;
    let g = estimate(&o)?;
    assert!(g[0].left >= 1 << 14);
    assert_eq!(run(&o, &stop, |_| {})?.generated, g[0].count);
    o.output_epsg = Some(3857);
    o.output = dir.path().join("web");
    run(&o, &stop, |_| {})?;
    assert!(o.output.join("tilejson.json").exists());
    o.output_epsg = Some(5254);
    o.output = dir.path().join("tm");
    o.min_zoom = 0;
    o.max_zoom = 1;
    run(&o, &stop, |_| {})?;
    o.output_epsg = Some(999999);
    assert!(estimate(&o).is_err());
    Ok(())
}
#[test]
fn standalone_warp() -> anyhow::Result<()> {
    init();
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("yükseklik.tif");
    let mut ds = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type::<f32, _>(&input, 128, 128, 1)?;
    ds.set_spatial_ref(&SpatialRef::from_epsg(4326)?)?;
    ds.set_geo_transform(&[33., 0.0001, 0., 40., 0., -0.0001])?;
    ds.rasterband(1)?.fill(-14.625, None)?;
    ds.rasterband(1)?.set_no_data_value(Some(-9999.))?;
    ds.close()?;
    let stop = AtomicU8::new(0);
    let o = Options {
        input,
        output: dir.path().join("sonuç.tif"),
        format: "deflate".into(),
        mode: "reproject".into(),
        output_epsg: Some(32636),
        ..Default::default()
    };
    run(&o, &stop, |_| {})?;
    let dst = Dataset::open(&o.output)?;
    assert_eq!(dst.spatial_ref()?.auth_code()?, 32636);
    assert!((dst.geo_transform()?[0] - 500000.).abs() < 1.);
    let band = dst.rasterband(1)?;
    assert_eq!(band.no_data_value(), Some(-9999.));
    assert_eq!(
        band.read_as::<f32>((32, 32), (1, 1), (1, 1), None)?.data()[0],
        -14.625
    );
    assert!(run(&o, &stop, |_| {}).is_err());
    Ok(())
}

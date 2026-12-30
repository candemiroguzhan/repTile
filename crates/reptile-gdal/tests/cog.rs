use anyhow::Result;
use gdal::{Dataset, DriverManager, Metadata, spatial_ref::SpatialRef};
use reptile_gdal::{Options, init, run};
use std::sync::atomic::AtomicU8;
#[test]
fn cog_preserves_numeric_raster_and_protects_existing_output() -> Result<()> {
    init();
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("örtü veri.tif");
    let mut ds = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type::<f32, _>(&input, 1024, 768, 1)?;
    let gt = [31., 0.0001, 0., 39., 0., -0.0001];
    ds.set_geo_transform(&gt)?;
    ds.set_spatial_ref(&SpatialRef::from_epsg(4326)?)?;
    let mut band = ds.rasterband(1)?;
    band.set_no_data_value(Some(-9999.))?;
    band.fill(-17.25, None)?;
    band.set_scale(0.5)?;
    band.set_offset(24.)?;
    drop(ds);
    for codec in ["deflate", "lzw", "zstd"] {
        let opts = Options {
            mode: "cog".into(),
            format: codec.into(),
            input: input.clone(),
            output: dir.path().join(format!("yükseklik {codec}.tif")),
            tile_size: 256,
            resampling: "average".into(),
            ..Default::default()
        };
        assert!(run(&opts, &AtomicU8::new(2), |_| {}).is_err());
        assert!(!opts.output.exists());
        let report = run(&opts, &AtomicU8::new(0), |_| {})?;
        assert_eq!(report.bytes, opts.output.metadata()?.len());
        let out = Dataset::open(&opts.output)?;
        assert_eq!(
            out.metadata_item("LAYOUT", "IMAGE_STRUCTURE").as_deref(),
            Some("COG")
        );
        assert_eq!(out.geo_transform()?, gt);
        assert_eq!(out.spatial_ref()?.auth_code()?, 4326);
        let b = out.rasterband(1)?;
        assert_eq!(b.block_size(), (256, 256));
        assert!(b.overview_count()? > 0);
        assert_eq!(b.no_data_value(), Some(-9999.));
        assert_eq!(b.scale(), Some(0.5));
        assert_eq!(b.offset(), Some(24.));
        assert_eq!(
            b.read_as::<f32>((10, 10), (1, 1), (1, 1), None)?.data(),
            &[-17.25]
        );
        assert!(run(&opts, &AtomicU8::new(0), |_| {}).is_err());
    }
    Ok(())
}

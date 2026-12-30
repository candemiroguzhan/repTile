use gdal::{DriverManager, raster::Buffer, spatial_ref::SpatialRef};
fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).expect("Pass an unused output path");
    anyhow::ensure!(!std::path::Path::new(&path).exists(), "File already exists");
    let mut d = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type::<u8, _>(&path, 1024, 1024, 3)?;
    d.set_spatial_ref(&SpatialRef::from_epsg(4326)?)?;
    d.set_geo_transform(&[32., 0.001, 0., 40., 0., -0.001])?;
    for i in 1..=3 {
        let mut b = Buffer::new(
            (1024, 1024),
            (0..1024 * 1024)
                .map(|p| match i {
                    1 => (p % 1024 / 4) as u8,
                    2 => (p / 4096) as u8,
                    _ => 130,
                })
                .collect(),
        );
        d.rasterband(i)?.write((0, 0), (1024, 1024), &mut b)?;
    }
    Ok(())
}

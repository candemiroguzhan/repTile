//! Deterministic synthetic DEM for inspecting LOD transitions. Not survey data.
use gdal::{DriverManager, raster::Buffer, spatial_ref::SpatialRef};
fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).expect("Choose a new GeoTIFF path");
    anyhow::ensure!(!std::path::Path::new(&path).exists(), "File exists");
    const N: usize = 768;
    let mut ds = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type::<f32, _>(&path, N, N, 1)?;
    ds.set_spatial_ref(&SpatialRef::from_epsg(4326)?)?;
    ds.set_geo_transform(&[32., 0.18 / N as f64, 0., 40., 0., -0.18 / N as f64])?;
    let mut samples = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let x = 2. * (x as f64 + 0.5) / N as f64 - 1.;
            let y = 2. * (y as f64 + 0.5) / N as f64 - 1.;
            let mut z = 0.;
            for (cx, cy, width, height) in [
                (-0.28, -0.3, 0.42, 1510.),
                (0.32, 0.08, 0.33, 1200.),
                (-0.46, 0.36, 0.27, 720.),
                (0.46, -0.51, 0.22, 870.),
            ] {
                let r = (x - cx).hypot(y - cy);
                let theta = (y - cy).atan2(x - cx);
                let radial = r
                    * (1.
                        + 0.12 * (theta * 7. + r * 4.).sin()
                        + 0.06 * (theta * 17. - r * 13.).cos());
                z += height * (-(radial / width).powi(2)).exp();
            }
            let fade = (1. - x.abs().max(y.abs())).mul_add(6., 0.).clamp(0., 1.);
            samples.push((z * fade) as f32);
        }
    }
    ds.rasterband(1)?
        .write((0, 0), (N, N), &mut Buffer::new((N, N), samples))?;
    Ok(())
}

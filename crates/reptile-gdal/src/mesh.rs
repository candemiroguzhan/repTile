//! Geographic TMS pyramid and Quantized Mesh 1.0 writer.
use super::*;
use flate2::{Compression, write::GzEncoder};
use std::io::Write;

const N: usize = 64;
const SIDE: usize = N + 1;
const MAX: f64 = 32767.;
const A: f64 = 6378137.;
const B: f64 = 6356752.314245;

pub(super) fn grids(b: BoundingBox, max: u32) -> Result<Vec<TileGrid>> {
    let [l, s, r, n] = b;
    ensure!(
        l < r
            && s < n
            && l < 180.
            && r > -180.
            && s < 90.
            && n > -90.
            && l >= -180.000001
            && r <= 180.000001
            && s >= -90.000001
            && n <= 90.000001,
        "Expected a non-wrapping geographic extent"
    );
    Ok((0..=max)
        .map(|z| {
            let rows = 1u32 << z;
            let d = 180. / rows as f64;
            // Cesium traverses both root hemispheres before checking availability.
            let left = if z == 0 {
                0
            } else {
                ((l + 180.) / d).floor() as u32
            };
            let right = if z == 0 {
                2
            } else {
                (((r + 180.) / d).ceil() as u32).min(2 * rows)
            };
            let top = ((s + 90.) / d).floor() as u32;
            let bottom = (((n + 90.) / d).ceil() as u32).min(rows);
            TileGrid {
                z,
                left,
                right,
                top,
                bottom,
                count: u64::from(right - left) * u64::from(bottom - top),
            }
        })
        .collect())
}
pub(super) fn layer(grids: &[TileGrid], b: BoundingBox) -> Value {
    let available: Vec<_> = grids
        .iter()
        .map(|g| json!([{"startX":g.left,"startY":g.top,"endX":g.right-1,"endY":g.bottom-1}]))
        .collect();
    json!({"tilejson":"2.1.0","name":"repTile terrain","format":"quantized-mesh-1.0","version":"1.0.0","scheme":"tms","projection":"EPSG:4326","tiles":["{z}/{x}/{y}.terrain"],"bounds":b,"minzoom":0,"maxzoom":grids.len()-1,"available":available})
}
pub(super) fn ecef(lon: f64, lat: f64, h: f64) -> [f64; 3] {
    let (sin, cos) = lat.to_radians().sin_cos();
    let (y, x) = lon.to_radians().sin_cos();
    let k = (B / A).powi(2);
    let radius = A / (1. - (1. - k) * sin * sin).sqrt();
    [
        (radius + h) * cos * x,
        (radius + h) * cos * y,
        (radius * k + h) * sin,
    ]
}
fn length(p: [f64; 3]) -> f64 {
    p[0].hypot(p[1]).hypot(p[2])
}
fn encode_mesh(west: f64, south: f64, d: f64, heights: &[f64]) -> Vec<u8> {
    let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let center = ecef(west + d / 2., south + d / 2., (low + high) / 2.);
    let scaled = [center[0] / A, center[1] / A, center[2] / B];
    let direction = scaled.map(|v| v / length(scaled));
    let mut radius = 0_f64;
    let mut horizon = 1_f64;
    let mut vertices = Vec::with_capacity(SIDE * SIDE);
    for (i, &h) in heights.iter().enumerate() {
        let u = ((i % SIDE) as f64 * MAX / N as f64).round();
        let v = ((i / SIDE) as f64 * MAX / N as f64).round();
        let z = if high > low {
            ((h - low) * MAX / (high - low)).round()
        } else {
            0.
        };
        vertices.push([u as i32, v as i32, z as i32]);
        let p = ecef(west + u / MAX * d, south + v / MAX * d, h);
        radius = radius.max(length([
            p[0] - center[0],
            p[1] - center[1],
            p[2] - center[2],
        ]));
        let q = [p[0] / A, p[1] / A, p[2] / B];
        let mag = length(q);
        let cos = ((q[0] * direction[0] + q[1] * direction[1] + q[2] * direction[2]) / mag)
            .clamp(-1., 1.);
        let den = cos - (1. - cos * cos).sqrt() * (mag * mag - 1.).max(0.).sqrt();
        horizon = horizon.max(mag.max(1.) / den.max(1e-8));
    }
    let mut bytes = Vec::with_capacity(80000);
    for v in center {
        bytes.extend(v.to_le_bytes())
    }
    for v in [low, high] {
        bytes.extend((v as f32).to_le_bytes())
    }
    for v in center
        .into_iter()
        .chain([radius + 1.])
        .chain(direction.map(|v| v * horizon))
    {
        bytes.extend(v.to_le_bytes())
    }
    // First-use ordering makes every new vertex a zero high-water code.
    let mut ids = vec![u16::MAX; vertices.len()];
    let mut order = Vec::new();
    let mut codes = Vec::new();
    for y in 0..N {
        for x in 0..N {
            let a = y * SIDE + x;
            for i in [a, a + 1, a + SIDE, a + 1, a + SIDE + 1, a + SIDE] {
                let next = order.len() as u16;
                if ids[i] == u16::MAX {
                    ids[i] = next;
                    order.push(i)
                }
                codes.push(next - ids[i]);
            }
        }
    }
    bytes.extend((order.len() as u32).to_le_bytes());
    for axis in [0, 1, 2] {
        let mut last = 0;
        for &idx in &order {
            let v = vertices[idx][axis];
            let delta = v - last;
            last = v;
            bytes.extend((((delta << 1) ^ (delta >> 31)) as u16).to_le_bytes());
        }
    }
    bytes.extend(((codes.len() / 3) as u32).to_le_bytes());
    for code in codes {
        bytes.extend(code.to_le_bytes())
    }
    for edge in 0..4 {
        bytes.extend((SIDE as u32).to_le_bytes());
        for k in 0..SIDE {
            let i = match edge {
                0 => k * SIDE,
                1 => k,
                2 => k * SIDE + N,
                _ => N * SIDE + k,
            };
            bytes.extend(ids[i].to_le_bytes());
        }
    }
    bytes
}
pub(super) fn write(
    src: &Dataset,
    o: &Options,
    t: TileCoordinate,
    b: BoundingBox,
) -> Result<Option<u64>> {
    let d = 180. / (1u32 << t.z) as f64;
    let west = t.x as f64 * d - 180.;
    let south = t.y as f64 * d - 90.;
    let pad = d / (2. * N as f64);
    let mut heights = vec![0.; SIDE * SIDE];
    // Avoid projecting empty polar margins or sampling outside the selected footprint.
    let step = d / N as f64;
    let first =
        |min: f64, origin: f64| ((min - origin) / step).ceil().clamp(0., SIDE as f64) as usize;
    let end = |max: f64, origin: f64| {
        (((max - origin) / step).floor() + 1.).clamp(0., SIDE as f64) as usize
    };
    let (x0, x1) = (first(b[0], west), end(b[2], west));
    let (y0, y1) = (first(b[1], south), end(b[3], south));
    if x0 < x1 && y0 < y1 {
        // Pixel centers land on the boundaries shared with neighboring tiles.
        let ds = warp_to(
            src,
            [
                west + x0 as f64 * step - pad,
                south + y0 as f64 * step - pad,
                west + x1 as f64 * step - pad,
                south + y1 as f64 * step - pad,
            ],
            (x1 - x0) as u32,
            (y1 - y0) as u32,
            if o.resampling == "nearest" {
                "near"
            } else {
                &o.resampling
            },
            4326,
        )?;
        let band = src.rasterband(1)?;
        let scale = band.scale().unwrap_or(1.);
        let offset = band.offset().unwrap_or(0.);
        let values = ds.rasterband(1)?.read_band_as::<f64>()?;
        let mask = ds.rasterband(2)?.read_band_as::<u8>()?;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y1 - 1 - y) * (x1 - x0) + (x - x0);
                let h = values.data()[i] * scale + offset;
                let lon = west + x as f64 * d / N as f64;
                let lat = south + y as f64 * d / N as f64;
                if mask.data()[i] != 0
                    && h.is_finite()
                    && lon >= b[0]
                    && lon <= b[2]
                    && lat >= b[1]
                    && lat <= b[3]
                {
                    ensure!(
                        (-100000.0..=1000000.).contains(&h),
                        "Invalid terrain elevation {h} m. Check NoData, scale and units."
                    );
                    heights[y * SIDE + x] = h;
                }
            }
        }
    }
    let path = o.output.join(format!("{}/{}/{}.terrain", t.z, t.x, t.y));
    let raw = encode_mesh(west, south, d, &heights);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&raw)?;
    let bytes = encoder.finish()?;
    if path.exists() {
        ensure!(o.resume || o.overwrite, "Mesh tile already exists");
        if o.resume
            && path.metadata()?.len() == bytes.len() as u64
            && std::fs::read(&path)? == bytes
        {
            return Ok(None);
        }
    }
    atomic(&path, &bytes)?;
    Ok(Some(bytes.len() as u64))
}

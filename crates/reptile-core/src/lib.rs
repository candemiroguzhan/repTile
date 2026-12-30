use serde::{Deserialize, Serialize};
pub const HALF: f64 = 20037508.342789244;
pub type BoundingBox = [f64; 4];
#[derive(Debug, thiserror::Error)]
#[error("Invalid extent, zoom or tile coordinate")]
pub struct GridError;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct TileCoordinate {
    pub z: u32,
    pub x: u32,
    pub y: u32,
}
impl TileCoordinate {
    pub fn flip(self) -> Self {
        Self {
            y: (1 << self.z) - 1 - self.y,
            ..self
        }
    }
    pub fn bounds(self, w: u32, h: u32) -> BoundingBox {
        let s = HALF * 2. / (1u32 << self.z) as f64;
        [
            self.x as f64 * s - HALF,
            HALF - (self.y + h) as f64 * s,
            (self.x + w) as f64 * s - HALF,
            HALF - self.y as f64 * s,
        ]
    }
}
pub fn project(lon: f64, lat: f64) -> (f64, f64) {
    (
        lon * HALF / 180.,
        lat.clamp(-85.0511287798066, 85.0511287798066)
            .to_radians()
            .tan()
            .asinh()
            * HALF
            / std::f64::consts::PI,
    )
}
#[derive(Debug, Serialize)]
pub struct TileGrid {
    pub z: u32,
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub count: u64,
}
impl TileGrid {
    pub fn new([west, south, east, north]: BoundingBox, z: u32) -> Result<Self, GridError> {
        if z > 24
            || west >= east
            || south >= north
            || west >= 180.
            || east <= -180.
            || north <= -85.0511287798066
            || south >= 85.0511287798066
        {
            return Err(GridError);
        }
        let n = (1u32 << z) as f64;
        let (x, y) = project(west, north);
        let (r, b) = project(east, south);
        let edge = |v: f64| {
            let f = ((v / HALF + 1.) * 0.5 * n).clamp(0., n);
            if (f - f.round()).abs() < 1e-8 {
                f.round()
            } else {
                f
            }
        };
        let (left, top, right, bottom) = (
            edge(x).floor() as u32,
            edge(-y).floor() as u32,
            edge(r).ceil() as u32,
            edge(-b).ceil() as u32,
        );
        if left >= right || top >= bottom {
            return Err(GridError);
        }
        Ok(Self {
            z,
            left,
            top,
            right,
            bottom,
            count: (right - left) as u64 * (bottom - top) as u64,
        })
    }
}
pub fn terrain(h: f64) -> Option<[u8; 3]> {
    if !(-10000.0..=1667721.5).contains(&h) {
        return None;
    }
    let [_, r, g, b] = (((h + 10000.) * 10.).round() as u32).to_be_bytes();
    Some([r, g, b])
}
pub trait RasterSource {
    fn metadata(&self, stats: bool) -> anyhow::Result<serde_json::Value>;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges() {
        assert_eq!(TileGrid::new([-180., 0., 0., 90.], 1).unwrap().count, 1);
        assert_eq!(
            TileGrid::new([-180., -90., 180., 90.], 12).unwrap().count,
            1 << 24
        );
        let t = TileCoordinate { z: 1, x: 0, y: 0 };
        assert_eq!(t.flip().flip().y, 0);
        assert_eq!(t.bounds(1, 1), [-HALF, 0., 0., HALF]);
    }
    #[test]
    fn heights() {
        assert_eq!(terrain(-10000.), Some([0; 3]));
        assert_eq!(terrain(-1.), Some([1, 134, 150]));
        assert!(terrain(-10001.).is_none());
    }
}

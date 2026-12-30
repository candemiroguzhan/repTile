//! Matrix definitions use traditional GIS x/y order and top-left origins.
use super::*;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Matrix {
    pub epsg: u32,
    origin: [f64; 2],
    root_span: f64,
    root_columns: u32,
    extent: BoundingBox,
}
pub(super) fn reference(code: u32) -> Result<SpatialRef> {
    let mut s = SpatialRef::from_epsg(code).context("Unknown output EPSG code")?;
    ensure!(
        s.is_projected() || s.is_geographic(),
        "Choose a horizontal geographic or projected CRS"
    );
    s.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    Ok(s)
}
fn transform(
    mut source: SpatialRef,
    dest: &SpatialRef,
    [l, b, r, t]: BoundingBox,
) -> Result<BoundingBox> {
    source.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let tr = CoordTransform::new(&source, dest)?;
    let mut x = Vec::new();
    let mut y = Vec::new();
    for i in 0..=256 {
        let f = i as f64 / 256.;
        for (a, c) in [
            (l + (r - l) * f, b),
            (l + (r - l) * f, t),
            (l, b + (t - b) * f),
            (r, b + (t - b) * f),
        ] {
            x.push(a);
            y.push(c);
        }
    }
    tr.transform_coords(&mut x, &mut y, &mut [])?;
    ensure!(
        x.iter().chain(&y).all(|v| v.is_finite()),
        "Extent outside projection domain"
    );
    Ok([
        x.iter().copied().fold(f64::INFINITY, f64::min),
        y.iter().copied().fold(f64::INFINITY, f64::min),
        x.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        y.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    ])
}
impl Matrix {
    pub fn resolve(o: &Options, meta: &Value, b: BoundingBox) -> Result<Option<Self>> {
        let epsg = o.output_epsg.unwrap_or(3857);
        if epsg == 3857 {
            return Ok(None);
        }
        ensure!(
            !matches!(o.mode.as_str(), "mesh" | "tiles3d"),
            "3D formats have fixed coordinates"
        );
        ensure!(b[0] < b[2] && b[1] < b[3], "Empty selection");
        if epsg == 4326 {
            return Ok(Some(Self {
                epsg,
                origin: [-180., 90.],
                root_span: 180.,
                root_columns: 2,
                extent: b,
            }));
        }
        let src = open(&o.input)?.spatial_ref()?;
        let mut target = if epsg == 0 {
            src.clone()
        } else {
            reference(epsg)?
        };
        target.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let native = serde_json::from_value(meta["nativeBounds"].clone())?;
        let full = if epsg == 0 || meta["epsg"].as_u64() == Some(epsg as u64) {
            native
        } else {
            transform(src, &target, native)?
        };
        let [l, d, r, t] = full;
        let mut extent = full;
        if o.extent.is_some() {
            let q = transform(reference(4326)?, &target, b)?;
            extent = [l.max(q[0]), d.max(q[1]), r.min(q[2]), t.min(q[3])];
        }
        let root_span = (r - l).max(t - d);
        ensure!(
            root_span.is_finite() && root_span > 0.,
            "Invalid projected span"
        );
        Ok(Some(Self {
            epsg,
            origin: [l, t],
            root_span,
            root_columns: 1,
            extent,
        }))
    }
    pub fn grid(self, z: u32) -> Result<TileGrid> {
        let n = 1u32 << z;
        let s = self.root_span / n as f64;
        let edge = |v: f64, limit: u32| {
            let f = (v / s).clamp(0., limit as f64);
            if (f - f.round()).abs() < 1e-8 {
                f.round()
            } else {
                f
            }
        };
        let [l, d, r, t] = self.extent;
        let [x, y] = self.origin;
        let left = edge(l - x, n * self.root_columns).floor() as u32;
        let right = edge(r - x, n * self.root_columns).ceil() as u32;
        let top = edge(y - t, n).floor() as u32;
        let bottom = edge(y - d, n).ceil() as u32;
        ensure!(right > left && bottom > top, "Empty projected tile range");
        Ok(TileGrid {
            z,
            left,
            top,
            right,
            bottom,
            count: (right - left) as u64 * (bottom - top) as u64,
        })
    }
    pub fn bounds(self, t: TileCoordinate, w: u32, h: u32) -> BoundingBox {
        let s = self.root_span / (1u32 << t.z) as f64;
        let [x, y] = self.origin;
        [
            x + s * t.x as f64,
            y - s * (t.y + h) as f64,
            x + s * (t.x + w) as f64,
            y - s * t.y as f64,
        ]
    }
}

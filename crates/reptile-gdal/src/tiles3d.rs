//! Explicit 3D Tiles 1.1 quadtree with textured GLB terrain content.
use super::*;
use std::collections::HashMap;
type Key = (u32, u32, u32);
const N: usize = 64;
const SIDE: usize = N + 1;
const MAX_LEVEL: u32 = 5;
pub(super) fn intersection(o: &Options, mut b: BoundingBox) -> Result<BoundingBox> {
    ensure!(
        o.max_zoom <= MAX_LEVEL,
        "Choose 0 to 5 subdivisions for the local 3D Tiles export"
    );
    if let Some(path) = o.ortho.as_ref() {
        let photo = open(path)?;
        ensure!(
            matches!(photo.raster_count(), 3 | 4)
                && photo.rasterband(1)?.band_type() == gdal::raster::GdalDataType::UInt8,
            "Choose an 8-bit RGB or RGBA orthophoto"
        );
        let p: BoundingBox = serde_json::from_value(info(path, false)?["bounds"].clone())
            .context("Orthophoto needs a CRS")?;
        b = [
            b[0].max(p[0]),
            b[1].max(p[1]),
            b[2].min(p[2]),
            b[3].min(p[3]),
        ];
    }
    ensure!(
        b[0] < b[2] && b[1] < b[3],
        "The DEM and orthophoto do not overlap"
    );
    ensure!(
        b[2] - b[0] <= 10. && b[3] - b[1] <= 10.,
        "Select a local extent up to 10 degrees across"
    );
    Ok(b)
}
fn area(b: BoundingBox, (z, x, y): Key) -> BoundingBox {
    let dx = (b[2] - b[0]) / (1u32 << z) as f64;
    let dy = (b[3] - b[1]) / (1u32 << z) as f64;
    [
        b[0] + dx * x as f64,
        b[3] - dy * (y + 1) as f64,
        b[0] + dx * (x + 1) as f64,
        b[3] - dy * y as f64,
    ]
}
fn pad(v: &mut Vec<u8>, byte: u8) {
    while !v.len().is_multiple_of(4) {
        v.push(byte)
    }
}
fn glb(
    vertices: Vec<u8>,
    indices: Vec<u8>,
    png: Vec<u8>,
    lo: [f32; 3],
    hi: [f32; 3],
) -> Result<Vec<u8>> {
    let vl = vertices.len();
    let il = indices.len();
    let mut bin = vertices;
    bin.extend(indices);
    pad(&mut bin, 0);
    let offset = bin.len();
    let pl = png.len();
    bin.extend(png);
    let doc = serde_json::to_vec(&json!({
    "asset":{"version":"2.0","generator":"repTile"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
    "extensionsUsed":["KHR_materials_unlit"],
    "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2,"material":0}]}],
    "buffers":[{"byteLength":bin.len()}],
    "bufferViews":[{"buffer":0,"byteLength":vl,"byteStride":20,"target":34962},{"buffer":0,"byteOffset":vl,"byteLength":il,"target":34963},{"buffer":0,"byteOffset":offset,"byteLength":pl}],
    "accessors":[{"bufferView":0,"componentType":5126,"count":SIDE*SIDE,"type":"VEC3","min":lo,"max":hi},{"bufferView":0,"byteOffset":12,"componentType":5126,"count":SIDE*SIDE,"type":"VEC2"},{"bufferView":1,"componentType":5123,"count":il/2,"type":"SCALAR"}],
    "images":[{"bufferView":2,"mimeType":"image/png"}],"samplers":[{"wrapS":33071,"wrapT":33071}],
    "textures":[{"source":0,"sampler":0}],
    "materials":[{"extensions":{"KHR_materials_unlit":{}},"doubleSided":true,"alphaMode":"MASK","pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicFactor":0}}]
    }))?;
    pack(doc, bin)
}
pub(super) fn pack(mut doc: Vec<u8>, mut bin: Vec<u8>) -> Result<Vec<u8>> {
    pad(&mut doc, b' ');
    pad(&mut bin, 0);
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(((28 + doc.len() + bin.len()) as u32).to_le_bytes());
    for (typ, chunk) in [(b"JSON", doc), (b"BIN\0", bin)] {
        out.extend((chunk.len() as u32).to_le_bytes());
        out.extend(typ);
        out.extend(chunk)
    }
    Ok(out)
}

pub(super) struct Content {
    center: [f64; 3],
    radius: f64,
    present: bool,
}
pub(super) type Contents = Mutex<HashMap<Key, Content>>;
pub(super) fn write(
    src: &Dataset,
    o: &Options,
    t: TileCoordinate,
    b: BoundingBox,
    records: &Contents,
    #[cfg(windows)] accelerator: Option<&Mutex<gpu::Gpu>>,
    progress: &Mutex<Progress>,
) -> Result<Option<u64>> {
    let key = (t.z, t.x, t.y);
    let [west, south, east, north] = area(b, key);
    let dx = (east - west) / N as f64;
    let dy = (north - south) / N as f64;
    let dem = warp_to(
        src,
        [
            west - dx / 2.,
            south - dy / 2.,
            east + dx / 2.,
            north + dy / 2.,
        ],
        SIDE as u32,
        SIDE as u32,
        "bilinear",
        4326,
    )?;
    let raw = dem.rasterband(1)?.read_band_as::<f64>()?;
    let mask = dem.rasterband(2)?.read_band_as::<u8>()?;
    let band = src.rasterband(1)?;
    let scale = band.scale().unwrap_or(1.);
    let offset = band.offset().unwrap_or(0.);
    let center = mesh::ecef((west + east) / 2., (south + north) / 2., 0.);
    let mut vertices = Vec::with_capacity(SIDE * SIDE * 20);
    let mut indices = vec![];
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut radius = 0f64;
    let mut valid = vec![false; SIDE * SIDE];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let i = y * SIDE + x;
            let value = raw.data()[i] * scale + offset;
            valid[i] = mask.data()[i] != 0 && value.is_finite();
            let h = if valid[i] { value } else { 0. };
            ensure!(h.abs() < 1e6, "Check elevation units and NoData");
            let p = mesh::ecef(west + x as f64 * dx, north - y as f64 * dy, h);
            // The 3D Tiles client rotates glTF Y-up to Z-up before applying tile.transform.
            let v = [
                (p[0] - center[0]) as f32,
                (p[2] - center[2]) as f32,
                (center[1] - p[1]) as f32,
            ];
            radius = radius.max(v[0].hypot(v[1]).hypot(v[2]) as f64);
            for j in 0..3 {
                lo[j] = lo[j].min(v[j]);
                hi[j] = hi[j].max(v[j]);
                vertices.extend(v[j].to_le_bytes())
            }
            for n in [x, y] {
                vertices.extend((n as f32 / N as f32).to_le_bytes())
            }
            if x > 0 && y > 0 {
                for tri in [[i - SIDE - 1, i - 1, i - SIDE], [i - SIDE, i - 1, i]] {
                    if tri.iter().all(|&k| valid[k]) {
                        for k in tri {
                            indices.extend((k as u16).to_le_bytes())
                        }
                    }
                }
            }
        }
    }
    records.lock().unwrap().insert(
        key,
        Content {
            center,
            radius: radius + 1.,
            present: !indices.is_empty(),
        },
    );
    if indices.is_empty() {
        return Ok(None);
    }
    let image = if let Some(path) = o.ortho.as_ref() {
        let photo = open(path)?;
        #[cfg(windows)]
        let accelerated = accelerator.and_then(|g| {
            gpu::sample(
                g,
                &photo,
                [west, south, east, north],
                o.tile_size,
                o.tile_size,
                4326,
            )
        });
        #[cfg(not(windows))]
        let accelerated: Option<RgbaImage> = None;
        if let Some(img) = accelerated {
            progress.lock().unwrap().gpu_metatiles += 1;
            img
        } else {
            let tex = warp_to(
                &photo,
                [west, south, east, north],
                o.tile_size,
                o.tile_size,
                "bilinear",
                4326,
            )?;
            pixels(&tex, tex.raster_size(), "image", 1., 0., [0., 255.])?
        }
    } else {
        // Local hillshade from terrain gradients. Neighboring heights use the same physical units.
        let spacing_x = (dx * 111320. * ((north + south) * 0.5).to_radians().cos()).max(0.001);
        let spacing_y = (dy * 111320.).max(0.001);
        RgbaImage::from_fn(SIDE as u32, SIDE as u32, |x, y| {
            let i = y as usize * SIDE + x as usize;
            let delta = |j: usize| {
                if valid[i] && valid[j] {
                    (raw.data()[j] - raw.data()[i]) * scale
                } else {
                    0.
                }
            };
            let east = if x as usize + 1 < SIDE {
                delta(i + 1)
            } else {
                -delta(i - 1)
            };
            let south = if y as usize + 1 < SIDE {
                delta(i + SIDE)
            } else {
                -delta(i - SIDE)
            };
            let (a, b) = (east / spacing_x, south / spacing_y);
            let shade = ((0.707 + 0.5 * a + 0.5 * b) / a.hypot(b).hypot(1.)).clamp(0., 1.);
            let v = 50. + 185. * shade;
            Rgba([(v * 0.84) as u8, v as u8, (v * 0.93) as u8, 255])
        })
    };
    let mut png = Cursor::new(vec![]);
    image.write_to(&mut png, ImageFormat::Png)?;
    let data = glb(vertices, indices, png.into_inner(), lo, hi)?;
    let path = o.output.join(format!("{}/{}/{}.glb", t.z, t.x, t.y));
    if path.exists() {
        ensure!(o.resume || o.overwrite, "GLB already exists");
        if o.resume && path.metadata()?.len() == data.len() as u64 && std::fs::read(&path)? == data
        {
            return Ok(None);
        }
    }
    atomic(&path, &data)?;
    Ok(Some(data.len() as u64))
}
pub(super) fn manifest(records: Contents, max: u32) -> Result<Value> {
    fn node(
        map: &HashMap<Key, Content>,
        (z, x, y): Key,
        parent: [f64; 3],
        max: u32,
    ) -> Option<(Value, f64)> {
        let c = map.get(&(z, x, y))?;
        let mut radius = c.radius;
        let delta = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let [a, b, d] = delta(c.center, parent);
        let mut children = vec![];
        if z < max {
            for i in 0..2 {
                for j in 0..2 {
                    let key = (z + 1, x * 2 + i, y * 2 + j);
                    if let Some((child, r)) = node(map, key, c.center, max) {
                        let [u, v, w] = delta(map[&key].center, c.center);
                        radius = radius.max(r + u.hypot(v).hypot(w));
                        children.push(child)
                    }
                }
            }
        }
        if !c.present && children.is_empty() {
            return None;
        }
        let error = if children.is_empty() {
            0.
        } else {
            radius / 32.
        };
        let mut value = json!({"boundingVolume":{"sphere":[0,0,0,radius]},"transform":[1,0,0,0,0,1,0,0,0,0,1,0,a,b,d,1],"geometricError":error,"refine":"REPLACE"});
        if !children.is_empty() {
            value["children"] = json!(children)
        }
        if c.present {
            value["content"] = json!({"uri":format!("{z}/{x}/{y}.glb")})
        }
        Some((value, radius))
    }
    let (root, radius) = node(&records.into_inner().unwrap(), (0, 0, 0), [0.; 3], max)
        .context("No valid elevation triangles in selected extent")?;
    Ok(json!({"asset":{"version":"1.1"},"geometricError":radius,"root":root}))
}

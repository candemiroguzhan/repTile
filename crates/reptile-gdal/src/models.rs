//! Local 3D Tiles import. Point batches keep the input order and native color.
use super::*;
use gdal::spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef};

#[derive(Clone, serde::Deserialize, Serialize, Debug)]
pub struct Placement {
    pub epsg: u32,
    pub lon: f64,
    pub lat: f64,
    pub height: f64,
    pub radius: f64,
}

fn ext(o: &Options) -> String {
    o.input
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub(super) fn validate(o: &Options) -> Result<usize> {
    let p = o.placement.as_ref().context("Missing model placement")?;
    ensure!(
        o.input.is_file() && !o.output.as_os_str().is_empty(),
        "Select input and destination"
    );
    if let Some(settings) = &o.obj {
        settings.validate()?;
    }
    match ext(o).as_str() {
        "glb" | "obj" => ensure!(
            p.lon.abs() <= 180.
                && p.lat.abs() <= 90.
                && (ext(o) == "obj" || p.radius > 0.)
                && o.input.metadata()?.len() <= 64 * 1024 * 1024,
            "Check location and radius. Model limit is 64 MiB"
        ),
        "las" | "laz" => {
            SpatialRef::from_epsg(p.epsg).context("Invalid source EPSG")?;
        }
        _ => anyhow::bail!("Expected OBJ, GLB, LAS or LAZ"),
    }
    Ok(1)
}
fn point_glb(
    x: &[f64],
    y: &[f64],
    z: &[f64],
    colors: &[[u16; 3]],
    center: [f64; 3],
) -> Result<(Vec<u8>, f64)> {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let mut radius = 0.01_f64;
    let mut data = Vec::with_capacity(x.len() * 16);
    let shift = if colors.iter().flatten().any(|v| *v > 255) {
        8
    } else {
        0
    };
    for i in 0..x.len() {
        let a = x[i] - center[0];
        let b = y[i] - center[1];
        let c = z[i] - center[2];
        radius = radius.max(a.hypot(b).hypot(c));
        for (j, v) in [a as f32, c as f32, -b as f32].iter().copied().enumerate() {
            ensure!(v.is_finite(), "Invalid transformed point");
            lo[j] = lo[j].min(v);
            hi[j] = hi[j].max(v);
            data.extend(v.to_le_bytes());
        }
        data.extend(colors[i].map(|v| (v >> shift) as u8));
        data.push(255);
    }
    let doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"mode":0,"attributes":{"POSITION":0,"COLOR_0":1},"material":0}]}],
"extensionsUsed":["KHR_materials_unlit"],"materials":[{"extensions":{"KHR_materials_unlit":{}}}],
"buffers":[{"byteLength":data.len()}],"bufferViews":[{"buffer":0,"byteLength":data.len(),"byteStride":16,"target":34962}],
"accessors":[{"bufferView":0,"componentType":5126,"count":x.len(),"type":"VEC3","min":lo,"max":hi},{"bufferView":0,"byteOffset":12,"normalized":true,"componentType":5121,"count":x.len(),"type":"VEC3"}]});
    Ok((tiles3d::pack(serde_json::to_vec(&doc)?, data)?, radius))
}
pub(super) fn run(o: &Options, stop: &AtomicU8, emit: impl Fn(&Progress)) -> Result<Progress> {
    validate(o)?;
    let start = std::time::Instant::now();
    let p = o.placement.as_ref().unwrap();
    std::fs::create_dir_all(&o.output)?;
    ensure!(
        std::fs::read_dir(&o.output)?.next().is_none(),
        "Use an empty folder for 3D Tiles"
    );
    let tmp = tempfile::tempdir_in(&o.output)?;
    let mut progress = Progress {
        workers: 1,
        total: 1,
        ..Default::default()
    };
    let root = if matches!(ext(o).as_str(), "glb" | "obj") {
        let [a, b, c] = mesh::ecef(p.lon, p.lat, p.height);
        let (s, t) = p.lon.to_radians().sin_cos();
        let (u, v) = p.lat.to_radians().sin_cos();
        let mut node = json!({"boundingVolume":{"sphere":[0,0,0,p.radius]},"transform":[-s,t,0,0,-u*t,-u*s,v,0,v*t,v*s,u,0,a,b,c,1],"geometricError":0,"refine":"ADD"});
        if ext(o) == "obj" {
            obj::build(o, tmp.path(), &mut node, &mut progress, stop, &emit, start)?;
        } else {
            let data = std::fs::read(&o.input)?;
            let model = gltf::Gltf::from_slice(&data)?;
            ensure!(
                model.blob.is_some()
                    && model.meshes().next().is_some()
                    && model
                        .buffers()
                        .all(|b| matches!(b.source(), gltf::buffer::Source::Bin))
                    && model
                        .images()
                        .all(|i| matches!(i.source(), gltf::image::Source::View { .. })),
                "Use a self-contained GLB with embedded resources"
            );

            atomic(&tmp.path().join("0/0/0.glb"), &data)?;
            progress.generated = 1;
            progress.bytes = data.len() as u64;
            node["content"] = json!({"uri":"0/0/0.glb"});
        }
        node
    } else {
        let mut reader = las::Reader::from_path(&o.input)?;
        const CHUNK: u64 = 100000;
        progress.total = reader.header().number_of_points().div_ceil(CHUNK);
        ensure!(
            (1..=10000).contains(&progress.total),
            "Expected 1 to 1 billion LAS points"
        );
        let mut src = SpatialRef::from_epsg(p.epsg)?;
        src.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let tx = CoordTransform::new(&src, &SpatialRef::from_epsg(4978)?)?;
        let mut children = vec![];
        let mut origin = None;
        let mut bound = 0_f64;
        for index in 0..progress.total {
            ensure!(stop.load(Ordering::Relaxed) == 0, "Interrupted");
            let (mut x, mut y, mut z, mut colors) = (vec![], vec![], vec![], vec![]);
            for pt in reader.points().take(CHUNK as usize) {
                let pt = pt?;
                x.push(pt.x);
                y.push(pt.y);
                z.push(pt.z);
                colors.push(
                    pt.color
                        .map(|c| [c.red, c.green, c.blue])
                        .unwrap_or([pt.intensity; 3]),
                );
            }
            ensure!(!x.is_empty(), "Truncated LAS");
            tx.transform_coords(&mut x, &mut y, &mut z)?;
            let center = [x[0], y[0], z[0]];
            let [a, b, c] = *origin.get_or_insert(center);
            let (dx, dy, dz) = (center[0] - a, center[1] - b, center[2] - c);
            let (bytes, r) = point_glb(&x, &y, &z, &colors, center)?;
            bound = bound.max(dx.hypot(dy).hypot(dz) + r);
            let uri = format!("0/{index}/0.glb");
            atomic(&tmp.path().join(&uri), &bytes)?;
            children.push(json!({"boundingVolume":{"sphere":[0,0,0,r]},"transform":[1,0,0,0,0,1,0,0,0,0,1,0,dx,dy,dz,1],"geometricError":0,"content":{"uri":uri}}));
            progress.generated += 1;
            progress.bytes += bytes.len() as u64;
            progress.elapsed = start.elapsed().as_secs_f64();
            emit(&progress);
        }
        let [a, b, c] = origin.context("Empty LAS")?;
        json!({"boundingVolume":{"sphere":[0,0,0,bound]},"transform":[1,0,0,0,0,1,0,0,0,0,1,0,a,b,c,1],"geometricError":bound,"refine":"ADD","children":children})
    };
    ensure!(stop.load(Ordering::Relaxed) == 0, "Interrupted");
    let manifest = json!({"asset":{"version":"1.1"},"geometricError":root["boundingVolume"]["sphere"][3],"root":root});
    progress.elapsed = start.elapsed().as_secs_f64();
    atomic(
        &tmp.path().join("tileset.json"),
        &serde_json::to_vec(&manifest)?,
    )?;
    atomic(
        &tmp.path().join("processing-report.json"),
        &serde_json::to_vec(&progress)?,
    )?;
    for path in ["0", "processing-report.json", "tileset.json"] {
        std::fs::rename(tmp.path().join(path), o.output.join(path))?;
    }
    emit(&progress);
    Ok(progress)
}

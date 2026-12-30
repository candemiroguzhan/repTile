use super::*;

// Cluster corners by position, material and UV cell. Retain an original
// corner per cell so position and texture coordinates always travel together.
pub(super) fn reduce(faces: &[Face], bounds: Bounds, budget: usize) -> Vec<Face> {
    let target = (faces.len() / 3).min(budget / 2).max(1);
    let span = (0..3)
        .map(|i| bounds.hi[i] - bounds.lo[i])
        .fold(0f32, f32::max)
        .max(f32::EPSILON);
    let mut cells = (target as f32).sqrt().ceil().max(2.);
    let mut best = Vec::new();
    for _ in 0..6 {
        let mut table = HashMap::new();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for face in faces {
            let mut f = *face;
            let mut ids = [0; 3];
            for (i, v) in f.v.iter_mut().enumerate() {
                let pos: [i32; 3] = std::array::from_fn(|j| {
                    ((v.xyz[j] - bounds.lo[j]) * cells / span).round() as i32
                });
                let tex = v.uv.map(|pair| pair.map(|x| (x * cells).round() as i32));
                let id = table.len();
                let (k, corner) = *table.entry((pos, tex, f.material)).or_insert((id, *v));
                *v = corner;
                ids[i] = k;
            }
            if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
                continue;
            }
            if seen.insert(ids) {
                out.push(f)
            }
        }
        if out.is_empty() {
            break;
        }
        let count = out.len();
        best = out;
        if count <= target {
            break;
        }
        cells = (cells * 0.65).max(1.);
    }
    if best.is_empty() {
        faces.to_vec()
    } else {
        best
    }
}
fn jpeg(path: &Path, edge: u32, faces: &mut [Face]) -> Result<Vec<u8>> {
    ensure!(
        path.metadata()?.len() <= 128 * 1024 * 1024,
        "JPEG exceeds 128 MiB"
    );
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    ensure!(
        reader.format() == Some(ImageFormat::Jpeg),
        "Expected JPEG at {}",
        path.display()
    );
    let (w, h) = reader.into_dimensions()?;
    ensure!(
        u64::from(w) * u64::from(h) <= 100_000_000,
        "JPEG exceeds 100 megapixels"
    );
    let mut image = image::open(path)?.into_rgb8();
    let mut lo = [1f32; 2];
    let mut hi = [0f32; 2];
    for v in faces.iter().flat_map(|f| &f.v) {
        let uv = v.uv.unwrap();
        for i in 0..2 {
            lo[i] = lo[i].min(uv[i]);
            hi[i] = hi[i].max(uv[i]);
        }
    }
    // Crop only non-repeating UV sets. Preserve a two-texel gutter for filtering.
    if lo[0] >= 0. && lo[1] >= 0. && hi[0] <= 1. && hi[1] <= 1. {
        let x = ((lo[0] * w as f32).floor() as u32).saturating_sub(2);
        let y = (((1. - hi[1]) * h as f32).floor() as u32).saturating_sub(2);
        let width = ((hi[0] * w as f32).ceil() as u32 + 2).min(w) - x;
        let height = (((1. - lo[1]) * h as f32).ceil() as u32 + 2).min(h) - y;
        if width < w || height < h {
            image = image::imageops::crop_imm(&image, x, y, width, height).to_image();
            for v in faces.iter_mut().flat_map(|f| &mut f.v) {
                let uv = v.uv.as_mut().unwrap();
                uv[0] = (uv[0] * w as f32 - x as f32) / width as f32;
                uv[1] = 1. - ((1. - uv[1]) * h as f32 - y as f32) / height as f32;
            }
        }
    }
    let (a, b) = image.dimensions();
    if a.max(b) > edge {
        let factor = edge as f64 / a.max(b) as f64;
        image = image::imageops::resize(
            &image,
            ((a as f64 * factor).round() as u32).max(1),
            ((b as f64 * factor).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
    } else if a == w && b == h {
        return Ok(std::fs::read(path)?);
    }
    let mut bytes = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92).encode_image(&image)?;
    Ok(bytes)
}
pub(super) fn encode(
    faces: &[Face],
    materials: &[Material],
    edge: u32,
    stop: &AtomicU8,
) -> Result<Vec<u8>> {
    let mut groups: BTreeMap<usize, Vec<Face>> = BTreeMap::new();
    for f in faces {
        groups.entry(f.material).or_default().push(*f)
    }
    let mut views = vec![];
    let mut accessors = vec![];
    let mut primitives = vec![];
    let mut images = vec![];
    let mut textures = vec![];
    let mut mats = vec![];
    let mut bin = Vec::new();
    for (id, mut group) in groups {
        ensure!(stop.load(Ordering::Relaxed) == 0, "Import interrupted");
        let m = &materials[id];
        let mut mat = json!({"doubleSided":true,"pbrMetallicRoughness":{"baseColorFactor":[m.color[0],m.color[1],m.color[2],1.0],"metallicFactor":0.0}});
        if let Some(path) = &m.image {
            let bytes = jpeg(path, edge, &mut group)
                .with_context(|| format!("Cannot embed {}", path.display()))?;
            ensure!(
                bin.len() + bytes.len() <= 64 * 1024 * 1024,
                "Tile texture budget exceeded. Lower texture size"
            );
            mat["extensions"] = json!({"KHR_materials_unlit":{}});
            mat["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":textures.len()});
            textures.push(json!({"source":images.len()}));
            images.push(json!({"mimeType":"image/jpeg","bufferView":views.len()}));
            views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":bytes.len()}));
            bin.extend(bytes);
            while !bin.len().is_multiple_of(4) {
                bin.push(0)
            }
        }
        let start = bin.len();
        let b = Bounds::of(&group);
        let count = group.len() * 3;
        let mut attrs = json!({"POSITION":accessors.len()});
        accessors.push(json!({"bufferView":views.len(),"componentType":5126,"count":count,"type":"VEC3","min":b.lo,"max":b.hi}));
        if m.image.is_some() {
            attrs["TEXCOORD_0"] = json!(accessors.len());
            accessors.push(json!({"bufferView":views.len(),"byteOffset":12,"componentType":5126,"count":count,"type":"VEC2"}));
        }
        for v in group.iter().flat_map(|f| &f.v) {
            for c in v.xyz {
                bin.extend(c.to_le_bytes())
            }
            if m.image.is_some() {
                let [u, v] = v.uv.context("Missing UV")?;
                bin.extend(u.to_le_bytes());
                bin.extend((1. - v).to_le_bytes());
            }
        }
        views.push(json!({"buffer":0,"byteOffset":start,"byteLength":bin.len()-start,"byteStride":if m.image.is_some(){20}else{12},"target":34962}));
        primitives.push(json!({"attributes":attrs,"material":mats.len()}));
        mats.push(mat);
    }
    let mut doc = json!({"asset":{"version":"2.0","generator":"repTile"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":primitives}],"materials":mats,"accessors":accessors,"buffers":[{"byteLength":bin.len()}],"bufferViews":views});
    if !images.is_empty() {
        doc["images"] = json!(images);
        doc["textures"] = json!(textures);
        doc["extensionsUsed"] = json!(["KHR_materials_unlit"]);
    }
    tiles3d::pack(serde_json::to_vec(&doc)?, bin)
}

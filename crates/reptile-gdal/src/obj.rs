//! Wavefront meshes in local Y-up metres. All textures are embedded in GLB content.
use super::*;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::BufRead,
};
mod content;
type Point = [f32; 3];
#[derive(Clone, Copy)]
struct Corner {
    xyz: Point,
    uv: Option<[f32; 2]>,
}
#[derive(Clone, Copy)]
struct Face {
    v: [Corner; 3],
    material: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub triangles: usize,
    pub texture_size: u32,
    pub levels: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            triangles: 32000,
            texture_size: 4096,
            levels: 5,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (256..=64000).contains(&self.triangles)
                && (2..=12).contains(&self.levels)
                && matches!(self.texture_size, 512 | 1024 | 2048 | 4096 | 8192),
            "Invalid OBJ tile budget, texture size or LOD count"
        );
        Ok(())
    }
}
#[derive(Clone)]
struct Material {
    color: Point,
    image: Option<PathBuf>,
}
fn asset(root: &Path, base: &Path, name: &str, allowed: &[&str]) -> Result<PathBuf> {
    let name = name.trim_matches('"').replace('\\', "/");
    ensure!(
        !name.starts_with('/') && !name.contains(':'),
        "Use relative material and texture paths"
    );
    let file = base
        .join(&name)
        .canonicalize()
        .with_context(|| format!("Missing asset {name}"))?;
    ensure!(
        file.starts_with(root)
            && file.is_file()
            && allowed
                .iter()
                .any(|s| file.extension().is_some_and(|x| x.eq_ignore_ascii_case(s))),
        "Unsupported asset or outside OBJ folder: {name}"
    );
    Ok(file)
}
fn numbers<const N: usize>(s: &str) -> Result<[f32; N]> {
    let mut out = [0.; N];
    let mut it = s.split_whitespace();
    for v in &mut out {
        *v = it.next().context("Missing coordinate")?.parse::<f32>()?;
        ensure!(v.is_finite() && v.abs() < 1e8, "Invalid OBJ value");
    }
    Ok(out)
}
fn fields(line: &str) -> (&str, &str) {
    let s = line
        .trim_start_matches('\u{feff}')
        .split('#')
        .next()
        .unwrap_or("")
        .trim();
    s.split_once(char::is_whitespace)
        .map(|(k, v)| (k, v.trim()))
        .unwrap_or((s, ""))
}
fn library(
    root: &Path,
    path: &Path,
    map: &mut HashMap<String, usize>,
    materials: &mut Vec<Material>,
) -> Result<()> {
    ensure!(
        path.metadata()?.len() <= 16 * 1024 * 1024,
        "MTL exceeds 16 MiB"
    );
    let mut current = None;
    for line in std::fs::read_to_string(path)?.lines() {
        let (key, value) = fields(line);
        if key == "newmtl" {
            let id = materials.len();
            map.insert(value.to_owned(), id);
            current = Some(id);
            materials.push(Material {
                color: [1.; 3],
                image: None,
            });
        } else if let Some(i) = current {
            match key {
                "Kd" => materials[i].color = numbers(value)?.map(|c| c.clamp(0., 1.)),
                "map_Kd" => {
                    ensure!(
                        !value.starts_with('-'),
                        "Use map_Kd with a plain relative JPEG path, without options"
                    );
                    materials[i].image = Some(asset(
                        root,
                        path.parent().unwrap(),
                        value,
                        &["jpg", "jpeg"],
                    )?);
                }
                _ => {}
            }
        }
    }
    Ok(())
}
fn index<T: Copy>(list: &[T], token: &str) -> Result<T> {
    let n = token.parse::<i64>()?;
    let idx = if n > 0 { n - 1 } else { list.len() as i64 + n };
    list.get(idx as usize).copied().context("Invalid OBJ index")
}
fn parse(path: &Path, stop: &AtomicU8) -> Result<(Vec<Face>, Vec<Material>)> {
    let path = path.canonicalize()?;
    let root = path.parent().context("Missing OBJ directory")?;
    let mut vertices: Vec<Point> = vec![];
    let mut uv: Vec<[f32; 2]> = vec![];
    let mut faces = vec![];
    let mut materials = vec![Material {
        image: None,
        color: [0.52, 0.75, 0.68],
    }];
    let mut names = HashMap::new();
    let mut material = 0;
    for (number, line) in std::io::BufReader::new(std::fs::File::open(&path)?)
        .lines()
        .enumerate()
    {
        ensure!(stop.load(Ordering::Relaxed) == 0, "Import interrupted");
        let line = line?;
        let (key, value) = fields(&line);
        match key {
            "mtllib" => {
                let m = asset(root, root, value, &["mtl"])?;
                library(root, &m, &mut names, &mut materials)?;
            }
            "usemtl" => {
                material = *names
                    .get(value)
                    .with_context(|| format!("Unknown material {value}. Check mtllib and newmtl"))?
            }
            "v" => vertices.push(numbers(value)?),
            "vt" => uv.push(numbers(value)?),
            "f" => {
                let mut poly = Vec::with_capacity(4);
                for token in value.split_whitespace() {
                    let mut s = token.split('/');
                    let xyz = index(&vertices, s.next().unwrap())?;
                    let tex = s
                        .next()
                        .filter(|v| !v.is_empty() && materials[material].image.is_some())
                        .map(|v| index(&uv, v))
                        .transpose()?;
                    ensure!(
                        tex.is_some() || materials[material].image.is_none(),
                        "Missing texture coordinate at OBJ line {}",
                        number + 1
                    );
                    poly.push(Corner { xyz, uv: tex });
                    ensure!(
                        poly.len() <= 4,
                        "Triangulate faces with more than four vertices first"
                    );
                }
                ensure!(poly.len() >= 3, "Incomplete OBJ face");
                for pair in poly[1..].windows(2) {
                    faces.push(Face {
                        v: [poly[0], pair[0], pair[1]],
                        material,
                    })
                }
            }
            _ => {}
        }
    }
    ensure!(!faces.is_empty(), "OBJ contains no faces");
    Ok((faces, materials))
}
#[derive(Clone, Copy)]
struct Bounds {
    lo: Point,
    hi: Point,
}
impl Bounds {
    fn of(faces: &[Face]) -> Self {
        let mut b = Self {
            lo: [f32::MAX; 3],
            hi: [f32::MIN; 3],
        };
        for v in faces.iter().flat_map(|f| &f.v) {
            for j in 0..3 {
                b.lo[j] = b.lo[j].min(v.xyz[j]);
                b.hi[j] = b.hi[j].max(v.xyz[j]);
            }
        }
        b
    }
    fn sphere(self) -> [f64; 4] {
        let mid = |j: usize| (self.lo[j] as f64 + self.hi[j] as f64) * 0.5;
        let (x, y, z) = (mid(0), -mid(2), mid(1));
        [
            x,
            y,
            z,
            (self.hi[0] as f64 - x)
                .hypot(self.hi[1] as f64 - z)
                .hypot(self.hi[2] as f64 + y)
                .max(0.01),
        ]
    }
}
struct Node {
    start: usize,
    end: usize,
    b: Bounds,
    children: Vec<Node>,
}
impl Node {
    fn plan(
        f: &mut [Face],
        start: usize,
        depth: usize,
        s: &Settings,
        stop: &AtomicU8,
    ) -> Result<Self> {
        ensure!(stop.load(Ordering::Relaxed) == 0, "Import interrupted");
        let b = Bounds::of(f);
        let mut children = vec![];
        if depth + 1 < s.levels && f.len() > s.triangles {
            // Split at the spatial midpoint. Fall back to the median for highly skewed centroids.
            let axis = (0..3)
                .max_by(|&i, &j| (b.hi[i] - b.lo[i]).total_cmp(&(b.hi[j] - b.lo[j])))
                .unwrap();
            let key = |t: &Face| t.v.iter().map(|v| v.xyz[axis]).sum::<f32>() / 3.;
            let center = (b.hi[axis] + b.lo[axis]) * 0.5;
            let mut mid = f.iter().filter(|t| key(t) < center).count();
            if mid < f.len() / 8 || mid > f.len() * 7 / 8 {
                mid = f.len() / 2;
            }
            f.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (a, c) = f.split_at_mut(mid);
            children.push(Self::plan(a, start, depth + 1, s, stop)?);
            children.push(Self::plan(c, start + mid, depth + 1, s, stop)?);
        } else if depth == 0 && f.len() > 4 {
            // A small mesh still gets an overview with the full detail as a single child.
            children.push(Node {
                start,
                end: start + f.len(),
                b,
                children: vec![],
            });
        }
        Ok(Self {
            start,
            end: start + f.len(),
            b,
            children,
        })
    }
    fn count(&self) -> u64 {
        1 + self.children.iter().map(Self::count).sum::<u64>()
    }
}
struct Writer<'a, F> {
    faces: &'a [Face],
    materials: &'a [Material],
    settings: Settings,
    dir: &'a Path,
    p: &'a mut Progress,
    stop: &'a AtomicU8,
    emit: &'a F,
    start: std::time::Instant,
}
impl<F: Fn(&Progress)> Writer<'_, F> {
    fn write(&mut self, n: &Node, depth: usize) -> Result<Value> {
        ensure!(self.stop.load(Ordering::Relaxed) == 0, "Import interrupted");
        let leaf = n.children.is_empty();
        let sphere = n.b.sphere();
        let slice = &self.faces[n.start..n.end];
        let simplified;
        let mesh = if leaf {
            slice
        } else {
            simplified = content::reduce(slice, n.b, self.settings.triangles);
            &simplified
        };
        let edge = if leaf {
            self.settings.texture_size
        } else {
            self.settings.texture_size.min(512 << depth.min(4))
        };
        let data = content::encode(mesh, self.materials, edge, self.stop)?;
        ensure!(
            data.len() <= 64 * 1024 * 1024,
            "GLB exceeds 64 MiB. Reduce the texture size or triangle budget"
        );
        let uri = format!("0/{}/0.glb", self.p.generated);
        atomic(&self.dir.join(&uri), &data)?;
        self.p.generated += 1;
        self.p.bytes += data.len() as u64;
        self.p.elapsed = self.start.elapsed().as_secs_f64();
        self.p.z = depth as u32;
        (self.emit)(self.p);
        let mut node = json!({"boundingVolume":{"sphere":sphere},"geometricError":0,"refine":"REPLACE","content":{"uri":uri},"extras":{"triangles":mesh.len(),"level":depth}});
        if !leaf {
            let mut children = vec![];
            let mut error = sphere[3] / 8.;
            for c in &n.children {
                let child = self.write(c, depth + 1)?;
                error = error.max(child["geometricError"].as_f64().unwrap() * 1.5);
                children.push(child);
            }
            node["children"] = json!(children);
            node["geometricError"] = json!(error);
        }
        Ok(node)
    }
}
pub fn build(
    o: &Options,
    dir: &Path,
    root: &mut Value,
    p: &mut Progress,
    stop: &AtomicU8,
    emit: &impl Fn(&Progress),
    start: std::time::Instant,
) -> Result<()> {
    let settings = o.obj.clone().unwrap_or_default();
    settings.validate()?;
    let (mut faces, materials) = parse(&o.input, stop)?;
    let plan = Node::plan(&mut faces, 0, 0, &settings, stop)?;
    p.total = plan.count();
    let mut writer = Writer {
        faces: &faces,
        materials: &materials,
        settings,
        dir,
        p,
        stop,
        emit,
        start,
    };
    let transform = root["transform"].take();
    *root = writer.write(&plan, 0)?;
    root["transform"] = transform;
    Ok(())
}

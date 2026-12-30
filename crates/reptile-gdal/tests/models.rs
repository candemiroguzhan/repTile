use reptile_gdal::{Options, models::Placement, run};
use std::sync::atomic::AtomicU8;
#[test]
fn georeference_points_and_rewrap_glb() -> anyhow::Result<()> {
    reptile_gdal::init();
    let tmp = tempfile::tempdir()?;
    for ext in ["las", "laz"] {
        let path = tmp.path().join(format!("cloud.{ext}"));
        let mut writer = las::Writer::from_path(&path, las::Header::default())?;
        for i in 0..200 {
            writer.write_point(las::Point {
                x: 32. + i as f64 * 0.001,
                y: 40.,
                z: 500.,
                intensity: 12345,
                ..Default::default()
            })?;
        }
        writer.close()?;
        drop(writer);
        let mut o = Options {
            input: path,
            mode: "model".into(),
            output: tmp.path().join(ext),
            placement: Some(Placement {
                epsg: 4326,
                lon: 32.,
                lat: 40.,
                height: 500.,
                radius: 30000.,
            }),
            ..Default::default()
        };
        let stop = AtomicU8::new(0);
        assert_eq!(run(&o, &stop, |_| {})?.generated, 1);
        let m: serde_json::Value =
            serde_json::from_slice(&std::fs::read(o.output.join("tileset.json"))?)?;
        assert_eq!(m["root"]["children"][0]["content"]["uri"], "0/0/0.glb");
        let a = m["root"]["transform"][12].as_f64().unwrap();
        assert!((a - 4149500.).abs() < 10000.);
        o.input = o.output.join("0/0/0.glb");
        o.output = tmp.path().join(format!("wrapped-{ext}"));
        assert_eq!(run(&o, &stop, |_| {})?.generated, 1);
        assert_eq!(
            std::fs::read(&o.input)?,
            std::fs::read(o.output.join("0/0/0.glb"))?
        );
        assert!(run(&o, &stop, |_| {}).is_err());
    }
    Ok(())
}

#[test]
fn obj_negative_indices_and_partition() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("çatı.obj");
    let base = "v 0 0 0\nv 10 0 0\nv 10 2 1\nv 0 2 1\n";
    std::fs::write(
        &input,
        format!("{base}{}", "f -4/1 -3/2 -2/3 -1/4\n".repeat(16001)),
    )?;
    let mut o = Options {
        input,
        mode: "model".into(),
        output: tmp.path().join("out"),
        placement: Some(Placement {
            lon: 32.,
            lat: 40.,
            height: 50.,
            radius: 0.,
            epsg: 0,
        }),
        ..Default::default()
    };
    let stop = AtomicU8::new(0);
    assert_eq!(run(&o, &stop, |_| {})?.generated, 3);
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(o.output.join("tileset.json"))?)?;
    let children = v["root"]["children"].as_array().unwrap();
    assert_eq!(children.len(), 2);
    assert_eq!(v["root"]["refine"], "REPLACE");
    assert!(v["root"]["extras"]["triangles"].as_u64().unwrap() < 32002);
    for child in children {
        let model = gltf::Gltf::open(o.output.join(child["content"]["uri"].as_str().unwrap()))?;
        assert_eq!(model.accessors().next().unwrap().count(), 16001 * 3);
    }
    std::fs::write(&o.input, format!("{base}f 1 2 99"))?;
    o.output = tmp.path().join("bad");
    assert!(run(&o, &stop, |_| {}).is_err());
    assert!(!o.output.join("tileset.json").exists());
    Ok(())
}

#[test]
fn textured_mesh_levels() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let input = dir.join("mesh.obj");
    let mut source = String::from("mtllib yüzey.mtl\nusemtl photo\n");
    let n = 40;
    for y in 0..=n {
        for x in 0..=n {
            source.push_str(&format!(
                "v {x} {} {y}\nvt {} {}\n",
                ((x + y) as f32 * 0.2).sin(),
                x as f32 / n as f32,
                y as f32 / n as f32
            ));
        }
    }
    for y in 0..n {
        for x in 0..n {
            let a = y * (n + 1) + x + 1;
            let b = a + 1;
            let c = b + n + 1;
            let d = c - 1;
            source.push_str(&format!("f {a}/{a} {b}/{b} {c}/{c} {d}/{d}\n"));
        }
    }
    std::fs::write(&input, source)?;
    std::fs::write(
        dir.join("yüzey.mtl"),
        "newmtl photo\nKd 1 1 1\nmap_Kd aerial image.JPG\n",
    )?;
    let mut o = Options {
        input,
        mode: "model".into(),
        output: dir.join("result"),
        obj: Some(reptile_gdal::obj::Settings {
            triangles: 500,
            texture_size: 2048,
            levels: 5,
        }),
        placement: Some(Placement {
            lon: 32.,
            lat: 40.,
            height: 0.,
            radius: 0.,
            epsg: 0,
        }),
        ..Default::default()
    };
    let stop = AtomicU8::new(0);
    assert!(run(&o, &stop, |_| {}).is_err());
    assert!(!o.output.join("tileset.json").exists());
    image::RgbImage::from_fn(1024, 512, |x, y| {
        image::Rgb([(x / 4) as u8, (y / 2) as u8, 100])
    })
    .save(dir.join("aerial image.JPG"))?;
    let report = run(&o, &stop, |_| {})?;
    assert!(report.generated >= 7);
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(o.output.join("tileset.json"))?)?;
    let mut stack = vec![&v["root"]];
    let mut total = 0;
    while let Some(node) = stack.pop() {
        let file = o.output.join(node["content"]["uri"].as_str().unwrap());
        let g = gltf::Gltf::open(file)?;
        let im = g.images().next().unwrap();
        let gltf::image::Source::View { view, mime_type } = im.source() else {
            panic!()
        };
        assert_eq!(mime_type, "image/jpeg");
        let img = image::load_from_memory(
            &g.blob.as_ref().unwrap()[view.offset()..view.offset() + view.length()],
        )?;
        assert!(
            g.meshes()
                .next()
                .unwrap()
                .primitives()
                .next()
                .unwrap()
                .get(&gltf::Semantic::TexCoords(0))
                .is_some()
        );
        if let Some(children) = node["children"].as_array() {
            for child in children {
                assert!(
                    child["geometricError"].as_f64().unwrap()
                        < node["geometricError"].as_f64().unwrap()
                );
                stack.push(child)
            }
        } else {
            total += node["extras"]["triangles"].as_u64().unwrap();
        }
        if node["extras"]["level"] == 0 {
            assert!(img.width() <= 512);
            assert!(node["extras"]["triangles"].as_u64().unwrap() < 3200);
        }
    }
    assert_eq!(total, 3200);
    o.output = dir.join("bad");
    std::fs::write(&o.input, "mtllib ../escape.mtl\n")?;
    assert!(run(&o, &stop, |_| {}).is_err());
    Ok(())
}

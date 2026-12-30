use super::*;
use reptile_gdal::{self as engine, Options};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use tauri::{AppHandle, Emitter};
pub type Running = Mutex<Option<(String, Arc<AtomicU8>)>>;
fn list(db: &Db) -> anyhow::Result<Vec<Value>> {
    let c = db.lock().unwrap();
    let mut stmt = c.prepare("SELECT id,config,status,report FROM jobs ORDER BY position")?;
    let mut rows = stmt.query([])?;
    let mut jobs = vec![];
    while let Some(row) = rows.next()? {
        let cfg: Value = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
        let report: Option<String> = row.get(3)?;
        jobs.push(json!({"id":row.get::<_,String>(0)?,"config":cfg["options"],"status":row.get::<_,String>(2)?,"report":report.map(|s|serde_json::from_str::<Value>(&s)).transpose()?}));
    }
    Ok(jobs)
}
fn broadcast(app: &AppHandle) {
    if let Ok(rows) = list(&app.state::<Db>()) {
        let _ = app.emit("jobs", rows);
    }
}

#[tauri::command]
pub async fn imagery_file(
    app: AppHandle,
    id: String,
    tile: Option<[u32; 3]>,
) -> Result<tauri::ipc::Response, String> {
    background(move || {
        let cfg: String = app.state::<Db>().lock().unwrap().query_row(
            "SELECT config FROM jobs WHERE id=?1 AND status='Completed'",
            [id],
            |r| r.get(0),
        )?;
        let options: Options =
            serde_json::from_value(serde_json::from_str::<Value>(&cfg)?["options"].clone())?;
        anyhow::ensure!(
            matches!(options.mode.as_str(), "image" | "gray" | "ramp")
                && matches!(options.format.as_str(), "jpeg" | "webp" | "png"),
            "Select an imagery tileset"
        );
        let root = options.output.canonicalize()?;
        let path = if let Some([z, x, y]) = tile {
            anyhow::ensure!(
                z >= options.min_zoom
                    && z <= options.max_zoom
                    && z <= 24
                    && x < (if options.output_epsg == Some(4326) {
                        2
                    } else {
                        1
                    }) << z
                    && y < 1 << z,
                "Invalid imagery coordinate"
            );
            let row = if options.scheme == "tms" {
                (1 << z) - 1 - y
            } else {
                y
            };
            let p = root.join(format!("{z}/{x}/{row}.{}", options.format));
            if !p.try_exists()? && options.skip_empty {
                return Ok(tauri::ipc::Response::new(Vec::<u8>::new()));
            }
            p
        } else {
            root.join(if options.output_epsg == Some(4326) {
                "tilematrix.json"
            } else {
                "tilejson.json"
            })
        }
        .canonicalize()?;
        anyhow::ensure!(
            path.starts_with(&root) && path.metadata()?.len() < 8_388_608,
            "Invalid imagery file"
        );
        Ok(tauri::ipc::Response::new(std::fs::read(path)?))
    })
    .await
}
#[tauri::command]
pub async fn mesh_file(
    app: AppHandle,
    id: String,
    tile: Option<[u32; 3]>,
) -> Result<tauri::ipc::Response, String> {
    background(move || {
        let cfg: String = app.state::<Db>().lock().unwrap().query_row(
            "SELECT config FROM jobs WHERE id=?1 AND status='Completed'",
            [id],
            |r| r.get(0),
        )?;
        let options: Options =
            serde_json::from_value(serde_json::from_str::<Value>(&cfg)?["options"].clone())?;
        let textured = matches!(options.mode.as_str(), "tiles3d" | "model");
        anyhow::ensure!(
            textured || options.mode == "mesh",
            "Expected a completed mesh job"
        );
        let root = options.output.canonicalize()?;
        let file = if let Some([z, x, y]) = tile {
            anyhow::ensure!(
                if options.mode == "model" {
                    z == 0 && y == 0 && x < 10000
                } else {
                    z <= options.max_zoom && z <= 24 && x < (2u32 << z) && y < (1u32 << z)
                },
                "Invalid mesh tile"
            );
            if textured {
                root.join(format!("{z}/{x}/{y}.glb"))
            } else {
                root.join(format!("{z}/{x}/{y}.terrain"))
            }
        } else {
            root.join(if textured {
                "tileset.json"
            } else {
                "layer.json"
            })
        }
        .canonicalize()?;
        anyhow::ensure!(
            file.starts_with(&root)
                && file.metadata()?.len()
                    <= if options.mode == "model" {
                        67108864
                    } else {
                        4_000_000
                    },
            "Invalid terrain file"
        );
        Ok(tauri::ipc::Response::new(std::fs::read(file)?))
    })
    .await
}
#[tauri::command]
pub fn jobs(db: State<Db>) -> Result<Vec<Value>, String> {
    list(&db).map_err(|e| e.to_string())
}
async fn background<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}
#[tauri::command]
pub async fn estimate(options: Options) -> Result<Value, String> {
    background(move || Ok(json!(engine::estimate(&options)?))).await
}
#[tauri::command]
pub async fn enqueue(app: AppHandle, options: Options) -> Result<String, String> {
    background(move||{
 engine::validate(&options)?;if !matches!(options.mode.as_str(),"cog"|"model"|"reproject"){engine::estimate(&options)?;}
 let config=json!({"identity":engine::identity(&options)?,"options":options});
 let id=uuid::Uuid::new_v4().to_string();
 app.state::<Db>().lock().unwrap().execute("INSERT INTO jobs VALUES(?1,?2,'Pending',NULL,(SELECT COALESCE(MAX(position),0)+1 FROM jobs))",(&id,config.to_string()))?;
 Ok(id)
 }).await
}
#[tauri::command]
pub async fn control(app: AppHandle, id: String, action: String) -> Result<(), String> {
    background(move || change(&app, id, &action)).await
}
fn change(app: &AppHandle, id: String, action: &str) -> anyhow::Result<()> {
    let running = app.state::<Running>();
    let mut current = running.lock().unwrap();
    let db = app.state::<Db>();
    let c = db.lock().unwrap();
    let (status, config): (String, String) =
        c.query_row("SELECT status,config FROM jobs WHERE id=?1", [&id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if let Some((key, stop)) = &*current
        && key == &id
    {
        match action {
            "pause" => {
                stop.store(1, Ordering::Relaxed);
                c.execute("UPDATE jobs SET status='Pausing' WHERE id=?1", [id])?;
            }
            "cancel" => stop.store(2, Ordering::Relaxed),
            _ => anyhow::bail!("Job is running"),
        }
        return Ok(());
    }
    match action {
        "remove" => {
            c.execute("DELETE FROM jobs WHERE id=?1", [id])?;
        }
        "up" => {
            c.execute(
                "UPDATE jobs SET position=(SELECT MIN(position)-1 FROM jobs) WHERE id=?1",
                [id],
            )?;
        }
        "start" => {
            anyhow::ensure!(current.is_none(), "Another job is active");
            let cfg: Value = serde_json::from_str(&config)?;
            let mut options: Options = serde_json::from_value(cfg["options"].clone())?;
            anyhow::ensure!(
                engine::identity(&options)? == cfg["identity"],
                "Source changed. Create a new job."
            );
            if status != "Pending" {
                options.resume = true;
                options.overwrite = false;
            }
            let token = Arc::new(AtomicU8::new(0));
            c.execute(
                "UPDATE jobs SET status='Running',report=NULL WHERE id=?1",
                [&id],
            )?;
            *current = Some((id.clone(), token.clone()));
            let app = app.clone();
            std::thread::spawn(move || process(app, id, options, token));
        }
        _ => anyhow::bail!("Invalid command"),
    }
    Ok(())
}
fn process(app: AppHandle, id: String, o: Options, token: Arc<AtomicU8>) {
    let db = app.state::<Db>();
    broadcast(&app);
    let result = engine::run(&o, &token, |p| {
        let _ = db.lock().unwrap().execute(
            "UPDATE jobs SET report=?1 WHERE id=?2",
            (json!(p).to_string(), &id),
        );
        broadcast(&app);
    });
    let status = match (result.is_ok(), token.load(Ordering::Relaxed)) {
        (true, _) => "Completed",
        (_, 1) => "Paused",
        (_, 2) => "Cancelled",
        _ => "Failed",
    };
    let report = match result {
        Ok(p) => json!(p),
        Err(e) => json!({"error":format!("{e:#}")}),
    };
    let next = {
        let running = app.state::<Running>();
        let mut current = running.lock().unwrap();
        let c = db.lock().unwrap();
        let _ = c.execute(
            "UPDATE jobs SET status=?1,report=?2 WHERE id=?3",
            (status, report.to_string(), id),
        );
        *current = None;
        c.query_row(
            "SELECT id FROM jobs WHERE status='Pending' ORDER BY position LIMIT 1",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
    };
    broadcast(&app);
    if status == "Completed"
        && let Some(next) = next
    {
        let _ = change(&app, next, "start");
    }
}

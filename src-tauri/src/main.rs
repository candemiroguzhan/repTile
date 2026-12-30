#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod queue;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Mutex};
use sysinfo::{Disks, System};
use tauri::{Manager, State};
fn data_dir(app: &tauri::AppHandle) -> tauri::Result<PathBuf> {
    if let Some(p) = std::env::var_os("REPTILE_DATA_DIR") {
        return Ok(p.into());
    }
    app.path().app_data_dir()
}
type Db = Mutex<Connection>;
#[tauri::command]
fn resources(sys: State<Mutex<System>>, app: tauri::AppHandle) -> Value {
    let mut s = sys.lock().unwrap();
    s.refresh_cpu_usage();
    s.refresh_memory();
    let dir = data_dir(&app).unwrap();
    let disks = Disks::new_with_refreshed_list();
    let free = disks
        .iter()
        .filter(|d| dir.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space());
    json!({"cpu":s.global_cpu_usage(),"ram":s.used_memory(),"memory":s.total_memory(),"disk":free,"proj":reptile_gdal::proj_version(),"gdal":reptile_gdal::version(),"version":env!("CARGO_PKG_VERSION"),"dir":dir})
}
#[tauri::command]
fn setting(db: State<Db>, key: String, value: Option<String>) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    let c = db.lock().unwrap();
    if let Some(v) = value {
        c.execute("INSERT OR REPLACE INTO settings VALUES(?1,?2)", (&key, v))
            .map_err(|e| e.to_string())?;
    }
    c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(|e| e.to_string())
}
#[tauri::command]
async fn inspect(path: PathBuf, stats: bool) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        reptile_gdal::info(&path, stats).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn elevation_range(path: PathBuf) -> Result<[f64; 2], String> {
    tauri::async_runtime::spawn_blocking(move || {
        reptile_gdal::elevation_range(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn preview(
    path: PathBuf,
    tile: Option<[u32; 3]>,
    style: Option<reptile_gdal::PreviewStyle>,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        reptile_gdal::preview_with_style(&path, tile, style)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn reveal(path: PathBuf) -> Result<(), String> {
    let file = path.canonicalize().map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(file)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn export_info(path: PathBuf, destination: PathBuf) -> Result<(), String> {
    if destination.extension().is_none_or(|e| e != "json") {
        return Err("Choose a new .json file".into());
    }
    let data = inspect(path, false).await?;
    std::fs::File::create_new(destination)
        .map_err(|e| e.to_string())
        .and_then(|f| serde_json::to_writer_pretty(f, &data).map_err(|e| e.to_string()))
}
#[tauri::command]
async fn save_report(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let raw = request
        .headers()
        .get("x-report-path")
        .and_then(|h| h.to_str().ok())
        .ok_or("Missing destination")?;
    if !raw.is_ascii() || !raw.len().is_multiple_of(2) {
        return Err("Invalid destination".into());
    }
    let path = PathBuf::from(
        String::from_utf8(
            (0..raw.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&raw[i..i + 2], 16))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "Invalid encoding")?,
        )
        .map_err(|_| "Invalid path")?,
    );
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Expected PDF".into());
    };
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        || !data.starts_with(b"%PDF-")
        || !data.ends_with(b"%%EOF\n")
    {
        return Err("Choose a new .pdf file".into());
    }
    use std::io::Write;
    let mut file =
        std::fs::File::create_new(&path).map_err(|e| format!("Choose a new PDF filename. {e}"))?;
    file.write_all(data)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())
}
fn main() {
    reptile_gdal::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(queue::Running::default())
        .manage(Mutex::new(System::new_all()))
        .setup(|app| {
            let dir = data_dir(app.handle())?;
            std::fs::create_dir_all(&dir)?;
            let db = Connection::open(dir.join("studio.sqlite"))?;
            db.execute_batch(include_str!("schema.sql"))?;
            app.manage(Mutex::new(db));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            resources,
            setting,
            inspect,
            preview,
            elevation_range,
            reveal,
            export_info,
            save_report,
            queue::jobs,
            queue::mesh_file,
            queue::imagery_file,
            queue::estimate,
            queue::enqueue,
            queue::control
        ])
        .run(tauri::generate_context!())
        .expect("repTile startup failed");
}

#[test]
fn migration_recovers_interrupted_jobs() -> rusqlite::Result<()> {
    let db = Connection::open_in_memory()?;
    let schema = include_str!("schema.sql");
    db.execute_batch(schema)?;
    db.execute("INSERT INTO jobs VALUES ('x','{}','Running',NULL,1)", [])?;
    db.execute_batch(schema)?;
    let status: String = db.query_row("SELECT status FROM jobs WHERE id='x'", [], |r| r.get(0))?;
    assert_eq!(status, "Interrupted");
    Ok(())
}

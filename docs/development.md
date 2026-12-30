# Windows development and distribution

## Local dependencies

The test machine has Windows 11 Enterprise x64, MSVC 19.44, Rust 1.101 stable, Node 24.22.1, npm 11.19.1 and WebView2 159.0.4402.78. Angular CLI and PrimeNG are project-local major version 21. Run scripts/check-environment.ps1 to inspect another machine. The initial dependency download needs internet access, while processing local rasters does not.

Dot-source scripts/setup-dev.ps1 from PowerShell. It downloads pinned MaxRev NuGet packages into native/, verifies SHA-256 against this development snapshot and uses dumpbin and lib from Visual Studio x64 C++ Build Tools to create the GDAL import library. The setup script prepends the runtime and compiler directories to PATH for this shell only. The repository Cargo config supplies GDAL_LIB_DIR, GDAL_DATA and PROJ_DATA. The pinned gdal-sys version ships headers through 3.12. GDAL_VERSION=3.12.0 selects those declarations with the 3.13.4 runtime. Only the tested API subset has been exercised. Recheck exports, header compatibility and driver coverage before upgrading. Existing PostgreSQL and PostGIS installations are left intact.

Use npm ci to reproduce package-lock.json, then npm run tauri dev. The Angular server uses localhost port 14372. Stop if that port belongs to another application. Never load an unrelated page in the privileged desktop webview. Use REPTILE_DATA_DIR to isolate an evaluation profile. The default SQLite path is under %APPDATA%/studio.reptile.gis. Run one instance per profile and one writer per output tree. Use trusted local VRTs only. VRT references are not sandboxed and could point outside the selected directory or to network resources. The map has no online basemap.

## Installer

Run scripts/build-release.ps1 from the project root. npm run tauri build runs the Angular production build, builds the CLI and stages fonts' licenses, Angular notices and the CLI. The Tauri Windows bundle adds runtime DLLs, GDAL data and proj/proj.db. The shell looks for its private directories next to the executable. The uninstalled application can be launched from target/release after the Tauri build. Running plain cargo build --release afterwards replaces that desktop binary with a build targeting the dev server. Build again via Tauri or use cargo build --release -p reptile-studio --features custom-protocol after preparing the assets.

The x64 NSIS executable under target/release/bundle/nsis is for internal evaluation. Run it interactively and follow the setup wizard. Windows must have WebView2 available for an offline installation. The default Tauri bootstrapper may need internet on machines missing WebView2. The installer is unsigned and has not been installed on a clean machine. Review docs/NOTICES.txt, collect missing transitive notices, verify redistribution terms, test offline install, upgrade and uninstall on a clean VM, and sign the release before public distribution.

## Validation

Run cargo fmt --check, cargo clippy --workspace --all-targets, cargo test --workspace and npm test. To repeat the desktop smoke test, first create the local fixture if absent, build using Tauri, then run the harness with the application closed.

```powershell
cargo run -p reptile-gdal --example fixture -- "native/test area.tif"
npm run tauri build
node scripts/smoke.cjs
```

The smoke test launches a temporary WebView2 profile with loopback debugging on port 19343, exercises the actual desktop IPC, verifies the job report, opens a raster, checks the rendered map size, tests pause, restart, cancellation and history removal, and exits. Screenshots and generated test files stay under native/.

## Benchmarks

```powershell
./scripts/run-benchmarks.ps1 -Raster "native/test area.tif" -Workers 1,4 -Metatiles 1,2,4,8
$env:REPTILE_BENCH_INPUT=(Resolve-Path "native/test area.tif").Path
cargo bench -p reptile-gdal --bench tiles
```

The PowerShell runner writes a unique directory under native/benchmarks containing independent PNG trees, process logs, results.json and results.csv. Import results.json on the Benchmark page. The default worker sweep skips counts above logical CPU availability. The optional -Reference path requires a compatible external gdal.exe with raster tile support. Verify equivalent options before comparing. Do not use production output directories for benchmarks.

First and repeat runs are labelled first and warm. There is no OS cache flush and no guaranteed cold measurement. Peak working set is sampled, CPU percent is process CPU time divided by wall time and logical CPU count. Times include process startup. Other build activity can affect results. Do not infer production performance from the tiny synthetic fixture.

## Terrain checks

Create an optional second, synthetic relief fixture with `cargo run -p reptile-gdal --example relief -- native/synthetic-relief.tif` before running scripts/smoke.cjs. The fixture is intentionally artificial and must never be treated as measured terrain. With both inputs present, the harness exports an analytical gradient using the desktop form, checks the result via scripts/verify-mesh.cjs, opens the Cesium view, then creates a second pyramid and changes the displayed job. Run the harness after packaging has finished to prevent Windows file lock conflicts.

scripts/verify-mesh.cjs is specific to the small smoke fixture. It verifies the encoded mesh using the installed CesiumJS decoder and compares 65 samples for each neighboring edge pair. The dependency's optional WebAssembly codecs can emit blocked compilation warnings under the WebView content security policy. The quantized-mesh reader and gzip stream do not require them. Do not enable unsafe-eval to suppress those warnings.

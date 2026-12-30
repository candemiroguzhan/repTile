# Development checklist

## Implemented and checked

- [x] Workstation inspection, isolated GDAL runtime and project-local npm dependencies
- [x] Cargo workspace, Angular standalone UI, Tauri 2 shell and SVG/PNG/ICO branding
- [x] Dark/light theme, persisted preferences, real resource sampling and SQLite history
- [x] GDAL inspection, optional statistics and histogram, binary thumbnails and CLI info
- [x] Offline MapLibre imagery, extent and grid controls, 64-entry map cache setting
- [x] GDAL Warp MEM pipeline, lazy parallel metatiles, progress and atomic tile writes
- [x] PNG, JPEG, WebP, XYZ/TMS, explicit elevation modes, configuration file overrides
- [x] Persistent jobs, restart recovery, pause/resume, cancel and history removal
- [x] Rust formatting, Clippy, five Rust tests including the multi-case integration pipeline, eleven Angular tests
- [x] Angular production build, release builds, Windows NSIS packaging
- [x] Desktop smoke with isolated profile, inspection, binary preview, 10 PNG tiles, visible map, pause/resume to completion and cancellation
- [x] CLI smoke with 25 WebP tiles and an isolated Turkish path test of four 512 px JPEG TMS tiles and resume
- [x] PowerShell measurements for 1 and 4 workers at 1, 2, 4 and 8 metatile sizes with JSON/CSV; chart import implemented

## Terrain and controls update

- [x] Synchronize numeric zoom inputs and sliders, order bounds and debounce tile estimates
- [x] Verify encoder quality at 10 and 95, limit controls to supported formats and disable background on transparency
- [x] Separate terrain options and presets, enforce single-band Terrain-RGB, display physical ranges and render relief previews
- [x] WebView2 regression test for slider changes, encoder controls and 10 Terrain-RGB PNGs exported from a synthetic scaled Float32 VRT with NoData

## Cesium update

- [x] Add the geographic grid, connected root pyramid, GZip Quantized Mesh output, layer metadata, single-band validation and byte-verified resume
- [x] Test the binary layout and corrupted mesh repair against a synthetic negative-height DEM
- [x] Check all 30 fixture tiles with CesiumTerrainProvider, including vertex edge lists, height interpolation and neighboring boundaries
- [x] Add completed-job preview via local IPC, fit, contour display, height multiplier and 2D return controls
- [ ] Validate edge differences and memory use on large surveyed DEMs in multiple projections. Review the zero-filled boundary behavior before engineering use.

## Open before production use

- [ ] Validate huge BigTIFF, COG, VRT and real agency imagery, including palette, internal masks, complex alpha, NoData and band-order edge cases
- [ ] Split antimeridian ranges and validate polar footprints. Current extent is a single geographic envelope. Extent selection schedules intersecting whole tiles.
- [ ] Verify pixel accuracy, seams and resampling margins against an independent GDAL reference for non-uniform rotated and nonlinear sources
- [ ] Expand source, typed window, writer and encoder interfaces beyond the current GDAL adapter. Add explicit DEM/DTM/DSM tagging and vertical CRS interpretation.
- [ ] Replace file-attribute identity with content-aware fingerprints and VRT dependency tracking; avoid rewarping valid metatiles during resume
- [ ] Enforce process memory limits, profile native caches, tune worker and buffer reuse, constrain concurrent previews
- [ ] Complete Turkish localization, keyboard and accessibility tests, named presets, online map options, estimated compressed size with uncertainty and output-drive free space
- [ ] Complete persistent bounded processing logs and live monitor charts, precise job accounting across resumed runs, processing errors and queue races
- [ ] Add more Angular DOM tests for selection, settings, forms and navigation. Split the large workspace component into feature modules.
- [ ] Run external GDAL comparison, controlled cold-cache tests, disk I/O counters, full scaling sweep and Criterion measurements
- [ ] Harden VRT access, check all redistribution licenses, sign installer and test a clean Windows system without developer tools

Advanced raster, terrain mesh, service and performance research work is tracked in roadmap.md. Disabled actions in the sidebar have no processing implementation.

### Local derived products
- [x] Overlay completed image jobs or an orthophoto on local Cesium terrain
- [x] COG conversion with lossless compression, overview controls and output checks
- [x] Textured terrain GLB pyramid and Cesium preview
- [x] LAS and LAZ to GLB point batches, placement of embedded GLBs
- [ ] Spatial point octrees, progressive point sampling and model subdivision
- [ ] Verify mixed LOD seams, real survey control points and large cloud memory usage

- [x] Ortho Generator with source, web, geographic and local projection options
- [x] Standalone GDAL reprojection and bilingual section help
- [x] Process Report preview and offline PDF export from stored jobs or JSON

- [x] Optional Windows OpenCL RGB bilinear sampling, CPU fallback, GPU metatile counts and a comparison script
- [ ] GPU reprojection, overview downsampling, masked imagery and GPU encoding

- [x] Driver-only CUDA sampling, source WKT support, local resolution recommendation and high-count warning
- [x] Textured terrain 3D Tiles shortcut and optional GPU sampling for eligible geographic textures

- [x] Dedicated 3D Tiles Generator, OBJ geometry partitioning and shaded DEM export without imagery

- [x] OBJ material libraries, JPEG diffuse maps, UV remapping, spatial subdivision and REPLACE hierarchy with simplified parents
- [x] Removed unused processing placeholder and retained saved startup workspaces
- [ ] Out-of-core mesh ingestion and cross-tile simplification constraints

# repTile — Geospatial Raster Processing Studio

Small tiles. Massive worlds.

Windows x64 development preview. The desktop application and CLI use the same in-process raster engine. No service or account is required.

## Run on this workstation

Open `target/release/reptile-studio.exe` after a Tauri build. Keep the adjacent DLLs, proj and gdal-data directories together. The single NSIS installer is produced under `target/release/bundle/nsis/`. Use the installed WebView2 runtime for offline use. See [development](docs/development.md) for setup, limitations and release checks.

1. Open a local georeferenced TIFF or trusted VRT. Drag and drop is supported.
2. Check the spatial reference and bands in Raster Inspector. Request statistics explicitly for large sources.
3. In Ortho Generator select one input, choose an empty directory, and set a small zoom range first. Use a distinct destination for each input.
4. Use image mode for byte imagery. For elevation choose gray, ramp, or terrain. Terrain requires transparent PNG. Values must be in metres after applying the band scale and offset.
5. Start processing or enqueue the selection. Starting a job also drains pending jobs on success. Inspect output and errors in Job Manager. Remove only removes the history record.

## Terrain Generator

Open Terrain Generator and add a single-band elevation raster (DEM, DSM or DTM) with a valid CRS. Confirm its vertical datum and units. A CRS label alone does not establish what the height is relative to. RGB orthophotos cannot provide elevation values. The terrain workspace has separate output options and a separate saved preset.

- Terrain-RGB fixes the encoder to transparent PNG. NoData is transparent. Decoding in metres is -10000 + (65536 R + 256 G + B) / 10. The map shows a color relief preview. Its display limits have no effect on encoded heights.
- Grayscale and color ramp use the minimum and maximum for the visualization and exported pixel colors. Values outside the interval saturate at the endpoints.
- Fit range scans the source in 512-pixel windows on request. It excludes masked and non-finite samples and applies band scale and offset. For a constant surface the display maximum is raised by one. The operation may take time on large sources.
- For a mesh, choose **Cesium Quantized Mesh** under Encoding. Select an empty output folder and maximum level. Start processing, then open the completed output with **3D · Cesium** in Terrain Generator or Job Manager. Use Ctrl + drag to orbit and the wheel to zoom. The height multiplier affects the view only. Click 2D to return to the source map.

## Cesium terrain pyramids

Use one georeferenced elevation band in metres relative to the WGS84 ellipsoid. The exporter applies source scale and offset without geoid correction. Check heights with **Fit range** before processing. The selected range controls the display ramp. NoData and uncovered regions become zero-height surface, which can produce steep walls along gaps or boundaries. This is unsuitable for interpreting those gaps as measured elevations.

The output includes layer.json, gzip-compressed z/x/y.terrain tiles, metadata.json and processing-report.json. Unlike raster output, the projection is geographic EPSG:4326 with south-origin TMS rows. Both level-zero roots are present. All parents up to the maximum level are generated. Each tile has a 65 × 65 grid with 8192 triangles. Nominal horizontal spacing in degrees is 180 / (64 × 2^level). Select the level for the DEM resolution and inspect the estimated count before starting. Very small features can disappear on coarse levels. The emitter does not perform adaptive simplification or write normal extensions. Cesium creates skirts from edge lists.

CLI example (after setup and building the CLI):

    target/release/reptile.exe tile --input dem.tif --output terrain --mode mesh --max-zoom 12 --threads 4

Mesh output always starts at level 0 and ignores raster image encoding, tile size and XYZ layout choices. Use a dedicated destination. For external hosting, serve .terrain with Content-Encoding gzip and Content-Type application/vnd.quantized-mesh. The built-in preview uses only local IPC and requires a completed job in this profile. Keep its output folder in place.

## Tile controls

Drag either zoom slider or type a value from 0 through 24. Crossing a limit moves the other endpoint to keep the interval ordered. The tile count refreshes after a short debounce. Quality ranges from 1 to 100 for JPEG and lossy WebP. Transparent output ignores the background color. JPEG always composites onto the selected background.

## Build

Run PowerShell at the repository root with the x64 MSVC build tools installed.

```powershell
./scripts/check-environment.ps1
. ./scripts/setup-dev.ps1
npm install
npm run tauri dev
npm test
cargo test --workspace
cargo clippy --workspace --all-targets
npm run build
cargo build --release
npm run tauri build
```

Use the Tauri build for the embedded desktop UI. Plain Cargo builds without the custom-protocol feature expect the local development server.

## Command line

```powershell
. ./scripts/setup-dev.ps1
cargo run -p reptile-gdal --example fixture -- "native/demo.tif"
target/release/reptile.exe info --input native/demo.tif --json
target/release/reptile.exe tile --input native/demo.tif --output native/demo-tiles --min-zoom 8 --max-zoom 10 --tile-size 256 --format webp --scheme xyz --quality 90 --threads 4 --memory-limit 2048 --metatile 2 --resampling bilinear --skip-empty
target/release/reptile.exe tile --config docs/example.json --threads 2 --resume
```

Ctrl+C requests cooperative cancellation. CLI flags override camelCase JSON. Use a new destination when the configuration changes. Each tree contains metadata.json, tilejson.json, processing-report.json and z/x/y.ext files.

[Design](docs/architecture.md) · [Checklist](docs/progress.md) · [Roadmap](docs/roadmap.md) · [Notices](docs/NOTICES.txt)

## Orthophotos, COG and 3D Tiles

* In Terrain Generator create a Cesium Quantized Mesh job from a georeferenced single-band elevation raster. Open the completed job with **3D**. Choose a completed XYZ or TMS image job or add an overlapping 8-bit orthophoto with **+ Orthophoto**. Zoom into the image coverage and adjust opacity. The DEM supplies the elevation. No online elevation service is involved.
* For portable textured terrain choose **3D Tiles · GLB** with the DEM selected, choose an 8-bit RGB/RGBA orthophoto, and select a new destination. The footprint is their shared extent, capped at 10 degrees along each axis. Local levels 0 through 5 use 65 × 65 samples per tile and embedded PNG textures. Level 5 can generate 1,365 GLBs. Keep tileset.json and its numbered subdirectories together.
* **3D Tiles · LAS / LAZ / GLB** uses an empty output directory. LAS and LAZ require the horizontal EPSG code, traditional GIS x/y order and ellipsoid heights in metres. Points are streamed in input order in batches up to 100,000, with RGB or intensity. Batches use additive refinement without decimation. Test preview on small areas first. Self-contained Y-up GLB models up to 64 MiB require the WGS84 longitude, latitude and ellipsoid altitude of their origin and a bounding radius in metres that encloses the whole model. The east-north-up placement preserves model scale. This packages one existing model and does not reconstruct buildings from an orthophoto.
* **COG Converter** converts the selected dataset into a new tiled GeoTIFF with internal overviews and lossless DEFLATE, LZW or ZSTD compression. Choose a new filename. Resampling controls overview generation. Check the resulting metadata using **Inspect COG**.

~~~powershell
reptile cog --input dem.tif --output dem.cog.tif --compression deflate --block-size 512 --resampling average
reptile tile --mode tiles3d --input dem.tif --ortho photo.tif --output terrain3d --min-zoom 0 --max-zoom 2
~~~

Use compatible horizontal and vertical reference systems. No geoid correction is applied. A local preview does not verify survey accuracy.

## Projection and reporting
Ortho Generator defaults to the input CRS. EPSG:3857 uses WebMercatorQuad with TileJSON. EPSG:4326 uses two geographic roots. Other horizontal systems use a local square covering the full source with a north-west origin. For these non-Mercator outputs retain tilematrix.json. At level z the span is rootSpan / 2^z. TMS counts rows from the south. The preview grid remains Web Mercator. Choose 3857 or 4326 for Cesium draping. CLI tile accepts --output-epsg and preserves its previous 3857 default.
Reprojection creates a new tiled GeoTIFF with GDAL-selected pixel spacing and extent. Choose nearest for categories.
Open Job Manager and select Process Report for a job or import processing-report.json. Save PDF writes a new file. A4 pages are rendered as images, so text is not searchable. Standalone measurements lack the job configuration. Counts refer to the recorded execution.

## Hybrid orthophoto processing

Ortho Generator → Performance → GPU · CUDA / OpenCL enables Windows GPU sampling. CUDA uses the NVIDIA driver directly with an embedded PTX kernel. OpenCL is the fallback. The CLI equivalent is --gpu. Ortho Generator initializes with Max performance before loading stored preferences. This profile enables GPU, uses automatic workers, targets 60% of available RAM (1–16 GiB) and assigns one quarter to GDAL. With at least 12 GiB budget it groups 256 px tiles into 8 × 8 metatiles or 512 px tiles into 4 × 4. The profile does not change the zoom range. Workers 0 selects CPU concurrency based on the hardware and memory budget. A worker handles one metatile at a time, so small levels may expose fewer parallel tasks.

The accelerator supports north-up, unmasked, three-band 8-bit RGB, bilinear interpolation, matching EPSG codes or unchanged source WKT and output pixel spacing no larger than the source along either axis. The driver needs CUDA support for the embedded sm_70 PTX or a compatible OpenCL device with double precision. NVIDIA is preferred when available. GDAL handles other windows and fallback. CPU workers still read source windows, encode output and write files. GPU device initialization alone does not establish GPU use. Check gpuMetatiles in processing-report.json. A value of zero means no metatile used the device.

For a repeatable comparison from a configured Windows shell run:

~~~powershell
./scripts/compare-gpu.ps1 -InputPath "C:\data\ortho.tif" -Epsg 4326 -Zoom 12 -Threads 0 -Rounds 3
~~~

Choose the input EPSG and a small area at a suitable native or finer zoom. Each run writes a separate tree under a new gpu-comparison folder. Budget disk space for six complete copies. Seconds is engine time and WallSeconds includes launching the CLI. Disk caches are not cleared. GPU acceleration can cost more than it saves on small jobs. The comparison test uses a one-unit RGB tolerance and requires identical alpha. Set REQUIRE_GPU=1 in the test environment to require actual GPU execution on Windows.

## 3D Tiles Generator
Open **Processing → 3D Tiles Generator**. Choose DEM / DSM for single-band georeferenced elevations. Leave the orthophoto field empty to generate shaded terrain or provide overlapping RGB imagery. Choose OBJ / GLB · LAS / LAZ for models and point clouds. Supply an empty destination and open the completed job in Cesium.

### Photogrammetry with OBJ, MTL and JPEG

Select the OBJ file under **3D Tiles Generator → OBJ / GLB · LAS / LAZ**. Supply local metre coordinates with Y up and enter the WGS84 origin longitude, latitude and ellipsoid altitude. Use a fresh output folder. Keep the OBJ, material libraries and texture directories together until the job finishes. The exported tileset uses embedded JPEG images and does not require these input files for viewing.

Use one relative mtllib filename per line, one newmtl section per material and map_Kd with a plain relative JPG or JPEG filename. Materials can specify a Kd multiplier. Paths may contain spaces and must resolve within the OBJ directory. Supply vt coordinates and faces using vertex/texture or vertex/texture/normal indices. Negative indices are supported. OBJ V coordinates are converted to glTF image coordinates. Triangulate concave faces and polygons with more than four corners first. Supplied normals, other material maps and map_Kd command options are unsupported. Untextured geometry still works.

The triangle target controls subdivision. The depth limit counts the root as level one. Dense regions split along the longest spatial axis with median fallback for skewed distributions. Leaf GLBs retain all original triangles even if the depth limit prevents reaching the target. REPLACE parents use vertex clustering with material and UV boundaries. The geometric error is an estimate based on the bounding radius. Independent simplification may produce seams at mixed levels. Small meshes can have fewer levels than requested.

The texture limit is the maximum edge in pixels. Textures with non-repeating UVs are cropped to a tile footprint with a filtering margin. Reduced images are JPEG encoded at quality 92. Each GLB is limited to 64 MiB. OBJ and GLB inputs are limited to 64 MiB, MTL files to 16 MiB and individual JPEGs to 128 MiB / 100 megapixels. Mesh import holds geometry in RAM. LAS / LAZ uses additive batches without decimation.

CLI configuration for the tile command can include an obj object such as {"triangles":16000,"textureSize":4096,"levels":6} alongside mode "model", input, output and placement.

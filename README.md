<p align="center">
  <img src="public/assets/branding/reptile-logo.svg" width="" height="88" alt="repTile chameleon logo">
</p>

# Geospatial Raster Processing Studio

**Small tiles. Massive worlds.**

![Version 0.1.0](https://img.shields.io/badge/version-0.1.0-16A34A)
![Platform Windows x64](https://img.shields.io/badge/platform-Windows%20x64-0078D4)
![Rust 2024](https://img.shields.io/badge/Rust-edition%202024-DEA584)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB)
[![License draft](https://img.shields.io/badge/license-Custom%20Dual%20License%20draft-64748B)](LICENSE)

repTile is a Windows desktop application and command-line toolkit for processing geospatial rasters, elevation models, and photogrammetric meshes. It turns local datasets into map tiles, terrain pyramids, Cloud Optimized GeoTIFFs, and 3D Tiles. The desktop application and CLI share a Rust engine backed by GDAL and PROJ. Processing runs locally without an account or hosted service.

**Release status** · v0.1.0 development preview. See the [release notes](CHANGELOG.md).

## Features

| Workspace | Capabilities |
| --- | --- |
| **Raster Inspector** | Inspect bands, CRS and WKT, resolution, bounds, NoData, scale and offset. Request statistics on demand and export metadata as JSON. |
| **Map Preview** | Inspect raster imagery on an offline map with windowed preview reads, opacity, geographic coordinates, and extent selection. |
| **Ortho Generator** | Export PNG, JPEG, or WebP tiles in XYZ or TMS. Preserve the source CRS or choose a target EPSG code. Configure zoom, resampling, metatiles, workers, and memory. |
| **Terrain Generator** | Generate Terrain-RGB PNG or Cesium Quantized Mesh. Preview local elevation in Cesium and drape compatible imagery tile sets or a georeferenced orthophoto. |
| **3D Tiles Generator** | Export 3D Tiles 1.1 from DEM with optional orthophoto, textured OBJ with MTL and JPEG, self-contained GLB, or LAS/LAZ. Open the result in the built-in Cesium preview. |
| **COG Converter** | Create Cloud Optimized GeoTIFFs with lossless DEFLATE, LZW, or ZSTD compression and internal overviews. |
| **Reprojection** | Warp a georeferenced raster into a selected EPSG coordinate system and export a new GeoTIFF. |
| **Job Manager** | Track local processing jobs and reports. Pause or resume supported jobs, cancel processing, and export A4 PDF reports with figures and tables. |

The desktop interface includes English and Turkish labels, light and dark themes, and contextual help for processing parameters.

## Example workflows

### Generate orthophoto tiles

1. Open a georeferenced TIFF or trusted VRT and verify its CRS in **Raster Inspector**.
2. In **Ortho Generator**, select the output projection and an empty output folder.
3. Choose the tile format, zoom range, and processing extent. Check the estimated tile count before exporting.
4. Start the job and review the output in **Job Manager**.

EPSG:3857 produces Web Mercator tiles with `tilejson.json`. EPSG:4326 and local projection exports include `tilematrix.json`. Local zoom levels describe subdivisions of the source footprint and differ from web map zoom levels.

### Generate terrain and 3D Tiles

- For a Cesium terrain provider, choose **Quantized Mesh** in **Terrain Generator** and use the exported `layer.json` and `.terrain` files.
- For a portable terrain model, choose **DEM / DSM** in **3D Tiles Generator**. Add overlapping RGB imagery for a textured model or leave it unset for shaded terrain.
- For a photogrammetric mesh, select its OBJ and keep the referenced MTL and JPEG files alongside it or in its subfolders. Specify the WGS84 origin and ellipsoid height. Adaptive subdivision creates full-detail leaf tiles and simplified parent LODs. The exported GLBs embed their textures.
- For LAS/LAZ, specify the source EPSG code and use ellipsoid heights in metres. The exporter writes additive point batches. Self-contained GLB models can also be placed and packaged.

Keep `tileset.json` together with its referenced GLB files. See the [workflow reference](docs/workflows.md) for coordinate conventions, input limits, and examples.

## Performance

The Rust engine schedules metatiles across CPU workers and reads raster windows through GDAL. On Windows, supported same-CRS 8-bit RGB jobs can accelerate bilinear sampling with CUDA or OpenCL. Eligibility depends on raster layout, masks, and sampling resolution. GDAL handles other cases. Encoding and file output run on the CPU.

A full export of the **38,217 × 28,026 px Manisa Selendi orthophoto** at 10 cm source resolution produced **64,193 PNG tiles** at local levels 0–8 in **164.18 seconds**, including CLI startup. The run used a 24-worker pool, an RTX 5090 Laptop GPU, 8×8 metatiles, and a 4 GiB GDAL cache. CUDA processed 768 metatiles. All PNG files passed structural and checksum validation. This is one measured run on that dataset and hardware.

Use [the benchmark scripts](docs/development.md#benchmarks) to measure your own workload. CUDA and OpenCL require a compatible driver and are optional for CPU processing.

## Requirements and setup

- Windows 11 x64 with Microsoft Edge WebView2 Runtime
- Rust stable with the Windows MSVC toolchain and Visual Studio C++ x64 Build Tools
- Node.js 24 LTS and npm
- Internet access for initial dependencies

From the repository root in PowerShell:

```powershell
./scripts/check-environment.ps1
. ./scripts/setup-dev.ps1
npm ci
npm run tauri dev
```

The setup script downloads the pinned native GDAL runtime and configures the current shell. To build the Windows NSIS installer:

```powershell
npm run tauri build
```

The default installer output is `target/release/bundle/nsis/`. Current Windows packages are unsigned development builds. See the [Windows development and distribution guide](docs/development.md) for packaging and release checks.

### Command line

Build the shared CLI from the configured PowerShell session:

```powershell
cargo build --locked --release -p reptile

.\target\release\reptile.exe info --input "ortho.tif" --json
.\target\release\reptile.exe tile --input "ortho.tif" --output "tiles" --output-epsg 3857 --min-zoom 12 --max-zoom 16 --format webp
.\target\release\reptile.exe cog --input "ortho.tif" --output "ortho.cog.tif" --compression deflate
```

The `tile` command also accepts `--config path.json`. Explicit CLI flags override values in the config. See the [example job](docs/example.json).

## Architecture

| Component | Responsibility |
| --- | --- |
| `crates/reptile-core` | Tile coordinates, grid and extent mathematics, and shared raster contracts |
| `crates/reptile-gdal` | GDAL and PROJ integration, parallel raster processing, terrain encoding, COG, and 3D Tiles export |
| `crates/reptile-cli` | Command-line inspection and export using the shared engine |
| `src-tauri` | Tauri 2 application shell, typed IPC, SQLite job history and settings, Windows packaging |
| `src` | Angular 21 and TypeScript interface using PrimeNG, Tailwind CSS, Lucide, MapLibre, Cesium, and ECharts |
| `scripts` and `docs` | Development setup, benchmarks, smoke tests, and technical documentation |

See the [architecture overview](docs/architecture.md) and [roadmap](docs/roadmap.md).

## Testing and contributions

```powershell
npm run build
npm test
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test --workspace
```

Bug reports and contributions are welcome. For raster and terrain issues, include the CRS, source dimensions, export settings, and relevant job report. Share only sample datasets you have permission to publish. For performance reports, include the CPU, GPU driver, format, zoom range, metatile size, and elapsed time.

## Author

**Oğuzhan CANDEMİR** · Geospatial Software Engineer  
GitHub [@candemiroguzhan](https://github.com/candemiroguzhan)

## Licensing

The proposed **repTile Custom Dual License** offers noncommercial use under the published terms and commercial use under a separate written agreement. The [license text](LICENSE) is a draft pending copyright holder approval. Third-party dependencies retain their own licenses. See [third-party notices](docs/NOTICES.txt).

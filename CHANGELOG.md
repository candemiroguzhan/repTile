# Release notes

## v0.1.0 · Initial Windows development preview

- Offline raster inspection and map preview with GDAL and MapLibre.
- Orthophoto tiling with source or target CRS, XYZ and TMS layouts, and optional CUDA or OpenCL sampling for eligible imagery.
- Terrain-RGB and Cesium Quantized Mesh export with offline 3D preview.
- 3D Tiles export from terrain, textured OBJ, GLB, and LAS/LAZ. Textured OBJ exports use adaptive subdivision and multiple levels of detail.
- Cloud Optimized GeoTIFF conversion, raster reprojection, persistent jobs, and PDF processing reports.
- Windows x64 NSIS packaging and a CLI backed by the same Rust processing engine.

See the [Windows distribution notes](docs/development.md#installer) for installer status and the [workflow reference](docs/workflows.md) for processing limits.

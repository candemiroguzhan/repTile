# Processing workflows

## Raster tiles and projections

Read the source CRS in Raster Inspector before exporting. Inspect full statistics only when needed because large rasters can require a scan. Keep VRTs and their referenced files together and open only trusted VRTs.

Choose an empty output directory per export. XYZ numbers rows from the north and TMS from the south. EPSG:3857 uses the Web Mercator grid. EPSG:4326 uses two geographic roots. Other horizontal systems use a local square grid anchored at the upper-left source extent. At level z, the tile span is rootSpan / 2^z. Keep the associated tile matrix metadata with the image files. The 2D preview grid is Web Mercator.

Use **Fit source resolution** for a starting zoom range. More levels can quadruple tile counts without adding source detail. Select EPSG:3857 or EPSG:4326 when the output needs to drape on Cesium terrain.

The performance profile selects automatic CPU workers and a budget based on available RAM. Eligible GPU sampling requires bilinear resampling of an unmasked, north-up three-band Byte raster in the same CRS at native or finer pixel spacing. See gpuMetatiles in processing-report.json for actual GPU activity.

## Terrain

Choose a single-band DEM, DSM, or DTM with a valid CRS. Check whether heights are ellipsoidal or orthometric and apply the appropriate correction upstream. The application does not infer vertical datum or perform geoid correction.

Terrain-RGB uses lossless PNG and encodes elevations in 0.1 m increments with a -10,000 m offset. Cesium Quantized Mesh uses geographic TMS, two roots, 65 × 65 samples per tile, and all parent levels starting at level zero. Its uncovered samples are filled at 0 m. Open a completed mesh in Cesium to drape overlapping imagery. Opacity and height exaggeration change the preview.

## 3D Tiles Generator

### DEM and orthophoto

Select a single-band elevation raster. Optional 8-bit RGB/RGBA imagery must overlap it. With imagery the exporter uses the shared extent. With no imagery it generates shaded terrain. The local extent is capped at 10 degrees along each axis. Depth 5 allows up to 1,365 GLB files. Heights are interpreted as metres in the WGS84 ellipsoid frame.

### Textured OBJ

Select local metre coordinates with Y up and enter the WGS84 origin longitude, latitude and ellipsoid height. Use one relative mtllib filename per line and map_Kd with a plain relative JPG or JPEG filename. Use usemtl and vt for textured faces. Paths may contain spaces and must resolve within the OBJ directory. Triangulate concave faces and polygons with more than four corners. Alternate material maps, supplied normals and map_Kd options are outside current support.

The triangle target drives spatial subdivision. The maximum LOD count includes the root. Leaves preserve original triangles even when the depth limit prevents reaching the triangle target. REPLACE parents use vertex clustering with material and UV boundaries. Geometric error is estimated from bounds, and independently simplified tiles may show seams at mixed levels. Non-repeating textures can be cropped with a filtering margin. GLBs embed JPEG images.

OBJ and GLB inputs are limited to 64 MiB, MTL files to 16 MiB, and JPEG files to 128 MiB and 100 megapixels each. Each output GLB is limited to 64 MiB. OBJ geometry is held in RAM. CLI model jobs can include an obj object with triangles, textureSize and levels alongside input, output, mode "model" and placement.

### LAS, LAZ and GLB

Give LAS or LAZ the source horizontal EPSG code, traditional GIS x/y order and ellipsoid heights in metres. Points are streamed in batches of at most 100,000. The exporter preserves RGB where available, with intensity as a fallback. It uses additive batches without decimation. For GLB, use embedded resources, Y-up metres, an explicit WGS84 origin and a bounding radius enclosing the entire model.

## COG, reprojection and job reports

COG conversion regenerates internal overviews using the selected resampling. Choose a new filename. Reprojection asks GDAL to derive the output extent and spacing and warp into a new GeoTIFF. Use nearest neighbour for categorical values.

Open a stored job in **Job Manager → Process Report** or import a standalone processing-report.json. Standalone reports only show fields available in the JSON. The A4 PDF pages use rendered images. Removing job history leaves its exported files on disk.

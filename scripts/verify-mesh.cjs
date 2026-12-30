// Decode every tile in the small synthetic smoke pyramid with the actual Cesium reader.
const C = require("cesium"),
  fs = require("node:fs"),
  path = require("node:path"),
  assert = require("node:assert/strict");
const { gunzipSync } = require("node:zlib");
const root = process.argv[2];
const layer = JSON.parse(fs.readFileSync(path.join(root, "layer.json")));
function local(resource) {
  const derive = resource.getDerivedResource.bind(resource);
  resource.getDerivedResource = (opts) => local(derive(opts));
  resource.fetchJson = async () => layer;
  resource.fetchArrayBuffer = async () => {
    const tile = new URL(resource.url).pathname.slice(1);
    assert.match(tile, /^\d+\/\d+\/\d+\.terrain$/);
    return Uint8Array.from(gunzipSync(fs.readFileSync(path.join(root, tile))))
      .buffer;
  };
  return resource;
}
(async () => {
  const provider = await C.CesiumTerrainProvider.fromUrl(
    local(new C.Resource({ url: "https://offline.invalid/" })),
  );
  let count = 0,
    shared = 0,
    maxDelta = 0;
  const edges = new Map();
  function compare(key, ids, data, along) {
    const current = Array.from(ids)
      .sort((a, b) => along[a] - along[b])
      .map(
        (i) =>
          data._minimumHeight +
          (data._heightValues[i] / 32767) *
            (data._maximumHeight - data._minimumHeight),
      );
    const previous = edges.get(key);
    if (previous) {
      shared++;
      for (let i = 0; i < current.length; i++)
        maxDelta = Math.max(maxDelta, Math.abs(previous[i] - current[i]));
    } else edges.set(key, current);
  }
  for (const [z, ranges] of layer.available.entries()) {
    for (const r of ranges)
      for (let x = r.startX; x <= r.endX; x++)
        for (let y = r.startY; y <= r.endY; y++) {
          const data = await provider.requestTileGeometry(x, 2 ** z - y - 1, z);
          assert(data instanceof C.QuantizedMeshTerrainData);
          assert.equal(data._indices.length, 64 * 64 * 6);
          for (const edge of ["west", "south", "east", "north"])
            assert.equal(data["_" + edge + "Indices"].length, 65);
          compare(
            [z, x, y, "v"].join(),
            data._westIndices,
            data,
            data._vValues,
          );
          compare(
            [z, x + 1, y, "v"].join(),
            data._eastIndices,
            data,
            data._vValues,
          );
          compare(
            [z, x, y, "h"].join(),
            data._southIndices,
            data,
            data._uValues,
          );
          compare(
            [z, x, y + 1, "h"].join(),
            data._northIndices,
            data,
            data._uValues,
          );
          count++;
        }
  }
  console.log("Shared edges", shared, "max difference (m)", maxDelta);
  assert(shared > 0 && maxDelta < 0.02);
  const sample = await C.sampleTerrain(provider, layer.maxzoom, [
    C.Cartographic.fromDegrees(32.512, 39.488),
  ]);
  console.log("Decoded", count, "tiles, centre height (m)", sample[0].height);
  assert(Math.abs(sample[0].height - 205) < 3);
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});

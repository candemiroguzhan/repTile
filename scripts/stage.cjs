const fs = require("node:fs");
fs.mkdirSync("native/package", { recursive: true });
for (const [source, name] of Object.entries({
  "node_modules/cesium/LICENSE.md": "Cesium-LICENSE.md",
  "node_modules/cesium/ThirdParty.json": "Cesium-ThirdParty.json",
  "target/release/reptile.exe": "reptile.exe",
  "node_modules/@fontsource/inter/LICENSE": "Inter-LICENSE.txt",
  "node_modules/@fontsource/jetbrains-mono/LICENSE":
    "JetBrainsMono-LICENSE.txt",
  "dist/reptile/3rdpartylicenses.txt": "frontend-licenses.txt",
}))
  fs.copyFileSync(source, "native/package/" + name);

const { chromium } = require("playwright-core");
const { spawn } = require("node:child_process");
const path = require("node:path");
const fs = require("node:fs");
(async () => {
  const exe = path.resolve(
    process.env.REPTILE_TEST_EXE || "target/release/reptile-studio.exe",
  );
  const dir = fs.mkdtempSync(path.resolve("native/smoke-"));
  const port = 19343;
  const child = spawn(exe, [], {
    windowsHide: true,
    env: {
      ...process.env,
      REPTILE_DATA_DIR: dir,
      APPDATA: dir,
      LOCALAPPDATA: dir,
      WEBVIEW2_USER_DATA_FOLDER: dir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
        "--remote-debugging-address=127.0.0.1 --remote-debugging-port=" + port,
    },
  });
  let browser;
  try {
    for (let i = 0; i < 60 && !browser; i++) {
      if (child.exitCode !== null) throw Error("Early exit " + child.exitCode);
      try {
        browser = await chromium.connectOverCDP("http://127.0.0.1:" + port, {
          timeout: 1000,
        });
      } catch {
        await new Promise((r) => setTimeout(r, 500));
      }
    }
    if (!browser) throw Error("WebView2 unavailable");
    const page = browser.contexts()[0].pages()[0];
    await page.waitForURL(/tauri.localhost/, { timeout: 8000 });
    page.on("pageerror", (e) => console.error(e.message));
    page.on("console", (msg) => {
      if (msg.type() === "error") console.error(msg.text());
    });
    await page.waitForTimeout(1700);
    console.log((await page.locator("body").innerText()).slice(-400));
    await page.screenshot({ path: "native/desktop.png" });
    await page
      .locator("footer")
      .filter({ hasText: "GDAL" })
      .waitFor({ timeout: 8000 });
    const actual = await page.evaluate(
      async () => (await window.__TAURI_INTERNALS__.invoke("resources")).dir,
    );
    if (actual !== dir) throw Error("Test profile was not isolated");
    const input = path.resolve("native/test area.tif");
    const output = path.join(dir, "tiles");
    const result = await page.evaluate(
      async ({ input, output }) => {
        const call = window.__TAURI_INTERNALS__.invoke;
        await call("setting", {
          key: "recent",
          value: JSON.stringify([input]),
        });
        const data = await call("inspect", { path: input, stats: false });
        const png = await call("preview", { path: input, tile: [8, 151, 97] });
        const id = await call("enqueue", {
          options: { input, output, minZoom: 8, maxZoom: 9, format: "png" },
        });
        await call("control", { id, action: "start" });
        return [data.size, png.byteLength, id];
      },
      { input, output },
    );
    console.log(result);
    await page.locator("aside button").nth(8).click();
    for (
      let n = 0;
      n < 150 && !fs.existsSync(path.join(output, "processing-report.json"));
      n++
    )
      await page.waitForTimeout(100);
    console.log(
      "Desktop job completed",
      fs.readFileSync(path.join(output, "processing-report.json"), "utf8"),
    );
    await page.waitForFunction(
      async (id) =>
        (await window.__TAURI_INTERNALS__.invoke("jobs")).some(
          (j) => j.id === id && j.status === "Completed",
        ),
      result[2],
      { timeout: 15000 },
    );
    await page
      .getByRole("button", { name: "Process Report", exact: true })
      .first()
      .click({ timeout: 8000 });
    await page
      .locator(".report-preview img")
      .first()
      .waitFor({ timeout: 8000 });
    const sheets = await page
      .locator(".report-preview img")
      .evaluateAll((nodes) => nodes.map((n) => n.src));
    await page.screenshot({ path: "native/report.png" });
    const ts = require("typescript");
    const js = ts.transpileModule(
      fs.readFileSync("src/process-report.ts", "utf8"),
      {
        compilerOptions: {
          target: ts.ScriptTarget.ES2022,
          module: ts.ModuleKind.CommonJS,
        },
      },
    ).outputText;
    const pdf = {};
    new Function("exports", "require", js)(pdf, () => ({
      invoke: (cmd, data, opts) =>
        page.evaluate(
          ([c, b, o]) =>
            window.__TAURI_INTERNALS__.invoke(
              c,
              Uint8Array.from(atob(b), (a) => a.charCodeAt(0)),
              o,
            ),
          [cmd, Buffer.from(data).toString("base64"), opts],
        ),
    }));
    const destination = path.join(dir, "Ölçü Process Report.pdf");
    await pdf.writeReport(destination, sheets);
    console.log("Saved PDF", sheets.length, fs.statSync(destination).size);
    await page.keyboard.press("Escape");
    await page
      .locator('input[type=file][accept=".json"]')
      .first()
      .setInputFiles(path.join(output, "processing-report.json"));
    await page
      .locator(".report-preview img")
      .first()
      .waitFor({ timeout: 6000 });
    await page.keyboard.press("Escape");
    await page.goto(page.url().split("#")[0] + "#/dashboard");
    await page.reload();
    await page
      .getByText("test area.tif", { exact: true })
      .first()
      .click({ timeout: 8000 });
    await page.locator(".preview").waitFor({ timeout: 8000 });
    await page.locator("aside button").nth(3).click();
    await page.waitForTimeout(2300);
    console.log(
      await page.evaluate(() =>
        ["rt-map", ".maplibregl-map", "canvas.maplibregl-canvas"].map((s) =>
          document.querySelector(s)?.getBoundingClientRect().toJSON(),
        ),
      ),
    );
    if (!(await page.locator(".maplibregl-map").isVisible()))
      throw Error("Map has no size");
    await page.screenshot({ path: "native/generator.png" });
    const ipc = (cmd, args = {}) =>
      page.evaluate(
        ([name, params]) => window.__TAURI_INTERNALS__.invoke(name, params),
        [cmd, args],
      );
    const waitStatus = async (id, status) => {
      for (let n = 0; n < 300; n++) {
        const job = (await ipc("jobs")).find((j) => j.id === id);
        if (job.status === status) {
          console.log(status, id);
          return job;
        }
        if (job.status === "Failed") throw Error(JSON.stringify(job));
        await page.waitForTimeout(100);
      }
      throw Error("Timeout waiting for " + status);
    };

    const assert = require("node:assert/strict");
    const field = (key) => page.locator('[formcontrolname="' + key + '"]');
    const slider = (key) => page.locator('input[aria-label="' + key + '"]');
    const drag = async (key, n) => {
      const control = slider(key);
      await control.fill(String(n));
      await page.waitForTimeout(180);
    };
    assert.equal(await field("projection").inputValue(), "source");
    await page.locator(".outputs summary .help-trigger").first().click();
    await page.locator("dialog[open]").waitFor({ timeout: 4000 });
    await page.keyboard.press("Escape");
    await field("gpu").check();
    await field("resampling").selectOption("bilinear");
    await drag("Maximum zoom", 11);
    await drag("Minimum zoom", 11);
    const gpuPath = path.join(dir, "gpu-ortho");
    await field("output").fill(gpuPath);
    await page.locator(".outputs .primary").click({ timeout: 6000 });
    await page.waitForTimeout(350);
    const gpuJob = await waitStatus(
      (await ipc("jobs")).find((j) => j.config.output === gpuPath).id,
      "Completed",
    );
    console.log("GPU ortho", gpuJob.report);
    assert(gpuJob.report.generated > 0);
    if (process.env.REQUIRE_GPU) assert(gpuJob.report.gpuMetatiles > 0);
    await field("gpu").uncheck();
    await field("projection").selectOption("3857");
    await drag("Maximum zoom", 15);
    await drag("Minimum zoom", 12);
    assert.equal(await slider("minZoom").inputValue(), "12");
    assert.equal(await slider("maxZoom").inputValue(), "15");
    await slider("maxZoom").fill("14");
    await slider("maxZoom").press("Tab");
    assert.equal(await slider("Maximum zoom").inputValue(), "14");
    assert(await field("background").isDisabled());
    await field("transparent").uncheck();
    assert(await field("background").isEnabled());
    await drag("Quality", 32);
    assert.equal((await page.locator("form output").innerText()).trim(), "32");
    await field("lossless").check();
    assert(await field("quality").isDisabled());
    await field("format").selectOption("jpeg");
    assert(await field("quality").isEnabled());
    await field("format").selectOption("png");
    assert(await field("quality").isDisabled());
    console.log("Zoom, quality and transparency controls passed");
    await page.locator("aside button").nth(7).click();
    await field("outputEpsg").fill("32636");
    const warped = path.join(dir, "converted.tif");
    await field("output").fill(warped);
    await page.getByRole("button", { name: "Reproject raster" }).click();
    await page
      .getByText("Inspect result", { exact: true })
      .first()
      .waitFor({ timeout: 12000 });
    assert.equal(
      (await ipc("inspect", { path: warped, stats: false })).epsg,
      32636,
    );
    console.log("Reprojection verified");
    const dem = path.join(dir, "elevation.vrt");
    fs.writeFileSync(
      dem,
      '<VRTDataset rasterXSize="1024" rasterYSize="1024"><SRS>EPSG:4326</SRS><GeoTransform>32,0.001,0,40,0,-0.001</GeoTransform><VRTRasterBand dataType="Float32" band="1"><NoDataValue>0</NoDataValue><Scale>2</Scale><Offset>-50</Offset><UnitType>m</UnitType><SimpleSource><SourceFilename relativeToVRT="0">' +
        input.replaceAll("&", "&amp;") +
        "</SourceFilename><SourceBand>1</SourceBand></SimpleSource></VRTRasterBand></VRTDataset>",
    );
    await ipc("setting", { key: "recent", value: JSON.stringify([dem]) });
    await page.goto(page.url().split("#")[0] + "#/dashboard");
    await page.reload();
    await page
      .getByText("elevation.vrt", { exact: true })
      .first()
      .click({ timeout: 8000 });
    await page.locator(".preview").waitFor({ timeout: 8000 });
    await page.locator("aside button").nth(4).click();
    assert.equal(await field("mode").inputValue(), "terrain");
    assert(await field("format").isDisabled());
    await page.locator(".terrain-info > button").click();
    await page.waitForFunction(
      () => document.querySelector('[formcontrolname="low"]')?.value === "-48",
      null,
      { timeout: 7000 },
    );
    assert.equal(await field("high").inputValue(), "460");
    await drag("Maximum zoom", 9);
    await drag("Minimum zoom", 8);
    const terrainPath = path.join(dir, "terrain");
    await field("output").fill(terrainPath);
    await page.waitForTimeout(1200);
    await page.screenshot({ path: "native/terrain.png" });
    await page.locator(".outputs .primary").click({ timeout: 7000 });
    for (
      let n = 0;
      n < 120 &&
      !fs.existsSync(path.join(terrainPath, "processing-report.json"));
      n++
    )
      await page.waitForTimeout(100);
    const report = JSON.parse(
      fs.readFileSync(path.join(terrainPath, "processing-report.json")),
    );
    assert.equal(report.generated, 10);
    const metadata = JSON.parse(
      fs.readFileSync(path.join(terrainPath, "metadata.json")),
    );
    assert.equal(metadata.identity.config.mode, "terrain");
    assert.equal(metadata.identity.config.format, "png");
    console.log("Terrain-RGB from UI", report);

    const meshPath = path.join(dir, "mesh");
    await field("mode").selectOption("mesh");
    await field("output").fill(meshPath);
    await page.locator(".outputs .primary").click({ timeout: 7000 });
    for (
      let n = 0;
      n < 300 && !fs.existsSync(path.join(meshPath, "layer.json"));
      n++
    )
      await page.waitForTimeout(100);
    console.log(
      "Mesh output",
      meshPath,
      await ipc("jobs").then((rows) => rows.map((j) => j.report)),
    );
    const layer = JSON.parse(
      fs.readFileSync(path.join(meshPath, "layer.json")),
    );
    assert.equal(layer.available.length, 10);
    assert.equal(layer.format, "quantized-mesh-1.0");
    require("node:child_process").execFileSync(
      process.execPath,
      ["scripts/verify-mesh.cjs", meshPath],
      { stdio: "inherit" },
    );
    await page
      .locator(".outputs button")
      .filter({ hasText: /3D .*mesh/ })
      .first()
      .click({ timeout: 5000 });
    try {
      await page.waitForFunction(
        () => parseInt(document.querySelector(".mesh-status")?.textContent) > 2,
        null,
        { timeout: 18000 },
      );
      await page.locator("input[aria-label='Height exaggeration']").fill("12");
      await page.waitForTimeout(3000);
      assert(await page.locator("rt-mesh canvas").first().isVisible());
    } finally {
      console.log("Cesium", await page.locator(".mesh-status").innerText());
      await page.screenshot({ path: "native/mesh.png" });
    }

    await page
      .locator('select[aria-label="Orthophoto"]')
      .selectOption(result[2]);
    await page.waitForFunction(
      () =>
        /\b[1-9]\d* images/.test(
          document.querySelector(".mesh-status")?.textContent,
        ),
      null,
      { timeout: 10000 },
    );
    await page.waitForTimeout(1800);
    await page.screenshot({ path: "native/drape.png" });
    console.log("Draped tiles", await page.locator(".mesh-status").innerText());
    const sample = path.resolve("native/synthetic-relief.tif");
    if (fs.existsSync(sample)) {
      const second = await ipc("enqueue", {
        options: {
          input: sample,
          output: path.join(dir, "mountains"),
          mode: "mesh",
          maxZoom: 12,
          low: 0,
          high: 1600,
        },
      });
      await ipc("control", { id: second, action: "start" });
      await waitStatus(second, "Completed");
      await page
        .locator(".outputs button")
        .filter({ hasText: /3D .*mountains/ })
        .first()
        .click();
      await page.waitForFunction(
        () =>
          document
            .querySelector(".mesh-status")
            ?.textContent.includes("0–12") &&
          parseInt(document.querySelector(".mesh-status").textContent) > 4,
        null,
        { timeout: 18000 },
      );
      await page.locator('input[aria-label="Height exaggeration"]').fill("3");
      await page.waitForTimeout(3000);
      await page
        .locator("rt-mesh")
        .screenshot({ path: "native/mountains.png" });
      console.log(
        "Second terrain view",
        await page.locator(".mesh-status").innerText(),
      );
    }
    await page
      .getByText("2D", { exact: false })
      .first()
      .click({ timeout: 3500 });

    await page.locator("aside button").nth(6).click();
    const cog = path.join(dir, "result.cog.tif");
    await field("output").fill(cog);
    await page
      .getByRole("button", { name: "Convert to COG", exact: true })
      .click();
    await page
      .getByText("Inspect COG", { exact: true })
      .first()
      .waitFor({ timeout: 12000 });
    const converted = await ipc("inspect", { path: cog, stats: false });
    assert.equal(converted.metadata.IMAGE_STRUCTURE.LAYOUT, "COG");
    assert.equal(converted.bands[0].type, "Float32");
    console.log(
      "Converted",
      converted.size,
      converted.metadata.IMAGE_STRUCTURE,
    );
    await page.screenshot({ path: "native/cog.png" });
    await page.locator("aside button").nth(4).click();
    await page.getByRole("button", { name: /Export 3D Tiles .*DEM/ }).click();
    await page
      .getByRole("heading", { name: "3D Tiles Generator", exact: true })
      .waitFor({ timeout: 5000 });
    await page.locator("aside button").nth(3).click();
    await page
      .locator("aside button")
      .filter({ hasText: "3D Tiles Generator" })
      .click();
    const shaded = path.join(dir, "shaded");
    await field("output").fill(shaded);
    await page.locator(".outputs .primary").click({ timeout: 8000 });
    await page
      .locator(".outputs button")
      .filter({ hasText: /3D .*shaded/ })
      .first()
      .waitFor({ timeout: 15000 });
    assert.equal(
      JSON.parse(fs.readFileSync(path.join(shaded, "tileset.json"))).asset
        .version,
      "1.1",
    );
    console.log("Shaded terrain export passed");
    const dest = path.join(dir, "textured");
    const ortho = page.locator('input[aria-label="Orthophoto path"]');
    await ortho.fill(input);
    await ortho.press("Tab");
    await field("output").fill(dest);
    await page.locator(".outputs .primary").click({ timeout: 8000 });
    for (
      let n = 0;
      n < 300 && !fs.existsSync(path.join(dest, "tileset.json"));
      n++
    )
      await page.waitForTimeout(100);
    const manifest = JSON.parse(
      fs.readFileSync(path.join(dest, "tileset.json")),
    );
    assert.equal(manifest.asset.version, "1.1");
    await page
      .locator(".outputs button")
      .filter({ hasText: /3D .*textured/ })
      .first()
      .click({ timeout: 5000 });
    try {
      await page.waitForFunction(
        () => parseInt(document.querySelector(".mesh-status")?.textContent) > 0,
        null,
        { timeout: 18000 },
      );
      await page.waitForTimeout(2500);
    } finally {
      console.log(
        "Textured 3D Tiles",
        await page.locator(".mesh-status").innerText(),
      );
      await page.screenshot({ path: "native/tiles3d.png" });
    }
    // LAS 1.2, point format 0, 100 x 100 synthetic elevation samples.
    const cloud = path.join(dir, "survey.las");
    const las = Buffer.alloc(227 + 10000 * 20);
    las.write("LASF");
    las[24] = 1;
    las[25] = 2;
    las.writeUInt16LE(227, 94);
    las.writeUInt32LE(227, 96);
    las.writeUInt16LE(20, 105);
    las.writeUInt32LE(10000, 107);
    las.writeUInt32LE(10000, 111);
    [1e-6, 1e-6, 0.01, 32, 40, 0, 32.0099, 32, 40.0099, 40, 149.5, 100].forEach(
      (v, i) => las.writeDoubleLE(v, 131 + i * 8),
    );
    for (let i = 0; i < 10000; i++) {
      const j = 227 + 20 * i;
      las.writeInt32LE((i % 100) * 100, j);
      las.writeInt32LE(Math.floor(i / 100) * 100, j + 4);
      las.writeInt32LE(10000 + (i % 100) * 50, j + 8);
      las.writeUInt16LE(54000, j + 12);
      las[j + 14] = 9;
    }
    fs.writeFileSync(cloud, las);
    await page
      .locator(".outputs button")
      .filter({ hasText: /LAS .*LAZ/ })
      .first()
      .click({ timeout: 5000 });
    const obj = path.join(dir, "roof.obj");
    const jpeg = await page.evaluate(() => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 512;
      const ctx = canvas.getContext("2d");
      for (let y = 0; y < 8; y++)
        for (let x = 0; x < 8; x++) {
          ctx.fillStyle = (x + y) % 2 ? "#27c484" : "#285a76";
          ctx.fillRect(x * 64, y * 64, 64, 64);
        }
      return canvas.toDataURL("image/jpeg").split(",")[1];
    });
    fs.writeFileSync(path.join(dir, "roof.jpg"), Buffer.from(jpeg, "base64"));
    fs.writeFileSync(
      path.join(dir, "roof.mtl"),
      "newmtl photo\nmap_Kd roof.jpg\n",
    );
    fs.writeFileSync(
      obj,
      "mtllib roof.mtl\nusemtl photo\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvt 0.5 0.5\nv -40 0 -40\nv 40 0 -40\nv 40 0 40\nv -40 0 40\nv 0 50 0\nf 1/1 2/2 5/5\nf 2/2 3/3 5/5\nf 3/3 4/4 5/5\nf 4/4 1/1 5/5\nf 1/1 2/2 3/3 4/4\n",
    );
    for (const [name, source] of [
      ["roof", obj],
      ["survey", cloud],
      ["wrapped", path.join(dest, "0/0/0.glb")],
    ]) {
      await page.getByLabel("3D source").fill(source);
      if (name === "survey") await field("epsg").fill("4326");
      else {
        await field("lon").fill("32");
        await field("lat").fill("40");
        if (name !== "roof") await field("radius").fill("120000");
      }
      await page.getByLabel("3D destination").fill(path.join(dir, name));
      await page
        .getByRole("button", { name: "Create 3D Tiles" })
        .click({ timeout: 5000 });
      await page
        .locator(".outputs button")
        .filter({ hasText: new RegExp("3D .*" + name) })
        .first()
        .click({ timeout: 10000 });
      await page.waitForFunction(
        () => parseInt(document.querySelector(".mesh-status")?.textContent) > 0,
        null,
        { timeout: 15000 },
      );
      await page.waitForTimeout(800);
      console.log(name, await page.locator(".mesh-status").innerText());
      await page.screenshot({ path: "native/" + name + ".png" });
    }
    const create = async (name) =>
      ipc("enqueue", {
        options: {
          input,
          output: path.join(dir, name),
          minZoom: 12,
          maxZoom: 12,
          threads: 1,
          format: "png",
        },
      });
    const a = await create("pause-test");
    await ipc("control", { id: a, action: "start" });
    await ipc("control", { id: a, action: "pause" });
    await waitStatus(a, "Paused");
    await ipc("control", { id: a, action: "start" });
    await waitStatus(a, "Completed");
    const b = await create("cancel-test");
    await ipc("control", { id: b, action: "start" });
    await ipc("control", { id: b, action: "cancel" });
    await waitStatus(b, "Cancelled");
    await ipc("control", { id: a, action: "remove" });
    if (!fs.existsSync(path.join(dir, "pause-test", "processing-report.json")))
      throw Error("History removal lost output");
  } finally {
    if (browser) await browser.close();
    child.kill();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});

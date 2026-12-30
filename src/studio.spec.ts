import { describe, it, expect, vi, beforeEach } from "vitest";
import { TestBed } from "@angular/core/testing";
import { provideRouter } from "@angular/router";
import { App, Bridge, Raster } from "./studio";
import { invoke } from "@tauri-apps/api/core";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("maplibre-gl", () => ({ default: { addProtocol: vi.fn() } }));
describe("Workspace", () => {
  let app: App;
  beforeEach(() => {
    TestBed.configureTestingModule({ providers: [provideRouter([])] });
    app = TestBed.runInInjectionContext(() => new App());
    vi.clearAllMocks();
  });

  it("keeps textured terrain levels independent of map zoom", () => {
    app.page.set(4);
    app.terrain.controls.mode.setValue("tiles3d");
    app.depth.set(3);
    app.ortho.set("ortho.tif");
    expect(app.config()).toMatchObject({
      mode: "tiles3d",
      minZoom: 0,
      maxZoom: 3,
      ortho: "ortho.tif",
      format: "png",
      resampling: "bilinear",
    });
  });
  it("separates COG options and identifies model placement", () => {
    expect(app.cog.value).toMatchObject({ format: "deflate", tileSize: 512 });
    app.model.controls.input.setValue("building.GLB");
    expect(app.glb).toBe(true);
    app.model.controls.input.setValue("terrain.laz");
    expect(app.glb).toBe(false);
  });
  it("keeps zoom limits ordered and synchronized", () => {
    vi.useFakeTimers();
    try {
      const slider = document.createElement("input");
      slider.type = "range";
      slider.value = "16";
      app.setZoom("minZoom", slider);
      expect(app.config()).toMatchObject({ minZoom: 16, maxZoom: 16 });
      slider.value = "8";
      app.setZoom("maxZoom", slider);
      expect(app.config()).toMatchObject({ minZoom: 8, maxZoom: 8 });
    } finally {
      vi.clearAllTimers();
      vi.useRealTimers();
    }
  });
  it("only exposes meaningful encoder settings", () => {
    const c = app.form.controls;
    expect(c.background.disabled).toBe(true);
    c.transparent.setValue(false);
    expect(c.background.enabled).toBe(true);
    c.lossless.setValue(true);
    expect(c.quality.disabled).toBe(true);
    c.format.setValue("jpeg");
    expect(c.quality.enabled).toBe(true);
    expect(c.transparent.disabled).toBe(true);
    c.format.setValue("png");
    expect(c.quality.disabled).toBe(true);
  });
  it("keeps terrain and orthophoto options separate", () => {
    app.tiles.patchValue({ quality: 37, output: "photo" });
    app.page.set(4);
    expect(app.config()).toMatchObject({
      mode: "terrain",
      format: "png",
      transparent: true,
      output: "",
    });
    app.terrain.patchValue({ format: "jpeg", transparent: false });
    expect(app.config()).toMatchObject({ format: "png", transparent: true });
    app.page.set(3);
    expect(app.config()).toMatchObject({
      quality: 37,
      output: "photo",
      format: "webp",
    });
  });

  it("uses level zero and TMS for Cesium while preserving raster settings", () => {
    app.page.set(4);
    app.terrain.patchValue({ minZoom: 7, maxZoom: 10, mode: "mesh" });
    expect(app.config()).toMatchObject({
      minZoom: 0,
      maxZoom: 10,
      scheme: "tms",
      mode: "mesh",
      skipEmpty: false,
    });
    app.terrain.patchValue({ mode: "terrain" });
    expect(app.config()).toMatchObject({ minZoom: 7, scheme: "xyz" });
  });
  it("makes GPU processing opt-in for ortho jobs", () => {
    app.page.set(3);
    expect(app.config().gpu).toBe(false);
    app.tiles.controls.gpu.setValue(true);
    expect(app.config().gpu).toBe(true);
    app.page.set(4);
    expect(app.config().gpu).toBe(false);
  });
  it("matches the local grid to source detail and scales the performance profile", () => {
    app.page.set(3);
    app.file.set({ size: [38217, 28026], epsg: null } as unknown as Raster);
    expect(app.recommendedZoom).toBe(8);
    app.sys.set({ memory: 64 * 2 ** 30, ram: 24 * 2 ** 30 } as any);
    app.maxPerformance();
    expect(app.config()).toMatchObject({
      gpu: true,
      threads: 0,
      memoryLimit: 16384,
      cache: 4096,
      metatile: 8,
      outputEpsg: 0,
    });
  });
  it("keeps 3D Tiles settings separate and supports untextured terrain", () => {
    app.page.set(6);
    app.terrain3d.controls.output.setValue("surface");
    expect(app.config()).toMatchObject({
      mode: "tiles3d",
      ortho: null,
      output: "surface",
    });
    app.model.controls.input.setValue("roof.OBJ");
    expect(app.obj).toBe(true);
    app.page.set(4);
    expect(app.config().output).toBe("");
  });
  it("starts empty", () => {
    expect(app.metrics().slice(0, 4)).toEqual([0, 0, 0, 0]);
    expect(app.file()).toBeNull();
  });
  it("keeps invalid files out of the list", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("Invalid raster");
    await app.add(["x"]);
    expect(app.files()).toEqual([]);
    expect(app.api.error()).toBe("Invalid raster");
  });
  it("persists theme", () => {
    app.light.set(true);
    app.persist();
    expect(invoke).toHaveBeenCalledWith(
      "setting",
      expect.objectContaining({
        key: "preferences",
        value: expect.stringContaining('"light":true'),
      }),
    );
  });
  it("tracks active jobs and progress", () => {
    app.jobs.set([
      {
        id: "a",
        config: {},
        status: "Running",
        report: { total: 2, generated: 1 } as any,
      },
    ]);
    expect(app.active()?.report?.generated).toBe(1);
  });
  it("requests cancellation", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(null).mockResolvedValueOnce([]);
    await app.action("a", "cancel");
    expect(invoke).toHaveBeenCalledWith("control", {
      id: "a",
      action: "cancel",
    });
  });
  it("does not request a grid for ungeoreferenced data", async () => {
    app.file.set({ path: "file" } as Raster);
    await app.estimate();
    expect(app.total()).toBe(0);
  });
  it("reports IPC failures", async () => {
    const b = new Bridge();
    vi.mocked(invoke).mockRejectedValueOnce("No CRS");
    await expect(b.call("estimate")).rejects.toBe("No CRS");
    expect(b.error()).toBe("No CRS");
  });
});

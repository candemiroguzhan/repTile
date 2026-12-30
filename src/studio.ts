import { Help } from "./help";
import { providePrimeNG } from "primeng/config";
import {
  importProvidersFrom,
  Component,
  inject,
  signal,
  computed,
  Injectable,
  ElementRef,
  input,
  effect,
} from "@angular/core";
import { bootstrapApplication } from "@angular/platform-browser";
import {
  FormsModule,
  ReactiveFormsModule,
  FormBuilder,
  Validators,
} from "@angular/forms";
import { NgTemplateOutlet, JsonPipe, DecimalPipe } from "@angular/common";
import {
  Router,
  RouterOutlet,
  provideRouter,
  withHashLocation,
  NavigationEnd,
} from "@angular/router";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save, confirm } from "@tauri-apps/plugin-dialog";
import {
  LucideAngularModule,
  LayoutDashboard,
  ScanSearch,
  Map,
  Grid2x2,
  Mountain,
  Box,
  FileOutput,
  Orbit,
  ListChecks,
  Gauge,
  Settings,
  Info,
  PanelLeft,
  FolderOpen,
  Plus,
  Sun,
  Moon,
  Terminal,
  ChevronDown,
} from "lucide-angular";
import { ButtonModule } from "primeng/button";
import { MeshView } from "./mesh-view";
import { MapView } from "./map";
import * as charts from "echarts/core";
import { LineChart, BarChart } from "echarts/charts";
import { GridComponent, TooltipComponent } from "echarts/components";
import { CanvasRenderer } from "echarts/renderers";
charts.use([
  LineChart,
  BarChart,
  GridComponent,
  TooltipComponent,
  CanvasRenderer,
]);
@Component({
  selector: "rt-plot",
  standalone: true,
  template: "",
  styles: ":host{display:block;height:130px;min-width:0}",
})
export class Plot {
  values = input.required<number[]>();
  bar = input(false);
  host = inject(ElementRef);
  chart = charts.init(this.host.nativeElement);
  observer = new ResizeObserver(() => this.chart.resize());
  constructor() {
    this.observer.observe(this.host.nativeElement);
    effect(() => {
      const data = this.values();
      this.chart.setOption({
        animation: false,
        grid: { top: 10, left: 42, bottom: 18, right: 12 },
        tooltip: { trigger: "axis" },
        xAxis: { type: "category", show: false },
        yAxis: {
          type: "value",
          axisLabel: { color: "#94a3b8" },
          splitLine: { lineStyle: { color: "#70809033" } },
        },
        series: [
          {
            type: this.bar() ? "bar" : "line",
            data,
            showSymbol: false,
            color: "#22c55e",
            areaStyle: { opacity: 0.12 },
          },
        ],
      });
    });
  }
  ngOnDestroy() {
    this.observer.disconnect();
    this.chart.dispose();
  }
}
interface Resources {
  proj: string;
  cpu: number;
  ram: number;
  memory: number;
  disk: number;
  gdal: string;
  version: string;
  dir: string;
}
export interface Raster {
  path: string;
  bytes: number;
  size: number[];
  bounds?: number[];
  nativeBounds?: number[];
  nativeZoom: number;
  crs: string;
  epsg: number;
  bands: any[];
  geoTransform?: number[];
  driverShortName: string;
  metadata: any;
  coordinateSystem?: { wkt: string };
  units: string;
}
interface Progress {
  failed: number;
  zoomDone: number;
  zoomTotal: number;
  generated: number;
  skipped: number;
  bytes: number;
  total: number;
  elapsed: number;
  z: number;
  x: number;
  y: number;
  workers: number;
  gpuDevice?: string;
  gpuMetatiles?: number;
  error?: string;
}
export interface Job {
  id: string;
  config: Record<string, any>;
  status: string;
  report?: Progress;
}
@Injectable({ providedIn: "root" })
export class Bridge {
  error = signal("");
  async call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
    try {
      return await invoke<T>(cmd, args);
    } catch (e) {
      this.error.set(String(e));
      throw e;
    }
  }
  async read<T>(key: string, fallback: T) {
    const v = await this.call<string | null>("setting", { key });
    return v ? (JSON.parse(v) as T) : fallback;
  }
  write(key: string, value: unknown) {
    return this.call("setting", { key, value: JSON.stringify(value) });
  }
}
@Component({ template: "" })
class RouteMarker {}
const nav = [
  ["Dashboard", "Panel", "layout-dashboard"],
  ["Raster Inspector", "Raster İnceleme", "scan-search"],
  ["Map Preview", "Harita", "map"],
  ["Ortho Generator", "Ortofoto Üretimi", "grid-2x2"],
  ["Terrain Generator", "Arazi", "mountain"],
  ["COG Converter", "COG Dönüşümü", "file-output"],
  ["3D Tiles Generator", "3D Tiles Üretimi", "box"],
  ["Reprojection", "Projeksiyon", "orbit"],
  ["Job Manager", "İşler", "list-checks"],
  ["Benchmark", "Performans", "gauge"],
  ["Settings", "Ayarlar", "settings"],
  ["About", "Hakkında", "info"],
];
const paths = nav.map((n) => n[0].toLowerCase().replaceAll(" ", "-"));
@Component({
  selector: "rt-app",
  standalone: true,
  imports: [
    Help,
    NgTemplateOutlet,
    RouterOutlet,
    ButtonModule,
    LucideAngularModule,
    FormsModule,
    ReactiveFormsModule,
    JsonPipe,
    DecimalPipe,
    MapView,
    MeshView,
    Plot,
  ],
  templateUrl: "./app.html",
})
export class App {
  api = inject(Bridge);
  router = inject(Router);
  nav = nav;
  menu = [0, 1, 2, 3, 4, 6, 5, 7, 8, 9, 10, 11];
  get elevationPage() {
    return this.page() === 4 || this.page() === 6;
  }
  paths = paths;
  groups: Record<number, string[]> = {
    0: ["Workspace", "Çalışma"],
    3: ["Processing", "İşleme"],
    8: ["Management", "Yönetim"],
    10: ["System", "Sistem"],
  };

  helpTopics = [
    "stats",
    "inspect",
    "map",
    "output",
    "terrain",
    "cog",
    "model",
    "reproject",
    "jobs",
    "stats",
    "settings",
    "settings",
  ];
  page = signal(0);
  small = signal(false);
  light = signal(false);
  tr = signal(false);
  console = signal(false);
  t = (a: string, b: string) => (this.tr() ? b : a);
  files = signal<Raster[]>([]);
  file = signal<Raster | null>(null);
  recent = signal<string[]>([]);
  thumb = signal("");
  band = signal(0);
  busy = signal(0);
  sys = signal<Resources | null>(null);
  cpu = signal<number[]>([]);
  ram = signal<number[]>([]);
  speed = signal<number[]>([]);
  logs = signal<string[]>([]);
  jobs = signal<Job[]>([]);
  active = computed(() =>
    this.jobs().find((j) => ["Running", "Pausing"].includes(j.status)),
  );
  done = computed(() => this.jobs().filter((j) => j.status === "Completed"));
  metrics = computed(() => {
    const d = this.done();
    return [
      new Set(d.map((j) => j.config["input"])).size,
      d.reduce((n, j) => n + (j.report?.generated || 0), 0),
      d.length,
      this.jobs().filter((j) => j.status === "Failed").length,
      this.bytes(d.reduce((n, j) => n + (j.report?.bytes || 0), 0)),
      Number(!!this.active()),
    ];
  });
  name = (path: string) => path.split(/[\\/]/).pop();
  bytes = (n: number) =>
    n >= 1073741824
      ? (n / 1073741824).toFixed(1) + " GiB"
      : n >= 1048576
        ? (n / 1048576).toFixed(1) + " MiB"
        : (n / 1024).toFixed(1) + " KiB";
  previewJob = signal<Job | null>(null);
  imageryJobs = computed(() =>
    this.done()
      .filter(
        (j) =>
          ["image", "gray", "ramp"].includes(j.config["mode"]) &&
          [3857, 4326].includes(j.config["outputEpsg"] ?? 3857),
      )
      .map((j) => ({
        id: j.id,
        label: this.name(j.config["output"]) || j.config["output"],
        size: j.config["tileSize"],
        geographic: j.config["outputEpsg"] === 4326,
        min: j.config["minZoom"],
        max: j.config["maxZoom"],
      })),
  );
  meshJobs = computed(() =>
    this.done().filter((j) =>
      ["mesh", "tiles3d", "model"].includes(j.config["mode"]),
    ),
  );
  ortho = signal("");
  depth = signal(2);
  get textured() {
    return (
      this.page() === 6 ||
      (this.page() === 4 && this.form.controls.mode.value === "tiles3d")
    );
  }
  async chooseOrtho() {
    const p = await open({
      multiple: false,
      filters: [{ name: "RGB", extensions: ["tif", "tiff", "vrt", "btf"] }],
    });
    if (p) {
      this.ortho.set(p);
      this.estimate();
    }
  }
  get mesh() {
    return this.page() === 4 && this.form.controls.mode.value === "mesh";
  }
  openMesh(j: Job) {
    if (j.config["mode"] === "mesh")
      this.terrain.controls.mode.setValue(j.config["mode"]);
    this.previewJob.set(j);
    this.coords.set("");
    this.go(j.config["mode"] === "mesh" ? 4 : 6);
  }
  go(i: number) {
    this.router.navigateByUrl("/" + paths[i]);
  }
  async ngOnInit() {
    this.router.events.subscribe((e) => {
      if (e instanceof NavigationEnd) {
        this.page.set(Math.max(0, paths.indexOf(e.urlAfterRedirects.slice(1))));
        if (this.elevationPage) this.refreshStyle();
        else this.previewJob.set(null);
        this.estimate();
      }
    });
    const pref = await this.api.read("preferences", this.preferences());
    this.small.set(pref.small);
    this.light.set(pref.light);
    this.tr.set(pref.tr);
    this.limit = pref.limit;
    this.startup = pref.startup === 12 ? 6 : pref.startup;
    await this.sample();
    this.maxPerformance(this.tiles);
    this.terrain3d.patchValue({ gpu: true, mode: "tiles3d" });
    this.tiles.patchValue(await this.api.read("defaults", {}));
    this.recent.set(await this.api.read<string[]>("recent", []));
    if (this.startup) this.go(this.startup);
    await getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "drop") this.add(e.payload.paths);
    });
    await listen<Job[]>("jobs", (e) => {
      this.jobs.set(e.payload);
      const p = this.active()?.report;
      if (p && !["cog", "reproject"].includes(this.active()?.config["mode"]))
        this.speed.update((a) => [
          ...a.slice(-89),
          p.generated / Math.max(0.01, p.elapsed),
        ]);
    });
    await this.refresh();
    this.sample();
    setInterval(() => this.sample(), 2000);
  }
  async sample() {
    const s = await this.api.call<Resources>("resources");
    this.sys.set(s);
    this.cpu.update((a) => [...a.slice(-89), s.cpu]);
    this.ram.update((a) => [...a.slice(-89), (100 * s.ram) / s.memory]);
  }
  limit = 10;
  startup = 0;
  preferences() {
    return {
      small: this.small(),
      light: this.light(),
      tr: this.tr(),
      limit: this.limit,
      startup: this.startup,
    };
  }
  persist() {
    this.api.write("preferences", this.preferences());
  }
  async pick(multiple = false) {
    const p = await open({
      multiple,
      filters: [
        { name: "Raster", extensions: ["tif", "tiff", "vrt", "btf", "cog"] },
      ],
    });
    if (p) await this.add(Array.isArray(p) ? p : [p], !multiple);
  }
  async add(paths: string[], inspect = false, stats = false) {
    this.busy.update((n) => n + 1);
    try {
      for (const path of paths) {
        if (this.page() === 6) {
          if (/\.(obj|glb|las|laz)$/i.test(path)) {
            this.importing.set(true);
            this.model.patchValue({ input: path, output: "" });
            this.previewJob.set(null);
            continue;
          }
          this.importing.set(false);
        }
        try {
          const r = await this.api.call<Raster>("inspect", { path, stats });
          this.files.update((a) => [r, ...a.filter((i) => i.path !== r.path)]);
          this.select(r);
          this.recent.update((a) =>
            [path, ...a.filter((x) => x !== path)].slice(0, this.limit),
          );
          await this.api.write("recent", this.recent());
          if (
            ![4, 5, 7, 6].includes(this.page()) &&
            (inspect || ![1, 2, 3].includes(this.page()))
          )
            this.go(1);
        } catch {
          continue;
        }
      }
    } finally {
      this.busy.update((n) => n - 1);
    }
  }
  async select(r: Raster | null) {
    this.previewJob.set(null);
    this.file.set(r);
    this.cog.controls.output.setValue("");
    this.reproject.controls.output.setValue("");
    this.tiles.controls.projection.setValue("source");
    this.ranges.set([]);
    this.estimateId++;
    this.band.set(0);
    this.extent = null;
    URL.revokeObjectURL(this.thumb());
    this.thumb.set("");
    if (r) {
      if (r.nativeZoom != null)
        for (const group of [this.tiles, this.terrain])
          group.patchValue({
            maxZoom: r.nativeZoom,
            minZoom: Math.max(0, r.nativeZoom - 3),
          });
      this.resetMatrix();
      const bytes = await this.api.call<ArrayBuffer>("preview", {
        path: r.path,
      });
      if (this.file() === r)
        this.thumb.set(URL.createObjectURL(new Blob([bytes])));
    }
  }
  remove(r: Raster) {
    this.files.update((a) => a.filter((x) => x !== r));
    if (this.file() === r) this.select(this.files()[0] || null);
  }
  async export(r: Raster) {
    const destination = await save({ defaultPath: "metadata.json" });
    if (destination)
      this.api.call("export_info", { path: r.path, destination });
  }
  copy(r: Raster) {
    navigator.clipboard.writeText(JSON.stringify(r, null, 2));
  }
  reveal(path: string) {
    this.api.call("reveal", { path });
  }

  private builder = inject(FormBuilder).nonNullable;
  private createOptions(elevation: boolean) {
    const group = this.builder.group({
      projection: elevation ? "3857" : "source",
      customEpsg: 32636,
      output: "",
      format: elevation ? "png" : "webp",
      scheme: "xyz",
      tileSize: 256,
      minZoom: 0,
      maxZoom: 5,
      quality: 90,
      lossless: false,
      gpu: false,
      threads: 0,
      memoryLimit: 2048,
      cache: 128,
      metatile: 2,
      skipEmpty: true,
      resume: false,
      overwrite: false,
      resampling: "bilinear",
      mode: elevation ? "terrain" : "image",
      low: 0,
      high: 3000,
      background: "#ffffff",
      transparent: true,
    });

    const c = group.controls;
    const sync = () => {
      const encoded = c.mode.value === "terrain";
      if (encoded) {
        c.format.setValue("png", { emitEvent: false });
        c.transparent.setValue(true, { emitEvent: false });
      }
      const jpeg = c.format.value === "jpeg",
        webp = c.format.value === "webp";
      if (jpeg) c.transparent.setValue(false, { emitEvent: false });
      const toggle = (key: keyof typeof c, enabled: boolean) => {
        if (c[key].enabled !== enabled)
          c[key][enabled ? "enable" : "disable"]({ emitEvent: false });
      };
      toggle("format", !encoded);
      toggle("transparent", !encoded && !jpeg);
      toggle("background", !c.transparent.value);
      toggle("quality", jpeg || (webp && !c.lossless.value));
      toggle("lossless", webp);
    };
    group.valueChanges.subscribe(sync);
    sync();
    return group;
  }
  reproject = this.builder.group({
    output: "",
    outputEpsg: 3857,
    resampling: "bilinear",
  });
  async destination() {
    const src = this.file();
    if (!src) return;
    const p = await save({
      defaultPath:
        src.path.replace(/\.[^./\\]+$/, "") +
        ".EPSG" +
        this.reproject.value.outputEpsg +
        ".tif",
      filters: [{ name: "GeoTIFF", extensions: ["tif", "tiff"] }],
    });
    if (p) this.reproject.controls.output.setValue(p);
  }
  get tileCode() {
    const { projection, customEpsg } = this.tiles.getRawValue();
    return projection === "source"
      ? (this.file()?.epsg ?? 0)
      : projection === "custom"
        ? customEpsg
        : Number(projection);
  }
  maxPerformance(group = this.form) {
    const sys = this.sys();
    const available = sys ? Math.max(0, sys.memory - sys.ram) / 1048576 : 4096;
    const memoryLimit = Math.min(
      16384,
      Math.max(1024, Math.floor((available * 0.6) / 256) * 256),
    );
    const cache = Math.floor(memoryLimit / 4);
    const metatile =
      memoryLimit >= 12288
        ? group.controls.tileSize.value === 256
          ? 8
          : 4
        : memoryLimit >= 4096
          ? 4
          : 2;
    group.patchValue({
      threads: 0,
      cache,
      memoryLimit,
      metatile,
      gpu: group === this.tiles || this.textured,
    });
  }
  get recommendedZoom() {
    const f = this.file();
    if (!f || [3857, 4326].includes(this.tileCode)) return this.matrixZoom;
    return Math.min(
      24,
      Math.max(
        0,
        Math.ceil(
          Math.log2(Math.max(...f.size) / this.tiles.controls.tileSize.value),
        ),
      ),
    );
  }
  useNativeZoom() {
    const z = this.recommendedZoom;
    this.tiles.patchValue({
      minZoom: Math.min(z, this.tiles.controls.minZoom.value),
      maxZoom: z,
    });
    this.estimate();
  }
  export3d() {
    this.importing.set(false);
    this.previewJob.set(null);
    this.go(6);
    this.refreshStyle();
    this.estimate();
  }
  get matrixZoom() {
    const f = this.file();
    if (!f) return 0;
    const size = this.tiles.controls.tileSize.value;
    const b = f.bounds;
    const z =
      this.tileCode === 3857
        ? f.nativeZoom - Math.log2(size / 256)
        : this.tileCode === 4326 && b
          ? Math.log2(
              180 /
                size /
                Math.max((b[2] - b[0]) / f.size[0], (b[3] - b[1]) / f.size[1]),
            )
          : Math.log2(Math.max(...f.size) / size);
    return Math.min(24, Math.max(0, Math.round(z)));
  }
  resetMatrix() {
    const z = this.recommendedZoom;
    this.tiles.patchValue({ minZoom: Math.max(0, z - 3), maxZoom: z });
    this.estimate();
  }
  cog = this.builder.group({
    format: "deflate",
    tileSize: 512,
    resampling: "average",
    threads: 0,
    output: "",
  });
  async cogDestination() {
    const src = this.file();
    if (!src) return;
    const path = await save({
      defaultPath: src.path.replace(/\.[^./\\]+$/, "") + ".cog.tif",
      filters: [
        { name: "Cloud Optimized GeoTIFF", extensions: ["tif", "tiff"] },
      ],
    });
    if (path) this.cog.controls.output.setValue(path);
  }
  tiles = this.createOptions(false);
  terrain = this.createOptions(true);
  terrain3d = this.createOptions(true);
  get form() {
    return this.page() === 6
      ? this.terrain3d
      : this.page() === 4
        ? this.terrain
        : this.tiles;
  }
  get invalidTerrain() {
    return this.elevationPage && this.file()?.bands.length !== 1;
  }
  zoomKeys = ["minZoom", "maxZoom"] as const;
  private zoomTimer?: ReturnType<typeof setTimeout>;
  setZoom(key: "minZoom" | "maxZoom", input: HTMLInputElement, commit = false) {
    if (input.value === "" && !commit) return;
    const n = Math.min(24, Math.max(0, Math.round(Number(input.value))));
    const c = this.form.controls;
    c[key].setValue(n);
    if (
      !this.mesh &&
      (commit || input.type === "range") &&
      c.minZoom.value > c.maxZoom.value
    )
      c[key === "minZoom" ? "maxZoom" : "minZoom"].setValue(n);
    if (commit) input.value = String(n);
    this.estimateId++;
    this.ranges.set([]);
    clearTimeout(this.zoomTimer);
    this.zoomTimer = setTimeout(() => this.estimate(), 120);
  }
  terrainStyle = signal<{ mode: string; range: [number, number] } | null>(null);
  refreshStyle() {
    const { mode, low, high } = this.form.getRawValue();
    if (low == null || high == null || low >= high) return;
    this.terrainStyle.set({
      mode: mode === "gray" ? "gray" : "ramp",
      range: [low, high],
    });
  }
  async elevationRange() {
    const f = this.file();
    if (!f || this.invalidTerrain) return;
    this.busy.update((n) => n + 1);
    try {
      const [low, high] = await this.api.call<number[]>("elevation_range", {
        path: f.path,
      });
      if (f !== this.file()) return;
      this.form.patchValue({ low, high: high === low ? low + 1 : high });
      this.refreshStyle();
      this.estimate();
    } finally {
      this.busy.update((n) => n - 1);
    }
  }
  extent: number[] | null = null;
  ranges = signal<{ z: number; count: number }[]>([]);
  total = computed(() => this.ranges().reduce((v, g) => v + g.count, 0));
  coords = signal("");
  private tileFields() {
    const { projection, customEpsg, ...rest } = this.form.getRawValue();
    return this.page() === 3
      ? { ...rest, outputEpsg: this.tileCode }
      : { ...rest, gpu: this.textured && rest.gpu };
  }
  config() {
    return {
      ...this.tileFields(),
      ...(this.mesh
        ? { minZoom: 0, scheme: "tms", metatile: 1, skipEmpty: false }
        : {}),
      ...(this.textured
        ? {
            mode: "tiles3d",
            ortho: this.ortho() || null,
            minZoom: 0,
            maxZoom: this.depth(),
            metatile: 1,
            skipEmpty: true,
            format: "png",
            resampling: "bilinear",
          }
        : {}),
      lossless:
        this.form.controls.format.value === "webp" &&
        this.form.controls.lossless.value,
      input: this.file()?.path,
      extent: this.extent,
    };
  }
  async directory() {
    const output = await open({ directory: true });
    if (output) this.form.patchValue({ output });
  }
  estimateId = 0;
  async estimate() {
    const id = ++this.estimateId;
    const f = this.file();
    this.ranges.set([]);
    if (
      (this.page() === 6 && this.importing()) ||
      [5, 7].includes(this.page()) ||
      (this.page() === 3 &&
        this.tiles.controls.projection.value === "custom" &&
        (!Number.isInteger(this.tileCode) || this.tileCode < 1)) ||
      !f?.bounds ||
      this.invalidTerrain ||
      !this.validRange()
    )
      return;
    const ranges = await this.api
      .call<{ z: number; count: number }[]>("estimate", {
        options: this.config(),
      })
      .catch(() => []);
    if (id === this.estimateId) this.ranges.set(ranges);
  }
  validRange() {
    const { low, high, minZoom, maxZoom } = this.form.getRawValue();
    return (
      low != null &&
      high != null &&
      low < high &&
      Number.isInteger(minZoom) &&
      Number.isInteger(maxZoom) &&
      minZoom >= 0 &&
      (this.mesh || this.textured || minZoom <= maxZoom) &&
      maxZoom <= 24
    );
  }
  async preset(load: boolean) {
    const key =
      this.page() === 6
        ? "tiles3dPreset"
        : this.page() === 4
          ? "terrainPreset"
          : "preset";
    if (load) {
      this.form.patchValue(await this.api.read(key, {}));
      this.refreshStyle();
      this.estimate();
    } else await this.api.write(key, this.form.getRawValue());
  }

  benchmark = signal<
    {
      engine: string;
      threads: number;
      metatile: number;
      pass: string;
      tilesPerSecond: number;
      seconds: number;
      tiles: number;
      bytes: number;
      peakBytes: number;
      cpuPercent: number;
    }[]
  >([]);
  rates = computed(() => this.benchmark().map((row) => row.tilesPerSecond));
  async importResults(input: HTMLInputElement) {
    const f = input.files?.[0];
    if (!f) return;
    try {
      const rows = JSON.parse(await f.text());
      if (
        !Array.isArray(rows) ||
        !rows.every((r) => Number.isFinite(r.tilesPerSecond))
      )
        throw Error("Expected results.json from run-benchmarks.ps1");
      this.benchmark.set(rows);
    } catch (e) {
      this.api.error.set(String(e));
    }
  }
  sheets = signal<string[]>([]);
  reportPath = signal("");
  async report(dialog: HTMLDialogElement, job?: Job, file?: File) {
    try {
      const module = await import("./process-report");
      if (file && file.size > 1048576)
        throw Error("Expected a small processing-report.json file");
      const data = job ?? module.parseReport(await file!.text());
      this.sheets.set(await module.renderReport(data, this.tr()));
      this.reportPath.set("");
      dialog.showModal();
    } catch (e) {
      this.api.error.set(String(e));
    }
  }
  async saveReport() {
    try {
      const path = await save({
        defaultPath: "Process Report.pdf",
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      });
      if (!path) return;
      await (await import("./process-report")).writeReport(path, this.sheets());
      this.reportPath.set(path);
    } catch (e) {
      this.reportPath.set(String(e));
    }
  }
  async refresh() {
    this.jobs.set(await this.api.call<Job[]>("jobs"));
  }
  importing = signal(false);
  model = this.builder.group({
    triangles: 16000,
    levels: 6,
    textureSize: 4096,
    input: "",
    output: "",
    epsg: [null as number | null, Validators.required],
    lon: [null as number | null, Validators.required],
    lat: [null as number | null, Validators.required],
    height: 0,
    radius: [null as number | null, Validators.required],
  });
  get obj() {
    return this.model.value.input?.toLowerCase().endsWith(".obj");
  }
  get glb() {
    return this.model.value.input?.toLowerCase().endsWith(".glb");
  }
  async modelPath(folder: boolean) {
    const file = folder
      ? await open({ directory: true, multiple: false })
      : await open({
          multiple: false,
          filters: [{ name: "3D", extensions: ["las", "laz", "glb", "obj"] }],
        });
    if (file) this.model.controls[folder ? "output" : "input"].setValue(file);
  }
  async enqueue(start: boolean, importModel = false) {
    if (
      this.page() === 3 &&
      this.total() > 10000000 &&
      !(await confirm(
        this.total().toLocaleString() +
          " " +
          this.t(
            "tiles scheduled. Check the zoom range and free space. Continue?",
            "karo planlandı. Seviyeleri ve boş alanı kontrol edin. Devam edilsin mi?",
          ),
        { title: "repTile", kind: "warning" },
      ))
    )
      return;
    const { input, output, epsg, lon, lat, height, radius } =
      this.model.getRawValue();
    const id = await this.api.call<string>("enqueue", {
      options: importModel
        ? {
            mode: "model",
            ...(this.obj
              ? {
                  obj: {
                    triangles: this.model.value.triangles,
                    levels: this.model.value.levels,
                    textureSize: this.model.value.textureSize,
                  },
                }
              : {}),
            input,
            output,
            placement: {
              epsg: epsg ?? 0,
              lon: lon ?? 0,
              lat: lat ?? 0,
              height: height ?? 0,
              radius: radius ?? 0,
            },
          }
        : this.page() === 7
          ? {
              ...this.reproject.getRawValue(),
              input: this.file()?.path,
              mode: "reproject",
              format: "deflate",
            }
          : this.page() === 5
            ? {
                ...this.cog.getRawValue(),
                input: this.file()?.path,
                mode: "cog",
              }
            : this.config(),
    });
    await this.refresh();
    if (start) {
      this.console.set(true);
      await this.action(id, "start");
    } else this.go(8);
  }
  async action(id: string, action: string) {
    const old = this.jobs().find((j) => j.id === id);
    if (
      action === "start" &&
      old &&
      ["Paused", "Interrupted", "Failed"].includes(old.status) &&
      old.config["mode"] === "image"
    ) {
      const ranges = await this.api.call<{ count: number }[]>("estimate", {
        options: old.config,
      });
      const count = ranges.reduce((sum, item) => sum + item.count, 0);
      if (
        count > 10000000 &&
        !(await confirm(
          count.toLocaleString() +
            " " +
            this.t(
              "tiles scheduled. Resume this range?",
              "karo planlandı. Bu aralık sürdürülsün mü?",
            ),
          { title: "repTile", kind: "warning" },
        ))
      )
        return;
    }
    await this.api.call("control", { id, action });
    this.logs.update((a) => [
      new Date().toLocaleTimeString() + " " + action + " " + id,
      ...a.slice(0, 99),
    ]);
    await this.refresh();
  }
}
export const start = () =>
  bootstrapApplication(App, {
    providers: [
      providePrimeNG({
        unstyled: true,
        csp: {
          nonce:
            document.querySelector("rt-app")?.getAttribute("ngCspNonce") ||
            undefined,
        },
      }),
      importProvidersFrom(
        LucideAngularModule.pick({
          LayoutDashboard,
          ScanSearch,
          Map,
          Grid2x2,
          Mountain,
          Box,
          FileOutput,
          Orbit,
          ListChecks,
          Gauge,
          Settings,
          Info,
          PanelLeft,
          FolderOpen,
          Plus,
          Sun,
          Moon,
          Terminal,
          ChevronDown,
        }),
      ),
      provideRouter(
        [
          { path: "tile-generator", redirectTo: paths[3], pathMatch: "full" },
          ...paths.map((path) => ({ path, component: RouteMarker })),
          { path: "", redirectTo: paths[0], pathMatch: "full" },
        ],
        withHashLocation(),
      ),
    ],
  });

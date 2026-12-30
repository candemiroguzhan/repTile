import type * as GeoJSON from "geojson";
import {
  Component,
  ElementRef,
  viewChild,
  input,
  output,
  effect,
  inject,
} from "@angular/core";
import maplibre, { Map as GLMap, GeoJSONSource } from "maplibre-gl";
import { invoke } from "@tauri-apps/api/core";
import type { Raster } from "./studio";
interface Style {
  mode: string;
  range: [number, number];
}
const sources = new Map<string, { path: string; style: Style | null }>();
let seq = 0;
maplibre.addProtocol("reptile", async ({ url }, abort) => {
  const [id, ...coords] = url.slice(10).split("/");
  const source = sources.get(id);
  if (!source || abort.signal.aborted) throw Error("Preview closed");
  const data = await invoke<ArrayBuffer>("preview", {
    ...source,
    tile: coords.map(Number),
  });
  return { data };
});
@Component({
  selector: "rt-map",
  template: `<div #canvas class="absolute inset-0"></div>
    <div class="tools absolute left-3 top-3 flex gap-1 flex-wrap">
      <button (click)="fit()">Fit</button
      ><button (click)="world()">World</button>
      <button (click)="grid = !grid; draw()" [class.active]="grid">Grid</button>
      <button (click)="visible = !visible; opacity()">Raster</button>
      <input
        type="range"
        min="0"
        max="1"
        step=".05"
        aria-label="Opacity"
        value="1"
        (input)="alpha = +$any($event.target).value; opacity()"
      />
      <output class="opacity-value">{{ (alpha * 100).toFixed(0) }}%</output>
      <button (click)="choose()" [class.active]="selecting">Extent</button>
      <button (click)="clear()">Clear</button>
    </div>
    @if (selecting) {
      <span class="absolute left-3 bottom-10">Click two opposite corners</span>
    }`,
  styles:
    ":host{position:relative;display:block;flex:1;min-width:0}span{background:#111820;color:white;padding:6px}input{width:72px}",
})
export class MapView {
  raster = input<Raster | null>(null);
  style = input<Style | null>(null);
  private current: Raster | null = null;
  extent = output<number[] | null>();
  position = output<string>();
  canvas = viewChild.required<ElementRef>("canvas");
  map?: GLMap;
  id = String(++seq);
  grid = false;
  visible = true;
  alpha = 1;
  selecting = false;
  first?: number[];
  box?: number[];
  observer = new ResizeObserver(() => this.map?.resize());
  constructor() {
    effect(() => {
      const r = this.raster();
      this.style();
      if (this.map?.getSource("lines")) this.load(r);
    });
  }
  ngAfterViewInit() {
    const container = this.canvas().nativeElement;
    this.observer.observe(container);
    const m = (this.map = new GLMap({
      container,
      style: {
        version: 8,
        sources: {},
        layers: [
          {
            id: "bg",
            type: "background",
            paint: { "background-color": "#111c27" },
          },
        ],
      },
      maxTileCacheSize: 64,
      renderWorldCopies: false,
      attributionControl: false,
    }));
    m.addControl(new maplibre.NavigationControl());
    m.addControl(new maplibre.ScaleControl());
    m.on("load", () => {
      m.addSource("lines", {
        type: "geojson",
        data: { type: "FeatureCollection", features: [] },
      });
      m.addLayer({
        id: "line",
        type: "line",
        source: "lines",
        paint: { "line-color": ["get", "color"], "line-width": 1.4 },
      });
      this.load(this.raster());
    });
    m.on("moveend", () => this.draw());
    m.on("mousemove", (e) =>
      this.position.emit(
        e.lngLat.lng.toFixed(6) +
          "°, " +
          e.lngLat.lat.toFixed(6) +
          "°   z " +
          m.getZoom().toFixed(2),
      ),
    );
    m.on("click", (e) => {
      if (!this.selecting) return;
      const [x, y] = e.lngLat.toArray();
      if (!this.first) {
        this.first = [x, y];
        return;
      }
      const [a, b] = this.first;
      this.box = [
        Math.min(a, x),
        Math.min(b, y),
        Math.max(a, x),
        Math.max(b, y),
      ];
      this.extent.emit(this.box);
      this.selecting = false;
      this.draw();
    });
  }
  choose() {
    this.selecting = !this.selecting;
    this.first = undefined;
  }
  clear() {
    this.box = undefined;
    this.first = undefined;
    this.selecting = false;
    this.extent.emit(null);
    this.draw();
  }
  load(r: Raster | null) {
    const m = this.map!;
    if (m.getLayer("image")) {
      m.removeLayer("image");
      m.removeSource("raster");
    }
    sources.delete(this.id);
    const changed = r !== this.current;
    this.current = r;
    if (changed) this.clear();
    if (!r?.bounds) return;
    this.id = String(++seq);
    sources.set(this.id, { path: r.path, style: this.style() });
    m.addSource("raster", {
      type: "raster",
      tiles: ["reptile://" + this.id + "/{z}/{x}/{y}"],
      bounds: r.bounds as [number, number, number, number],
      tileSize: 256,
      maxzoom: 22,
    });
    m.addLayer({ id: "image", type: "raster", source: "raster" }, "line");
    this.opacity();
    if (changed) this.fit();
  }
  opacity() {
    if (this.map?.getLayer("image"))
      this.map.setPaintProperty(
        "image",
        "raster-opacity",
        this.visible ? this.alpha : 0,
      );
  }
  fit() {
    const b = this.raster()?.bounds;
    if (b)
      this.map!.fitBounds(b as [number, number, number, number], {
        padding: 48,
        duration: 0,
      });
  }
  world() {
    this.map!.jumpTo({ center: [0, 0], zoom: 0 });
  }
  draw() {
    const m = this.map!;
    const src = m.getSource("lines") as GeoJSONSource;
    if (!src) return;
    const features: GeoJSON.Feature<GeoJSON.LineString>[] = [];
    function line(coordinates: number[][], color: string) {
      features.push({
        type: "Feature",
        properties: { color },
        geometry: { type: "LineString", coordinates },
      });
    }
    function rect(b: number[] | undefined, c: string) {
      if (b) {
        const [l, s, r, n] = b;
        line(
          [
            [l, s],
            [r, s],
            [r, n],
            [l, n],
            [l, s],
          ],
          c,
        );
      }
    }
    if (this.grid) {
      const n = 2 ** Math.floor(m.getZoom());
      const b = m.getBounds();
      const y = (v: number) =>
        (n * (1 - Math.asinh(Math.tan((v * Math.PI) / 180)) / Math.PI)) / 2;
      for (
        let i = Math.max(0, Math.ceil((n * (b.getWest() + 180)) / 360));
        i <= Math.min(n, (n * (b.getEast() + 180)) / 360);
        i++
      ) {
        const lon = (i * 360) / n - 180;
        line(
          [
            [lon, -85.051129],
            [lon, 85.051129],
          ],
          "#46647a",
        );
      }
      for (
        let j = Math.max(0, Math.ceil(y(b.getNorth())));
        j <= Math.min(n, y(b.getSouth()));
        j++
      ) {
        const lat =
          (Math.atan(Math.sinh(Math.PI * (1 - (2 * j) / n))) * 180) / Math.PI;
        line(
          [
            [-180, lat],
            [180, lat],
          ],
          "#46647a",
        );
      }
    }
    rect(this.raster()?.bounds, "#22c55e");
    rect(this.box, "#f59e0b");
    src.setData({ type: "FeatureCollection", features });
  }
  ngOnDestroy() {
    this.observer.disconnect();
    sources.delete(this.id);
    this.map?.remove();
  }
}

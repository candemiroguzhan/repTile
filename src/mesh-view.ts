import {
  Component,
  ElementRef,
  input,
  output,
  signal,
  viewChild,
} from "@angular/core";
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import type * as Cesium from "@cesium/engine";

type Library = typeof import("./cesium-local");
declare global {
  interface Window {
    CESIUM_BASE_URL: string;
  }
}
async function library() {
  window.CESIUM_BASE_URL = new URL("cesium/", document.baseURI).href;
  return import("./cesium-local");
}
interface Imagery {
  id: string;
  label: string;
  size: number;
  geographic?: boolean;
  min: number;
  max: number;
  path?: string;
  bounds?: number[];
}
interface Layer {
  bounds: [number, number, number, number];
  maxzoom: number;
}
@Component({
  selector: "rt-mesh",
  template: `
    <div #host class="globe"></div>
    <div class="mesh-tools">
      <button (click)="close.emit()">← 2D</button>
      <button (click)="fit()">Fit</button>
      @if (!textured()) {
        <button [disabled]="!!imageId()" (click)="toggleContours()">
          {{ contours() ? "Hide contours" : "Show contours" }}
        </button>
        <label
          >Height ×{{ factor() }}
          <input
            aria-label="Height exaggeration"
            type="range"
            min="1"
            max="20"
            [value]="factor()"
            (input)="exaggerate(+$any($event.target).value)"
        /></label>
        <select
          aria-label="Orthophoto"
          [value]="imageId()"
          (change)="drape($any($event.target).value)"
        >
          <option value="">Relief</option>
          @for (item of imagery(); track item.id) {
            <option [value]="item.id">
              {{ item.label }} · z{{ item.min }}–{{ item.max }}
            </option>
          }
          @if (source(); as photo) {
            <option value="source">{{ photo.label }}</option>
          }
        </select>
        <button (click)="openPhoto()">+ Orthophoto</button>
        @if (imageId()) {
          <label
            >Opacity {{ opacity() }}%<input
              aria-label="Texture opacity"
              type="range"
              min="0"
              max="100"
              [value]="opacity()"
              (input)="setOpacity(+$any($event.target).value)"
          /></label>
        }
      }
    </div>
    <div class="mesh-status">
      {{ error() || loaded() + " tiles · " + status() }}
      @if (imageId()) {
        · {{ textures() }} images
      }
    </div>
  `,
  styles: `
    :host {
      display: block;
      position: relative;
      flex: 1;
      min-width: 0;
      background: #101b24;
    }
    .globe {
      position: absolute;
      inset: 0;
    }
    .mesh-tools,
    .mesh-status {
      position: absolute;
      left: 12px;
      display: flex;
      align-items: center;
      gap: 5px;
      flex-wrap: wrap;
      max-width: calc(100% - 24px);
      background: var(--panel);
      border: 1px solid var(--line);
      border-radius: 5px;
      padding: 5px;
    }
    select {
      max-width: 220px;
    }
    .mesh-tools {
      top: 12px;
    }
    .mesh-status {
      bottom: 36px;
      padding: 8px;
      font: 12px "JetBrains Mono";
    }
    label {
      gap: 8px;
      margin: 0 6px;
    }
    input {
      max-width: 105px;
    }
  `,
})
export class MeshView {
  imagery = input<Imagery[]>([]);
  imageId = signal("");
  textures = signal(0);
  opacity = signal(100);
  source = signal<Imagery | null>(null);
  private overlay?: Cesium.ImageryLayer;
  private relief?: Cesium.Material;
  private generation = 0;
  async openPhoto() {
    const path = await open({
      multiple: false,
      filters: [
        { name: "Orthophoto", extensions: ["tif", "tiff", "vrt", "btf"] },
      ],
    });
    if (!path) return;
    try {
      const data = await invoke<{
        bounds?: number[];
        nativeZoom: number;
        bands: { type: string }[];
      }>("inspect", { path, stats: false });
      if (!data.bounds || data.bands[0]?.type !== "Byte")
        throw Error(
          "Select a georeferenced 8-bit orthophoto or an exported imagery tileset.",
        );
      this.source.set({
        id: "source",
        label: path.split(/[\\/]/).pop()!,
        size: 256,
        min: 0,
        max: data.nativeZoom ?? 22,
        bounds: data.bounds,
        path,
      });
      await this.drape("source");
    } catch (e) {
      this.error.set(String(e));
    }
  }
  setOpacity(value: number) {
    this.opacity.set(value);
    if (this.overlay) this.overlay.alpha = value / 100;
    this.widget?.scene.requestRender();
  }
  async drape(id: string) {
    const widget = this.widget,
      C = this.cesium,
      layer = this.layer;
    if (!widget || !C || !layer) return;
    const generation = ++this.generation;
    this.error.set("");
    this.textures.set(0);
    if (this.overlay) {
      widget.imageryLayers.remove(this.overlay);
      this.overlay = undefined;
    }
    widget.scene.globe.material = this.relief;
    this.imageId.set("");
    widget.scene.requestRender();
    const chosen =
      id === "source" ? this.source() : this.imagery().find((i) => i.id === id);
    if (!chosen) return;
    try {
      const read = (tile: number[] | null) =>
        invoke<ArrayBuffer>("imagery_file", { id, tile });
      const bounds =
        chosen.bounds ??
        JSON.parse(new TextDecoder().decode(await read(null))).bounds;
      if (this.disposed || generation !== this.generation) return;
      const b = layer.bounds;
      const west = Math.max(b[0], bounds[0]),
        south = Math.max(b[1], bounds[1], -85.05112878),
        east = Math.min(b[2], bounds[2]),
        north = Math.min(b[3], bounds[3], 85.05112878);
      if (!(west < east && south < north))
        throw Error("The orthophoto and terrain do not overlap.");
      const rectangle = C.Rectangle.fromDegrees(west, south, east, north);
      const provider = new C.UrlTemplateImageryProvider({
        url: new URL("imagery/{z}/{x}/{y}", document.baseURI).href,
        rectangle,
        minimumLevel: 0,
        maximumLevel: chosen.max,
        tilingScheme: chosen.geographic
          ? new C.GeographicTilingScheme()
          : undefined,
        tileWidth: chosen.size,
        tileHeight: chosen.size,
        enablePickFeatures: false,
      });
      const blank = () => {
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = 1;
        return canvas;
      };
      let pending = 0;
      provider.requestImage = (x, y, z) => {
        if (z < chosen.min || this.disposed || generation !== this.generation)
          return Promise.resolve(blank());
        if (pending >= 8) return undefined;
        pending++;
        const tile = [z, x, y];
        const request = chosen.path
          ? invoke<ArrayBuffer>("preview", { path: chosen.path, tile })
          : read(tile);
        return request
          .then(async (bytes) => {
            if (!bytes.byteLength) return blank();
            const bitmap = await createImageBitmap(new Blob([bytes]), {
              imageOrientation: "flipY",
              premultiplyAlpha: "none",
            });
            if (!this.disposed && generation === this.generation)
              this.textures.update((n) => n + 1);
            return bitmap;
          })
          .catch((e) => {
            if (generation === this.generation) this.error.set(String(e));
            return blank();
          })
          .finally(() => {
            pending--;
            if (!this.disposed) widget.scene.requestRender();
          });
      };
      widget.scene.globe.material = undefined;
      this.overlay = widget.imageryLayers.addImageryProvider(provider);
      this.imageId.set(id);
      this.setOpacity(this.opacity());
    } catch (e) {
      this.error.set(String(e));
    }
  }
  job = input.required<string>();
  textured = input(false);
  private model?: Cesium.Cesium3DTileset;
  low = input(0);
  high = input(3000);
  close = output<void>();
  host = viewChild.required<ElementRef>("host");
  status = signal("Loading local pyramid…");
  loaded = signal(0);
  error = signal("");
  contours = signal(true);
  factor = signal(1);
  private cesium?: Library;
  private widget?: Cesium.CesiumWidget;
  private layer?: Layer;
  private disposed = false;
  async ngAfterViewInit() {
    try {
      const C = (this.cesium = await library());
      if (this.disposed) return;
      const id = this.job();
      const read = (tile: number[] | null) =>
        invoke<ArrayBuffer>("mesh_file", { id, tile });
      const layer = (this.layer = JSON.parse(
        new TextDecoder().decode(await read(null)),
      ) as Layer);
      const count = () => {
        if (!this.disposed) this.loaded.update((n) => n + 1);
      };
      // Scope Cesium's derived resources to a single completed job. No HTTP requests.
      const local = (r: Cesium.Resource): Cesium.Resource => {
        const clone = r.clone.bind(r);
        r.clone = (result) => local(clone(result));
        r.fetchJson = async () => layer;
        r.fetchArrayBuffer = async () => {
          if (this.textured()) {
            const coord = new URL(r.url).pathname.match(
              /\/(\d+)\/(\d+)\/(\d+)\.glb$/,
            );
            if (!coord) throw Error("Unexpected model resource");
            return read(coord.slice(1).map(Number));
          }
          const match = new URL(r.url).pathname.match(
            /\/(\d+)\/(\d+)\/(\d+)\.terrain$/,
          );
          if (!match) throw Error("Unexpected terrain resource");
          const data = await read(match.slice(1).map(Number));
          const stream = new Blob([data])
            .stream()
            .pipeThrough(new DecompressionStream("gzip"));
          const raw = await new Response(stream).arrayBuffer();
          count();
          return raw;
        };
        return r;
      };
      if (this.textured()) {
        const widget = (this.widget = new C.CesiumWidget(
          this.host().nativeElement,
          {
            baseLayer: false,
            globe: false,
            skyBox: false,
            skyAtmosphere: false,
            requestRenderMode: true,
          },
        ));
        widget.scene.backgroundColor = C.Color.fromCssColorString("#101b24");
        const model = await C.Cesium3DTileset.fromUrl(
          local(
            new C.Resource({
              url: new URL("model/tileset.json", document.baseURI).href,
            }),
          ),
          { maximumScreenSpaceError: 4 },
        );
        if (this.disposed) {
          model.destroy();
          return;
        }
        this.model = model;
        model.tileLoad.addEventListener(count);
        model.tileFailed.addEventListener((e: { message: string }) =>
          this.error.set(e.message),
        );
        widget.scene.primitives.add(model);
        this.status.set("3D Tiles 1.1 · GLB");
        this.fit();
        return;
      }
      const provider = await C.CesiumTerrainProvider.fromUrl(
        local(
          new C.Resource({ url: new URL("terrain/", document.baseURI).href }),
        ),
        { requestVertexNormals: false },
      );
      if (this.disposed) return;
      provider.errorEvent.addEventListener((e: Cesium.TileProviderError) =>
        this.error.set(e.message),
      );
      const widget = (this.widget = new C.CesiumWidget(
        this.host().nativeElement,
        {
          terrainProvider: provider,
          baseLayer: false,
          skyBox: false,
          skyAtmosphere: false,
          requestRenderMode: true,
        } as ConstructorParameters<typeof C.CesiumWidget>[1],
      ));
      const scene = widget.scene;
      scene.globe.cartographicLimitRectangle = C.Rectangle.fromDegrees(
        ...layer.bounds,
      );
      scene.globe.baseColor = C.Color.fromCssColorString("#417465");
      scene.globe.maximumScreenSpaceError = 1.4;
      scene.globe.showGroundAtmosphere = false;
      scene.backgroundColor = C.Color.fromCssColorString("#101b24");
      scene.globe.material = new C.Material({
        fabric: {
          type: "RepTileElevation",
          uniforms: {
            minMetres: this.low(),
            maxMetres: this.high(),
            isolines: 1.0,
            heightScale: 1.0,
          },
          source: `czm_material czm_getMaterial(czm_materialInput surface) {
          czm_material m = czm_getDefaultMaterial(surface);
          float h = surface.height/heightScale;
          float t = clamp((h-minMetres)/max(maxMetres-minMetres,0.001),0.0,1.0);
          vec3 tint = mix(vec3(0.08,0.23,0.28),vec3(0.17,0.52,0.38),smoothstep(0.0,0.43,t));
          tint = mix(tint,vec3(0.81,0.69,0.42),smoothstep(0.43,0.77,t));
          tint = mix(tint,vec3(0.96,0.95,0.89),smoothstep(0.77,1.0,t));
          float stepSize = max(1.0,(maxMetres-minMetres)/10.0);
          float delta = abs(fract(h/stepSize+0.5)-0.5)*stepSize;
          float widthMetres = fwidth(h);
          float line = 1.0-smoothstep(0.0, max(0.0001,widthMetres),delta);
          m.diffuse = czm_gammaCorrect(tint*(1.0-0.42*line*isolines*step(0.0001,widthMetres)));
          m.alpha=1.0;
          return m;
        }`,
        },
      });
      this.relief = scene.globe.material;
      this.fit();
      this.status.set("LOD 0–" + layer.maxzoom + " · Ctrl + drag to orbit");
    } catch (e) {
      this.error.set(String(e));
    }
  }
  fit() {
    if (!this.widget || !this.layer) return;
    const C = this.cesium!;
    if (this.model) {
      const sphere = this.model.boundingSphere;
      this.widget.camera.viewBoundingSphere(
        sphere,
        new C.HeadingPitchRange(0, -Math.PI / 3.2, sphere.radius * 2.25),
      );
      this.widget.camera.lookAtTransform(C.Matrix4.IDENTITY);
      this.widget.scene.requestRender();
      return;
    }
    const [w, s, e, n] = this.layer.bounds;
    const center = C.Cartesian3.fromDegrees((w + e) / 2, (s + n) / 2);
    const radius = Math.max(
      100,
      C.Cartesian3.distance(
        C.Cartesian3.fromDegrees(w, s),
        C.Cartesian3.fromDegrees(e, n),
      ) * 0.5,
    );
    const camera = this.widget.camera;
    camera.lookAt(
      center,
      new C.HeadingPitchRange(0, -Math.PI / 3.6, radius * 2.65),
    );
    camera.lookAtTransform(C.Matrix4.IDENTITY);
    this.widget.scene.requestRender();
  }
  toggleContours() {
    if (!this.widget) return;
    const scene = this.widget.scene;
    this.contours.update((v) => !v);
    if (scene.globe.material)
      scene.globe.material.uniforms["isolines"] = this.contours() ? 1 : 0;
    scene.requestRender();
  }
  exaggerate(v: number) {
    this.factor.set(v);
    if (this.widget) {
      const scene = this.widget.scene;
      if (this.relief) this.relief.uniforms["heightScale"] = v;
      scene.verticalExaggeration = v;
      this.widget.scene.requestRender();
    }
  }
  ngOnDestroy() {
    this.disposed = true;
    this.widget?.destroy();
  }
}

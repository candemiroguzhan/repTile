import { Component, input } from "@angular/core";
import { LucideAngularModule } from "lucide-angular";

const topics: Record<string, [string, string, string, string]> = {
  input: [
    "Input data",
    "Girdi verileri",
    "Select one raster from the list. Adding files keeps them separate. Pixel size uses the source CRS units. NoData marks missing measurements. The extent gives the outer pixel edges.",
    "Listeden bir raster seçin. Eklenen dosyalar ayrı tutulur. Piksel boyutu kaynak koordinat sisteminin birimindedir. NoData ölçüm bulunmayan pikselleri, sınırlar ise dış piksel kenarlarını gösterir.",
  ],
  output: [
    "Output projection and files",
    "Çıktı projeksiyonu ve dosyalar",
    "Same as input preserves the coordinate system. EPSG:3857 creates web tiles. EPSG:4326 uses two geographic root tiles. Other projections use a square local grid anchored at the upper left of the full image. Keep tilematrix.json with these files.\n\nXYZ rows start at the north, TMS rows at the south. A 512 px tile covers the same area as 256 px at the same level with twice the sampling density per axis. Use an empty folder for each configuration.",
    "Kaynakla aynı seçeneği koordinat sistemini korur. EPSG:3857 web karoları, EPSG:4326 iki kök karolu coğrafi ızgara üretir. Diğer projeksiyonlarda tüm görüntünün sol üst köşesine bağlı kare yerel ızgara kullanılır. Bu dosyalarla birlikte tilematrix.json dosyasını saklayın.\n\nXYZ satırları kuzeyden, TMS güneyden başlar. Aynı seviyede 512 piksellik karo 256 ile aynı alanı her eksende iki kat sık örnekler. Her yapılandırma için boş klasör seçin.",
  ],
  zoom: [
    "Zoom and detail",
    "Yakınlaştırma ve ayrıntı",
    "Both limits are included. One extra level halves pixel spacing and can multiply tile count by four. Native zoom estimates the level closest to source resolution. Higher zoom cannot recover missing detail. Local grids start with one tile for the whole dataset. Web zoom numbers are not interchangeable with local levels.",
    "İki sınır da dahildir. Her ek seviye piksel aralığını yarıya indirir ve karo sayısını dört katına çıkarabilir. Doğal seviye, kaynak çözünürlüğüne en yakın tahmindir. Üst seviyeler yeni ayrıntı kazandırmaz. Yerel ızgarada seviye sıfır tüm veriyi tek karoda kapsar. Yerel seviyeler web yakınlaştırmasıyla aynı değildir.",
  ],
  image: [
    "Image and resampling",
    "Görüntü ve örnekleme",
    "PNG and lossless WebP preserve encoded pixel values. Quality controls lossy JPEG and WebP. JPEG uses a background instead of transparency. Choose nearest for class IDs, bilinear for photography, cubic or Lanczos for sharper edges and average when reducing resolution. Sharp filters may overshoot near strong edges.",
    "PNG ve kayıpsız WebP kodlanan piksel değerlerini korur. Kalite ayarı kayıplı JPEG ve WebP içindir. JPEG saydamlık yerine arka plan rengi kullanır. Sınıf kodlarında nearest, fotoğraflarda bilinear, keskin kenarlarda cubic veya Lanczos, küçültmede average seçin. Keskin filtreler sınır değerlerini aşabilir.",
  ],
  performance: [
    "Workers and memory",
    "İş parçacıkları ve bellek",
    "Zero workers selects automatic allocation. CUDA or OpenCL accelerates bilinear sampling of north-up 8-bit RGB without masks at native or finer resolution in the same CRS. Other areas fall back to GDAL. Encoding stays on CPU. The memory budget includes the GDAL block cache. A 4 × 4 metatile groups 16 tiles before encoding and needs larger buffers. Reduce its size before increasing workers if RAM is tight. Skip empty omits transparent tiles. Resume checks compatible previous work. Overwrite replaces existing tiles.",
    "Sıfır otomatik iş parçacığı sayısı seçer. CUDA veya OpenCL kuzeyi yukarıda olan maskesiz 8 bit RGB veriyi aynı koordinat sisteminde, doğal veya daha yüksek çözünürlükte bilinear ile örnekler. Diğer alanları GDAL işler. Kodlama CPU üzerinde kalır. Bellek bütçesine GDAL blok önbelleği dahildir. 4 × 4 metakaro kodlamadan önce 16 karoyu birlikte işler ve daha büyük tampon gerektirir. Bellek sınırlıysa iş parçacığı sayısını artırmadan önce metakaroyu küçültün. Skip empty saydam karoları atlar. Resume uyumlu işleri sürdürür. Overwrite mevcut karoları değiştirir.",
  ],
  reproject: [
    "Reprojection",
    "Yeniden projeksiyon",
    "GDAL transforms pixel locations into the target EPSG coordinate system and resamples onto a new grid. Output size and extent are calculated automatically. The input file is unchanged. Use 4326 for longitude and latitude, 3857 for web mapping, or the survey CRS appropriate to your area. For example, 32636 is WGS 84 / UTM zone 36N.\n\nUse nearest for labels, bilinear for continuous values and average to downsample. Missing coverage uses NoData or alpha. No geoid correction is requested.",
    "GDAL piksel konumlarını hedef EPSG koordinat sistemine dönüştürür ve yeni bir ızgaraya örnekler. Çıktı boyutu ve sınırları otomatik hesaplanır. Kaynak dosya değişmez. Boylam ve enlem için 4326, web haritaları için 3857 veya çalışma bölgenize uygun ölçüm sistemini seçin. Örneğin 32636, WGS 84 / UTM 36 kuzey dilimidir.\n\nSınıf etiketlerinde nearest, sürekli değerlerde bilinear, küçültmede average kullanın. Kapsama dışındaki yerlerde NoData veya alfa kullanılır. Geoit düzeltmesi talep edilmez.",
  ],
  cog: [
    "Cloud Optimized GeoTIFF",
    "Bulut uyumlu GeoTIFF",
    "A COG stores tiled blocks and smaller overview images for selective reads. DEFLATE, LZW and ZSTD compress losslessly. Smaller blocks favor narrow windows. Larger blocks may help sequential access. Resampling affects overviews only. Use nearest for categorical data. Select a new file.",
    "COG, seçili alanları hızlı okumak için bloklar ve düşük çözünürlüklü görüntüler saklar. DEFLATE, LZW ve ZSTD kayıpsızdır. Küçük bloklar dar alanlarda, büyük bloklar sıralı okumada avantaj sağlayabilir. Örnekleme yalnızca alt çözünürlükleri etkiler. Sınıflı verilerde nearest kullanın. Yeni dosya seçin.",
  ],
  terrain: [
    "Elevation and terrain",
    "Yükseklik ve arazi",
    "Use a single-band DEM with heights in metres. Verify scale, offset and vertical datum. Terrain-RGB stores heights in 0.1 m steps in lossless PNG. Grayscale and color ramps are visualizations. Quantized Mesh uses a geographic TMS pyramid with uncovered samples filled at 0 m. Cesium placement expects ellipsoid heights.",
    "Metre cinsinden yükseklik içeren tek bantlı DEM kullanın. Ölçeği, ofseti ve düşey datumu doğrulayın. Terrain-RGB yüksekliği kayıpsız PNG içinde 0,1 m adımlarla saklar. Gri tonlar ve renk rampası görselleştirme içindir. Quantized Mesh coğrafi TMS piramidinde veri olmayan örnekleri 0 m ile doldurur. Cesium elipsoit yüksekliği bekler.",
  ],
  model: [
    "3D Tiles",
    "3B karolar",
    "A DEM alone produces shaded terrain. Optional imagery must overlap. OBJ uses local Y-up geometry. Link MTL with mtllib, assign usemtl to faces and reference JPEG files using map_Kd. Provide vt coordinates. Coarse levels use simplified geometry and smaller textures. Each local subdivision can create four children per tile. Depth 5 allows 1,365 models in total. LAS and LAZ need the source EPSG and metre heights. For GLB specify its origin in degrees, ellipsoid height and a radius in metres enclosing the model. Use an empty folder.",
    "Tek başına DEM gölgeli arazi üretir. İsteğe bağlı ortofoto örtüşmelidir. OBJ için Y yukarıdır. MTL dosyasını mtllib ile bağlayın, yüzlere usemtl atayın ve JPEG dosyalarını map_Kd ile belirtin. vt koordinatları gereklidir. Uzak seviyeler sadeleştirilmiş geometri ve küçük dokular kullanır. Her yerel alt seviye karo başına dört çocuk oluşturabilir. Derinlik 5 toplamda 1.365 modele ulaşabilir. LAS ve LAZ için kaynak EPSG kodu ve metre cinsinden yükseklik gerekir. GLB için başlangıç konumunu derece, elipsoit yüksekliğini ve modeli kapsayan yarıçapı metre olarak girin. Boş klasör kullanın.",
  ],
  cesium: [
    "3D preview",
    "3B önizleme",
    "Select a completed terrain job. Fit centers the camera. Ctrl and drag orbits the scene. Drape an overlapping orthophoto or a 3857 or 4326 imagery job. Zoom into the exported range. Height exaggeration and opacity affect display only.",
    "Tamamlanmış arazi işini açın. Fit kamerayı ortalar. Ctrl ile sürükleyerek sahneyi döndürün. Örtüşen ortofoto veya 3857 ya da 4326 görüntü işini seçin. Üretilen yakınlaştırma aralığına girin. Yükseklik abartısı ve saydamlık yalnızca görünümü etkiler.",
  ],
  inspect: [
    "Raster metadata",
    "Raster bilgileri",
    "WKT describes the coordinate reference system. Bands have separate data types, NoData and scale/offset. Physical value equals raw value times scale plus offset. Exact statistics can require reading the entire source.",
    "WKT koordinat referans sistemini tanımlar. Bantların veri tipi, NoData, ölçek ve ofset değerleri ayrı olabilir. Fiziksel değer ham değerin ölçekle çarpılıp ofsetin eklenmesiyle bulunur. Kesin istatistikler tüm kaynağın okunmasını gerektirebilir.",
  ],
  jobs: [
    "Processing jobs",
    "İşlem kuyruğu",
    "Start a pending job or resume compatible interrupted tiles. Check the report for errors, skipped tiles and output paths. Removing history leaves generated files on disk. Count estimates include empty tiles before filtering.",
    "Bekleyen işi başlatın veya uyumlu yarım işleri sürdürün. Hatalar, atlanan karolar ve çıktı yolları için raporu açın. Geçmişi kaldırmak diskteki dosyaları silmez. Tahmini sayıya filtreleme öncesindeki boş karolar da dahildir.",
  ],
  stats: [
    "Resources and activity",
    "Kaynaklar ve etkinlik",
    "CPU and memory show sampled system usage. Throughput measures processed tiles per second and varies with the encoder, source blocks and disk cache. Compare benchmarks with identical inputs and settings.",
    "CPU ve bellek örneklenen sistem kullanımını gösterir. Hız saniyede işlenen karo sayısıdır ve kodlayıcı, kaynak blokları ile disk önbelleğine göre değişir. Performansı aynı girdiler ve ayarlarla karşılaştırın.",
  ],
  map: [
    "Map preview",
    "Harita önizleme",
    "Fit centers the raster. Grid shows the Web Mercator preview grid regardless of export projection. Extent limits which tiles are scheduled. Border tiles retain their full footprint. Clear resets the selection.",
    "Fit rasterı ortalar. Grid, çıktı projeksiyonundan bağımsız olarak Web Mercator önizleme ızgarasını gösterir. Extent üretilecek karoları sınırlar. Kenar karoları tam boyutlu kalır. Clear seçimi kaldırır.",
  ],
  settings: [
    "Workspace preferences",
    "Çalışma tercihleri",
    "Theme and language change the interface. Saved preferences apply to this local application profile. Check job-specific controls before starting a new export.",
    "Tema ve dil arayüzü değiştirir. Kaydedilen tercihler yerel uygulama profilinde geçerlidir. Yeni çıktı almadan önce işe özel ayarları kontrol edin.",
  ],
};
@Component({
  selector: "rt-help",
  imports: [LucideAngularModule],
  template: ` <button
      class="help-trigger"
      type="button"
      [attr.aria-label]="title"
      [title]="title"
      (click)="
        $event.preventDefault(); $event.stopPropagation(); panel.showModal()
      "
    >
      <lucide-icon name="info" [size]="15" />
    </button>
    <dialog #panel [attr.aria-label]="title" (click)="$event.stopPropagation()">
      <div class="help-heading">
        <strong>{{ title }}</strong
        ><button type="button" autofocus (click)="panel.close()">
          {{ tr() ? "Kapat" : "Close" }} ×
        </button>
      </div>
      <div class="help-body">{{ entry[tr() ? 3 : 2] }}</div>
    </dialog>`,
})
export class Help {
  topic = input.required<string>();
  tr = input(false);
  get entry() {
    return topics[this.topic()] ?? topics["settings"];
  }
  get title() {
    return this.entry[this.tr() ? 1 : 0];
  }
}

import type { Job } from "./studio";
import { invoke } from "@tauri-apps/api/core";

export function parseReport(raw: string): Job {
  const data = JSON.parse(raw);
  const p = data?.report ?? data;
  if (
    !p ||
    typeof p !== "object" ||
    !["elapsed", "generated", "skipped", "bytes", "total"].every(
      (k) => Number.isFinite(p[k]) && p[k] >= 0,
    )
  )
    throw Error("Select a valid repTile processing-report.json");
  return {
    id: data.id ?? "—",
    status: data.status ?? (p.error ? "Error" : "—"),
    config: data.config ?? {},
    report: p,
  };
}

// One embedded high-resolution page image per A4 sheet. Offsets count bytes, not JS characters.
export function pdfPages(images: Uint8Array[]) {
  const enc = new TextEncoder(),
    parts: Uint8Array[] = [],
    offsets: number[] = [];
  let length = 0;
  function put(v: string | Uint8Array) {
    const bytes = typeof v === "string" ? enc.encode(v) : v;
    parts.push(bytes);
    length += bytes.length;
  }
  function obj(body: string, stream?: Uint8Array) {
    offsets.push(length);
    put(offsets.length + " 0 obj\n" + body);
    if (stream) {
      put("\nstream\n");
      put(stream);
      put("\nendstream");
    }
    put("\nendobj\n");
  }
  put("%PDF-1.4\n");
  obj("<< /Type /Catalog /Pages 2 0 R >>");
  obj(
    "<< /Type /Pages /Count " +
      images.length +
      " /Kids [" +
      images.map((_, i) => 3 + i * 3 + " 0 R").join(" ") +
      "] >>",
  );
  images.forEach((image, i) => {
    const n = i * 3 + 3;
    obj(
      "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /XObject << /Sheet " +
        (n + 1) +
        " 0 R >> >> /Contents " +
        (n + 2) +
        " 0 R >>",
    );
    obj(
      "<< /Type /XObject /Subtype /Image /Width 1785 /Height 2526 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length " +
        image.length +
        " >>",
      image,
    );
    const draw = enc.encode("q 595 0 0 842 0 0 cm /Sheet Do Q\n");
    obj("<< /Length " + draw.length + " >>", draw);
  });
  obj("<< /Title (Process Report) /Creator (repTile) >>");
  const start = length;
  put("xref\n0 " + (offsets.length + 1) + "\n0000000000 65535 f \n");
  for (const offset of offsets)
    put(String(offset).padStart(10, "0") + " 00000 n \n");
  put(
    "trailer\n<< /Size " +
      (offsets.length + 1) +
      " /Root 1 0 R /Info " +
      offsets.length +
      " 0 R >>\nstartxref\n" +
      start +
      "\n%%EOF\n",
  );
  const file = new Uint8Array(length);
  let pos = 0;
  for (const part of parts) {
    file.set(part, pos);
    pos += part.length;
  }
  return file;
}

export async function renderReport(job: Job, tr: boolean) {
  const p = job.report!,
    c = job.config;
  const t = (en: string, tu: string) => (tr ? tu : en);
  const num = (n: number, d = 0) =>
    Number.isFinite(n)
      ? n.toLocaleString(tr ? "tr-TR" : "en-US", { maximumFractionDigits: d })
      : "—";
  const canvas = document.createElement("canvas");
  canvas.width = 1785;
  canvas.height = 2526;
  const g = canvas.getContext("2d")!;
  g.scale(3, 3);
  const ink = "#122938",
    green = "#007960",
    muted = "#526779",
    light = "#eff5f6";
  const rect = (x: number, y: number, w: number, h: number, color: string) => {
    g.fillStyle = color;
    g.fillRect(x, y, w, h);
  };
  const text = (
    s: string,
    x: number,
    y: number,
    size = 10,
    color = ink,
    bold = false,
    width = 510,
  ) => {
    g.font = (bold ? "600 " : "400 ") + size + "px Inter, sans-serif";
    g.fillStyle = color;
    g.fillText(s, x, y, width);
  };
  await Promise.all([
    document.fonts.load("600 14px Inter"),
    document.fonts.load("400 10px Inter"),
  ]);
  const logo = new Image();
  logo.src = "assets/branding/reptile-icon.svg";
  await logo.decode();
  const pages: string[] = [];
  const date = new Date().toISOString().slice(0, 19).replace("T", " ") + " UTC";
  const begin = () => {
    rect(0, 0, 595, 842, "white");
    rect(0, 0, 595, 84, ink);
    rect(0, 84, 595, 3, "#22c55e");
    g.drawImage(logo, 36, 18, 49, 49);
    text("repTile", 90, 42, 20, "white", true);
    text("GEOSPATIAL RASTER PROCESSING STUDIO", 90, 59, 7, "#add9cf", true);
    text("Process Report", 397, 41, 18, "white", true);
    text(date, 398, 59, 9, "#c7dae3");
    rect(40, 795, 515, 1, "#cfdce3");
    text("repTile    /    " + job.id, 40, 814, 8, muted, false, 430);
    text(String(pages.length + 1).padStart(2, "0"), 535, 814, 10, green, true);
  };
  const finish = () => pages.push(canvas.toDataURL("image/jpeg", 0.95));
  const section = (s: string, y: number) => {
    rect(40, y - 12, 3, 15, green);
    text(s, 51, y, 12, ink, true);
  };
  begin();
  section(t("01    Processing summary", "01    İşlem özeti"), 122);
  text(
    t("Status", "Durum") + "   /   " + job.status,
    40,
    151,
    11,
    p.error ? "#af3737" : green,
    true,
  );
  text(
    String(c["mode"] ?? "JSON").toUpperCase(),
    400,
    151,
    10,
    muted,
    true,
    150,
  );
  const metrics = [
    [t("Elapsed", "Geçen süre"), num(p.elapsed, 3) + " s"],
    [t("Output", "Çıktı"), num(p.bytes / 1048576, 3) + " MiB"],
    [t("Workers", "İş parçacığı"), num(p.workers)],
  ];
  metrics.forEach(([k, v], i) => {
    let x = 40 + 174 * i;
    rect(x, 170, 166, 65, light);
    text(k, x + 12, 191, 9, muted);
    text(v, x + 12, 218, 16, ink, true, 143);
  });
  const tiles = p.total > 0;
  section(
    tiles
      ? t("Figure 1    Scheduled work", "Şekil 1    Planlanan iş dağılımı")
      : t(
          "Figure 1    File processing progress",
          "Şekil 1    Dosya işlem ilerlemesi",
        ),
    274,
  );
  const values = tiles
    ? [p.generated, p.skipped, Math.max(0, p.total - p.generated - p.skipped)]
    : [p.zoomDone, Math.max(0, p.zoomTotal - p.zoomDone)];
  const labels = tiles
    ? [
        t("Generated", "Üretilen"),
        t("Skipped", "Atlanan"),
        t("Remaining", "Kalan"),
      ]
    : [t("Processed", "İşlenen"), t("Remaining", "Kalan")];
  const colors = tiles ? [green, "#397aa8", "#ccd9df"] : [green, "#ccd9df"];
  const total = tiles ? p.total : p.zoomTotal;
  let x = 40;
  if (total > 0)
    values.forEach((v, i) => {
      const w = (515 * v) / total;
      rect(x, 298, w, 25, colors[i]);
      x += w;
      const left = 40 + i * 172;
      rect(left, 342, 9, 9, colors[i]);
      text(labels[i], left + 15, 350, 9, muted);
      text(
        (tiles ? num(v) + "   /   " : "") + num((100 * v) / total, 2) + "%",
        left + 15,
        370,
        11,
        ink,
        true,
        145,
      );
    });
  else text(t("No measurements available", "Ölçüm yok"), 40, 318);
  section(
    t("Table 1    Execution measurements", "Tablo 1    İşlem ölçümleri"),
    415,
  );
  const rows = [
    [t("Scheduled units", "Planlanan birim"), tiles ? num(p.total) : "—"],
    [t("Generated units", "Üretilen birim"), tiles ? num(p.generated) : "—"],
    [t("Skipped units", "Atlanan birim"), tiles ? num(p.skipped) : "—"],
    [
      t("Mean production rate", "Ortalama üretim hızı"),
      tiles && p.elapsed > 0 ? num(p.generated / p.elapsed, 2) + " / s" : "—",
    ],
    [t("Written bytes", "Yazılan bayt"), num(p.bytes)],
    [
      t("Last reported level", "Son bildirilen seviye"),
      tiles && c["mode"] !== "model" ? num(p.z) : "—",
    ],
    [t("Failure indicator", "Hata göstergesi"), num(p.failed)],
  ];
  rows.forEach(([k, v], i) => {
    const y = 438 + i * 36;
    rect(40, y, 515, 35, i % 2 ? "#f8fafb" : light);
    text(k, 53, y + 22, 10, muted);
    text(v, 313, y + 22, 11, ink, true, 228);
  });
  text(
    t(
      "Values reflect the recorded run. Skipped units can include existing and empty tiles.",
      "Değerler kayıtlı çalıştırmaya aittir. Atlanan birimler mevcut ve boş karoları içerebilir.",
    ),
    40,
    726,
    9,
    muted,
  );
  text(
    t(
      "The timestamp is the report creation time. A dash indicates unavailable information.",
      "Tarih raporun oluşturulma anıdır. Çizgi, bilginin bulunmadığını gösterir.",
    ),
    40,
    746,
    9,
    muted,
  );
  finish();
  if (Object.keys(c).length || p.error) {
    let y = 0;
    const next = () => {
      begin();
      section(
        t(
          "Table 2    Job configuration and diagnostics",
          "Tablo 2    İş yapılandırması ve tanılama",
        ),
        121,
      );
      rect(40, 140, 515, 26, ink);
      text(t("Parameter", "Parametre"), 50, 157, 9, "white", true);
      text(t("Recorded value", "Kayıtlı değer"), 206, 157, 9, "white", true);
      y = 166;
    };
    next();
    const entries = Object.entries(c).filter(([, v]) => v != null);
    if (c["gpu"])
      entries.unshift(
        ["GPU", p.gpuDevice || "CPU"],
        ["GPU metatiles", p.gpuMetatiles ?? 0],
      );
    if (p.error) entries.unshift(["Error", p.error]);
    for (const [i, [key, v]] of entries.entries()) {
      const value = typeof v === "object" ? JSON.stringify(v) : String(v);
      g.font = "400 10px Inter, sans-serif";
      let line = "";
      const lines = [];
      for (const ch of value) {
        if (g.measureText(line + ch).width > 331 || ch === "\n") {
          lines.push(line);
          line = "";
        }
        if (ch !== "\n") line += ch;
      }
      lines.push(line || "—");
      for (let j = 0; j < lines.length; j++) {
        if (y > 750) {
          finish();
          next();
        }
        rect(40, y, 515, 23, i % 2 ? "#f8fafb" : light);
        text(j ? "" : key, 50, y + 15, 9, muted, true, 145);
        text(lines[j], 206, y + 15, 10, ink, false, 335);
        y += 23;
      }
    }
    finish();
  }
  return pages;
}
export async function writeReport(path: string, pages: string[]) {
  const data = pdfPages(
    pages.map((url) =>
      Uint8Array.from(atob(url.split(",")[1]), (ch) => ch.charCodeAt(0)),
    ),
  );
  const encoded = Array.from(new TextEncoder().encode(path), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");
  await invoke("save_report", data, { headers: { "x-report-path": encoded } });
}

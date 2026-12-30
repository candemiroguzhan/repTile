import { describe, it, expect } from "vitest";
import { parseReport, pdfPages } from "./process-report";
describe("Process Report", () => {
  it("reads job JSON and standalone measurements without inferring a CRS", () => {
    const p = { elapsed: 2, generated: 4, total: 5, skipped: 1, bytes: 3456 };
    expect(parseReport(JSON.stringify(p)).config).toEqual({});
    expect(
      parseReport(JSON.stringify({ report: p, config: { outputEpsg: 32636 } }))
        .config["outputEpsg"],
    ).toBe(32636);
    expect(() => parseReport('{"generated":-1}')).toThrow();
  });
  it("writes binary-safe page and xref offsets", () => {
    const bytes = pdfPages([
      new Uint8Array([0, 255, 12]),
      new Uint8Array([255, 0]),
    ]);
    const s = new TextDecoder("latin1").decode(bytes);
    expect(s).toContain("/Count 2");
    const start = Number(s.match(/startxref\n(\d+)/)?.[1]);
    expect(s.slice(start, start + 4)).toBe("xref");
    for (const [i, row] of s.slice(start).split("\n").slice(3, 12).entries())
      expect(s.slice(Number(row.slice(0, 10)))).toMatch(
        new RegExp("^" + (i + 1) + " 0 obj"),
      );
  });
});

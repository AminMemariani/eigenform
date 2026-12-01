import { save } from "@tauri-apps/plugin-dialog";
import type { PlotSpec } from "../types";
import { kernel, isTauri } from "../kernel";
import { taggedToString } from "../values";
import { renderPlotSvg } from "./ScatterPlot";

interface View {
  x: [number, number];
  y: [number, number];
}
interface ExportOpts {
  wmm: number;
  hmm: number;
  fontPt: number;
  linePt: number;
  dpi: number;
}

const PT_PER_MM = 72 / 25.4;

/** Self-contained SVG with physical size; user units are points. */
export function buildExportSvg(plot: PlotSpec, view: View, o: ExportOpts): string {
  const wPt = o.wmm * PT_PER_MM;
  const hPt = o.hmm * PT_PER_MM;
  const body = renderPlotSvg(plot, view, {
    width: wPt,
    height: hPt,
    fontPx: o.fontPt,
    lineWidth: o.linePt,
    interactive: false,
  });
  return (
    `<?xml version="1.0" encoding="UTF-8"?>\n` +
    `<svg xmlns="http://www.w3.org/2000/svg" width="${o.wmm}mm" height="${o.hmm}mm" ` +
    `viewBox="0 0 ${wPt} ${hPt}" font-family="Helvetica, Arial, sans-serif">\n${body}\n</svg>\n`
  );
}

export function buildCsv(plot: PlotSpec): string {
  const lines: string[] = [];
  plot.series.forEach((s, i) => {
    const name = s.label ?? `series${i + 1}`;
    lines.push(`# ${name}`);
    lines.push(`${plot.xLabel ?? "x"},${plot.yLabel ?? "y"}${plot.yOffset ? ` (offset ${plot.yOffset})` : ""}`);
    const n = Math.max(s.x.length, s.y.length);
    for (let k = 0; k < n; k++) {
      const xv = s.x[k] ? taggedToString(s.x[k]) : "";
      const yv = s.y[k] ? taggedToString(s.y[k]) : "";
      lines.push(`${csvCell(xv)},${csvCell(yv)}`);
    }
  });
  return lines.join("\n") + "\n";
}

function csvCell(s: string): string {
  return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

function downloadBlob(name: string, blob: Blob) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function saveText(defaultName: string, ext: string, contents: string) {
  if (!isTauri()) {
    downloadBlob(defaultName, new Blob([contents], { type: "text/plain" }));
    return;
  }
  const path = await save({ defaultPath: defaultName, filters: [{ name: ext.toUpperCase(), extensions: [ext] }] });
  if (!path) return;
  await kernel.writeTextFile(path, contents);
}

export async function exportSvg(plot: PlotSpec, view: View, o: ExportOpts) {
  await saveText(`${plot.title ?? "plot"}.svg`, "svg", buildExportSvg(plot, view, o));
}

export async function exportCsv(plot: PlotSpec) {
  await saveText(`${plot.title ?? "plot"}.csv`, "csv", buildCsv(plot));
}

export async function exportPng(plot: PlotSpec, view: View, o: ExportOpts) {
  const svg = buildExportSvg(plot, view, o);
  const pxW = Math.round((o.wmm / 25.4) * o.dpi);
  const pxH = Math.round((o.hmm / 25.4) * o.dpi);
  const img = new Image();
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  await new Promise<void>((resolve, reject) => {
    img.onload = () => resolve();
    img.onerror = () => reject(new Error("SVG rasterisation failed"));
    img.src = url;
  });
  const canvas = document.createElement("canvas");
  canvas.width = pxW;
  canvas.height = pxH;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas unavailable");
  ctx.drawImage(img, 0, 0, pxW, pxH);
  URL.revokeObjectURL(url);
  const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, "image/png"));
  if (blob) downloadBlob(`${plot.title ?? "plot"}.png`, blob);
}

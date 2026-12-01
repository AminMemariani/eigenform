import { useCallback, useMemo, useRef, useState } from "react";
import type { PlotSpec } from "../types";
import { computeTicks, dataExtent, splitSegments } from "./ticks";
import { taggedToString } from "../values";
import { exportCsv, exportPng, exportSvg } from "./export";

const COLORS = ["#1d4ed8", "#b91c1c", "#047857", "#b45309", "#6d28d9", "#0e7490"];

interface Props {
  plot: PlotSpec;
}

interface View {
  x: [number, number];
  y: [number, number];
}

interface RenderOpts {
  width: number;
  height: number;
  fontPx: number;
  lineWidth: number;
  interactive: boolean;
}

/** Builds the SVG markup string for a plot; used for both on-screen render and export. */
export function renderPlotSvg(plot: PlotSpec, view: View, o: RenderOpts): string {
  const m = { l: o.fontPx * 5.5, r: o.fontPx, t: plot.title ? o.fontPx * 2.5 : o.fontPx, b: o.fontPx * 3.5 };
  const W = o.width;
  const H = o.height;
  const pw = W - m.l - m.r;
  const ph = H - m.t - m.b;
  const sx = (x: number) => m.l + ((x - view.x[0]) / (view.x[1] - view.x[0])) * pw;
  const sy = (y: number) => m.t + ph - ((y - view.y[0]) / (view.y[1] - view.y[0])) * ph;
  const xt = computeTicks(view.x[0], view.x[1], 5);
  const yt = computeTicks(view.y[0], view.y[1], 5);
  const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const parts: string[] = [];
  parts.push(`<rect x="0" y="0" width="${W}" height="${H}" fill="white"/>`);
  parts.push(`<clipPath id="plotclip"><rect x="${m.l}" y="${m.t}" width="${pw}" height="${ph}"/></clipPath>`);
  for (const t of xt) {
    const X = sx(t.value);
    parts.push(`<line x1="${X}" y1="${m.t}" x2="${X}" y2="${m.t + ph}" stroke="#e5e7eb" stroke-width="${o.lineWidth * 0.5}"/>`);
    parts.push(`<text x="${X}" y="${m.t + ph + o.fontPx * 1.3}" text-anchor="middle" font-size="${o.fontPx}">${esc(t.label)}</text>`);
  }
  for (const t of yt) {
    const Y = sy(t.value);
    parts.push(`<line x1="${m.l}" y1="${Y}" x2="${m.l + pw}" y2="${Y}" stroke="#e5e7eb" stroke-width="${o.lineWidth * 0.5}"/>`);
    parts.push(`<text x="${m.l - o.fontPx * 0.4}" y="${Y + o.fontPx * 0.35}" text-anchor="end" font-size="${o.fontPx}">${esc(t.label)}</text>`);
  }
  parts.push(`<rect x="${m.l}" y="${m.t}" width="${pw}" height="${ph}" fill="none" stroke="#374151" stroke-width="${o.lineWidth}"/>`);
  plot.series.forEach((s, i) => {
    const color = COLORS[i % COLORS.length];
    const segs = splitSegments(s.xDisplay, s.yDisplay);
    parts.push(`<g clip-path="url(#plotclip)">`);
    if (plot.type === "line") {
      for (const seg of segs) {
        if (seg.length < 2) {
          const [x, y] = seg[0];
          parts.push(`<circle cx="${sx(x)}" cy="${sy(y)}" r="${o.lineWidth * 1.5}" fill="${color}"/>`);
          continue;
        }
        const d = seg.map(([x, y], k) => `${k === 0 ? "M" : "L"}${sx(x).toFixed(2)},${sy(y).toFixed(2)}`).join(" ");
        parts.push(`<path d="${d}" fill="none" stroke="${color}" stroke-width="${o.lineWidth}"/>`);
      }
    } else {
      for (const seg of segs)
        for (const [x, y] of seg)
          parts.push(`<circle cx="${sx(x).toFixed(2)}" cy="${sy(y).toFixed(2)}" r="${o.lineWidth * 2}" fill="${color}"/>`);
    }
    parts.push(`</g>`);
  });
  if (plot.title) parts.push(`<text x="${W / 2}" y="${o.fontPx * 1.4}" text-anchor="middle" font-size="${o.fontPx * 1.2}" font-weight="600">${esc(plot.title)}</text>`);
  if (plot.xLabel) parts.push(`<text x="${m.l + pw / 2}" y="${H - o.fontPx * 0.5}" text-anchor="middle" font-size="${o.fontPx}">${esc(plot.xLabel)}</text>`);
  const yLabel = plot.yLabel ? plot.yLabel : "";
  const yNote = plot.yOffset ? ` (offset: ${plot.yOffset})` : "";
  if (yLabel || yNote)
    parts.push(`<text transform="translate(${o.fontPx},${m.t + ph / 2}) rotate(-90)" text-anchor="middle" font-size="${o.fontPx}">${esc(yLabel + yNote)}</text>`);
  if (plot.series.length > 1) {
    plot.series.forEach((s, i) => {
      const y = m.t + o.fontPx * (i + 1.2);
      const x = m.l + pw - o.fontPx * 8;
      parts.push(`<line x1="${x}" y1="${y}" x2="${x + o.fontPx * 1.5}" y2="${y}" stroke="${COLORS[i % COLORS.length]}" stroke-width="${o.lineWidth * 1.5}"/>`);
      parts.push(`<text x="${x + o.fontPx * 2}" y="${y + o.fontPx * 0.35}" font-size="${o.fontPx}">${esc(s.label ?? `series ${i + 1}`)}</text>`);
    });
  }
  return parts.join("\n");
}

export function initialView(plot: PlotSpec): View {
  const xe = dataExtent(plot.series.map((s) => s.xDisplay)) ?? [0, 1];
  const ye = dataExtent(plot.series.map((s) => s.yDisplay)) ?? [0, 1];
  return { x: xe, y: ye };
}

export default function ScatterPlot({ plot }: Props) {
  const width = 640;
  const height = 400;
  const [view, setView] = useState<View>(() => initialView(plot));
  const [showTable, setShowTable] = useState(false);
  const [showExport, setShowExport] = useState(false);
  const [exp, setExp] = useState({ wmm: 85, hmm: 60, fontPt: 8, linePt: 1, dpi: 300 });
  const drag = useRef<{ x: number; y: number; view: View } | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);

  const inner = useMemo(
    () => renderPlotSvg(plot, view, { width, height, fontPx: 12, lineWidth: 1.2, interactive: true }),
    [plot, view]
  );

  const onWheel = useCallback(
    (e: React.WheelEvent) => {
      e.preventDefault();
      const f = e.deltaY > 0 ? 1.15 : 1 / 1.15;
      const rect = svgRef.current?.getBoundingClientRect();
      if (!rect) return;
      const fx = (e.clientX - rect.left) / rect.width;
      const fy = 1 - (e.clientY - rect.top) / rect.height;
      setView((v) => {
        const cx = v.x[0] + (v.x[1] - v.x[0]) * fx;
        const cy = v.y[0] + (v.y[1] - v.y[0]) * fy;
        return {
          x: [cx - (cx - v.x[0]) * f, cx + (v.x[1] - cx) * f],
          y: [cy - (cy - v.y[0]) * f, cy + (v.y[1] - cy) * f],
        };
      });
    },
    []
  );
  const onMouseDown = (e: React.MouseEvent) => {
    drag.current = { x: e.clientX, y: e.clientY, view };
  };
  const onMouseMove = (e: React.MouseEvent) => {
    const d = drag.current;
    const rect = svgRef.current?.getBoundingClientRect();
    if (!d || !rect) return;
    const dx = ((e.clientX - d.x) / rect.width) * (d.view.x[1] - d.view.x[0]);
    const dy = ((e.clientY - d.y) / rect.height) * (d.view.y[1] - d.view.y[0]);
    setView({ x: [d.view.x[0] - dx, d.view.x[1] - dx], y: [d.view.y[0] + dy, d.view.y[1] + dy] });
  };
  const onMouseUp = () => (drag.current = null);

  const label = `${plot.type} plot${plot.title ? `: ${plot.title}` : ""}, ${plot.series.length} series`;

  return (
    <div className="plot">
      <div className="plot-toolbar">
        <button type="button" onClick={() => setView(initialView(plot))} aria-label="Reset zoom">Reset view</button>
        <button type="button" aria-pressed={showTable} onClick={() => setShowTable((s) => !s)}>Table</button>
        <button type="button" aria-expanded={showExport} onClick={() => setShowExport((s) => !s)}>Export…</button>
      </div>
      {showExport && (
        <form className="plot-export" onSubmit={(e) => e.preventDefault()}>
          <label>Width mm <input type="number" value={exp.wmm} onChange={(e) => setExp({ ...exp, wmm: +e.target.value })} /></label>
          <label>Height mm <input type="number" value={exp.hmm} onChange={(e) => setExp({ ...exp, hmm: +e.target.value })} /></label>
          <label>Font pt <input type="number" value={exp.fontPt} onChange={(e) => setExp({ ...exp, fontPt: +e.target.value })} /></label>
          <label>Line pt <input type="number" step="0.25" value={exp.linePt} onChange={(e) => setExp({ ...exp, linePt: +e.target.value })} /></label>
          <label>PNG DPI <input type="number" value={exp.dpi} onChange={(e) => setExp({ ...exp, dpi: +e.target.value })} /></label>
          <button type="button" onClick={() => exportSvg(plot, view, exp)}>Save SVG</button>
          <button type="button" onClick={() => exportPng(plot, view, exp)}>Download PNG</button>
          <button type="button" onClick={() => exportCsv(plot)}>Save CSV</button>
        </form>
      )}
      <svg
        ref={svgRef}
        role="img"
        aria-label={label}
        viewBox={`0 0 ${width} ${height}`}
        width={width}
        height={height}
        className="plot-svg"
        onWheel={onWheel}
        onMouseDown={onMouseDown}
        onMouseMove={onMouseMove}
        onMouseUp={onMouseUp}
        onMouseLeave={onMouseUp}
        dangerouslySetInnerHTML={{ __html: inner }}
      />
      {showTable && (
        <div className="plot-table">
          {plot.series.map((s, i) => (
            <table key={i}>
              <caption>{s.label ?? `series ${i + 1}`}</caption>
              <thead>
                <tr>
                  <th scope="col">#</th>
                  <th scope="col">{plot.xLabel ?? "x"}</th>
                  <th scope="col">{plot.yLabel ?? "y"}</th>
                </tr>
              </thead>
              <tbody>
                {s.x.map((xv, k) => (
                  <tr key={k}>
                    <td>{k}</td>
                    <td className="mono">{taggedToString(xv)}</td>
                    <td className="mono">{s.y[k] ? taggedToString(s.y[k]) : ""}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ))}
        </div>
      )}
    </div>
  );
}

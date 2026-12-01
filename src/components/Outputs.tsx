import { useEffect, useMemo, useRef, useState } from "react";
import katex from "katex";
import type { CellResult, Diagnostic, Output, TaggedValue } from "../types";
import { resultBadge, taggedToString } from "../values";
import ScatterPlot from "../plot/ScatterPlot";

export function Latex({ latex, fallback }: { latex: string; fallback: string }) {
  const html = useMemo(() => {
    try {
      return katex.renderToString(latex, { throwOnError: true, displayMode: true, output: "html" });
    } catch {
      return null;
    }
  }, [latex]);
  if (html === null) return <pre className="mono value-text">{fallback}</pre>;
  return <div className="katex-out" dangerouslySetInnerHTML={{ __html: html }} />;
}

/** Virtualised matrix viewer: only the visible window of rows/cols is rendered. */
export function MatrixInspector({ value }: { value: Extract<TaggedValue, { t: "matrix" }> }) {
  const ROW_H = 24;
  const COL_W = 140;
  const ref = useRef<HTMLDivElement>(null);
  const [scroll, setScroll] = useState({ top: 0, left: 0, w: 600, h: 300 });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const update = () => setScroll({ top: el.scrollTop, left: el.scrollLeft, w: el.clientWidth, h: el.clientHeight });
    update();
    el.addEventListener("scroll", update);
    return () => el.removeEventListener("scroll", update);
  }, []);
  const r0 = Math.max(0, Math.floor(scroll.top / ROW_H) - 2);
  const r1 = Math.min(value.rows, Math.ceil((scroll.top + scroll.h) / ROW_H) + 2);
  const c0 = Math.max(0, Math.floor(scroll.left / COL_W) - 1);
  const c1 = Math.min(value.cols, Math.ceil((scroll.left + scroll.w) / COL_W) + 1);
  const cells: JSX.Element[] = [];
  for (let r = r0; r < r1; r++)
    for (let c = c0; c < c1; c++) {
      const v = value.data[r * value.cols + c];
      cells.push(
        <div
          key={`${r}-${c}`}
          className="matrix-cell mono"
          role="cell"
          title={`[${r}, ${c}]`}
          style={{ top: r * ROW_H, left: c * COL_W, width: COL_W, height: ROW_H }}
        >
          {v ? taggedToString(v) : ""}
        </div>
      );
    }
  return (
    <div className="matrix-wrap">
      <div className="matrix-meta">
        Matrix {value.rows}×{value.cols} · showing rows {r0}–{Math.max(r0, r1 - 1)}, cols {c0}–{Math.max(c0, c1 - 1)}
      </div>
      <div ref={ref} className="matrix-scroll" role="table" aria-label={`Matrix ${value.rows} by ${value.cols}`} tabIndex={0}>
        <div style={{ position: "relative", width: value.cols * COL_W, height: value.rows * ROW_H }}>{cells}</div>
      </div>
    </div>
  );
}

function ValueOutput({ out, onInspect }: { out: Extract<Output, { kind: "value" }>; onInspect: (v: TaggedValue) => void }) {
  const copy = (s: string) => navigator.clipboard?.writeText(s);
  return (
    <div className="output-value">
      <div className="value-head">
        <span className="type-label">{out.typeLabel}</span>
        <button type="button" onClick={() => copy(out.text)} aria-label="Copy value as text">Copy text</button>
        <button type="button" onClick={() => copy(out.latex)} aria-label="Copy value as LaTeX">Copy LaTeX</button>
        <button type="button" onClick={() => onInspect(out.value)} aria-label="Open value inspector">Inspect</button>
      </div>
      {out.value.t === "matrix" && out.value.rows * out.value.cols > 64 ? (
        <MatrixInspector value={out.value} />
      ) : (
        <div className="value-click" onClick={() => onInspect(out.value)} role="button" tabIndex={0}
          onKeyDown={(e) => e.key === "Enter" && onInspect(out.value)}>
          <Latex latex={out.latex} fallback={out.text} />
        </div>
      )}
    </div>
  );
}

export function ErrorView({ error, source }: { error: Diagnostic; source: string }) {
  let excerpt: JSX.Element | null = null;
  if (error.span) {
    const { start, end } = error.span;
    const lineStart = source.lastIndexOf("\n", Math.max(0, start - 1)) + 1;
    let lineEnd = source.indexOf("\n", start);
    if (lineEnd < 0) lineEnd = source.length;
    const line = source.slice(lineStart, lineEnd);
    const col = start - lineStart;
    const len = Math.max(1, Math.min(end, lineEnd) - start);
    excerpt = (
      <pre className="mono error-excerpt" aria-label="Source excerpt at error">
        {line.slice(0, col)}<mark>{line.slice(col, col + len)}</mark>{line.slice(col + len)}
        {"\n"}{" ".repeat(col)}{"^".repeat(len)}
      </pre>
    );
  }
  return (
    <div className={`output-error kind-${error.kind}`} role="alert">
      <div className="error-msg"><strong>{error.kind}:</strong> {error.message}</div>
      {excerpt}
      {error.hint && <div className="error-hint">Hint: {error.hint}</div>}
    </div>
  );
}

export default function Outputs({ result, source, stale, onInspect }: { result: CellResult; source: string; stale: boolean; onInspect: (v: TaggedValue) => void }) {
  return (
    <div className={`outputs ${stale ? "stale" : ""}`}>
      <div className="result-badge">
        {stale && <span className="badge badge-stale">stale</span>}
        <span className="badge">{resultBadge(result)}</span>
      </div>
      {result.outputs.map((o, i) => {
        if (o.kind === "text") return <pre key={i} className="mono output-text">{o.text}</pre>;
        if (o.kind === "plot") return <ScatterPlot key={i} plot={o.plot} />;
        return <ValueOutput key={i} out={o} onInspect={onInspect} />;
      })}
      {result.error && <ErrorView error={result.error} source={source} />}
    </div>
  );
}

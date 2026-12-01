// Types mirror docs/ipc-contract.md (v1). Keep in sync with the Rust kernel.

export type Mode = "exact" | "arbitrary" | "fast";

export interface EvalSettings {
  mode: Mode;
  precision: number;
  displayDigits: number;
}

export interface Span {
  start: number;
  end: number;
}

export interface Diagnostic {
  kind: "parse" | "eval" | "domain" | "limit" | "cancelled" | "unsupported";
  message: string;
  span?: Span;
  hint?: string;
}

export type TaggedValue =
  | { t: "int"; v: string }
  | { t: "rational"; num: string; den: string }
  | { t: "complex_exact"; re: TaggedValue; im: TaggedValue }
  | { t: "bigfloat"; v: string; prec: number }
  | { t: "bigcomplex"; re: string; im: string; prec: number }
  | { t: "f64"; v: string }
  | { t: "c64"; re: string; im: string }
  | { t: "bool"; v: boolean }
  | { t: "str"; v: string }
  | { t: "symbolic"; expr: string }
  | { t: "list"; items: TaggedValue[] }
  | { t: "matrix"; rows: number; cols: number; data: TaggedValue[] }
  | { t: "record"; fields: [string, TaggedValue][] }
  | { t: "null" };

export interface PlotSeries {
  label?: string;
  x: TaggedValue[];
  y: TaggedValue[];
  xDisplay: (number | null)[];
  yDisplay: (number | null)[];
}

export interface PlotSpec {
  type: "scatter" | "line";
  title?: string;
  xLabel?: string;
  yLabel?: string;
  yOffset?: string;
  series: PlotSeries[];
}

export type Output =
  | { kind: "value"; text: string; latex: string; typeLabel: string; value: TaggedValue }
  | { kind: "plot"; plot: PlotSpec }
  | { kind: "text"; text: string };

export interface CellResult {
  ok: boolean;
  jobId: string;
  outputs: Output[];
  error?: Diagnostic;
  mode: Mode;
  precision: number;
  elapsedMs: number;
}

export interface Cell {
  id: string;
  kind: "code" | "markdown";
  source: string;
  settings?: Partial<EvalSettings>;
  outputs?: CellResult | null;
  stale?: boolean;
}

export interface Notebook {
  format: "eigenform-notebook";
  version: 1;
  id: string;
  title: string;
  settings: EvalSettings;
  engine?: { name: string; version: string };
  cells: Cell[];
}

export interface OperationRow {
  name: string;
  signature: string;
  description: string;
  modes: Mode[];
  dense: boolean;
  sparse: boolean;
  example: string;
}

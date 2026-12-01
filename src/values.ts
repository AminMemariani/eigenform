import type { CellResult, Mode, TaggedValue } from "./types";

/** Human-readable canonical string for a tagged value (full precision, no rounding). */
export function taggedToString(v: TaggedValue): string {
  switch (v.t) {
    case "int":
    case "f64":
    case "bigfloat":
      return v.v;
    case "rational":
      return `${v.num}/${v.den}`;
    case "complex_exact":
      return `${taggedToString(v.re)} + ${taggedToString(v.im)}i`;
    case "bigcomplex":
    case "c64":
      return `${v.re} + ${v.im}i`;
    case "bool":
      return v.v ? "true" : "false";
    case "str":
      return v.v;
    case "symbolic":
      return v.expr;
    case "list":
      return `[${v.items.map(taggedToString).join(", ")}]`;
    case "matrix":
      return `matrix ${v.rows}×${v.cols}`;
    case "record":
      return `{${v.fields.map(([k, x]) => `${k}: ${taggedToString(x)}`).join(", ")}}`;
    case "null":
      return "null";
  }
}

export function modeBadge(mode: Mode, precision: number): string {
  if (mode === "exact") return "Exact";
  if (mode === "fast") return "binary64";
  return `BigFloat · ${precision} digits`;
}

export function resultBadge(r: CellResult): string {
  return `${modeBadge(r.mode, r.precision)} · ${Math.round(r.elapsedMs)} ms`;
}

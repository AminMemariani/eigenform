// Tick computation and polyline gap splitting for ScatterPlot.
// Stays stable for tiny ranges (e.g. ±1e-80) by working in exponent space and
// formatting ticks exponentially when far from unity.

export interface Tick {
  value: number;
  label: string;
}

export function niceStep(range: number, targetCount: number): number {
  if (!(range > 0) || !isFinite(range)) return 1;
  const rough = range / Math.max(1, targetCount);
  const exp = Math.floor(Math.log10(rough));
  const base = Math.pow(10, exp);
  const frac = rough / base;
  let nice: number;
  if (frac <= 1) nice = 1;
  else if (frac <= 2) nice = 2;
  else if (frac <= 5) nice = 5;
  else nice = 10;
  return nice * base;
}

export function formatTick(v: number, step: number): string {
  if (v === 0 || Math.abs(v) < step * 1e-6) return "0";
  const a = Math.abs(v);
  if (a < 1e-3 || a > 1e5) {
    // exponent-aware: enough digits so neighbouring ticks stay distinct
    const digits = Math.max(0, Math.ceil(Math.log10(a / step)));
    return v.toExponential(Math.min(12, digits));
  }
  const dec = Math.max(0, -Math.floor(Math.log10(step)));
  return v.toFixed(Math.min(12, dec));
}

export function computeTicks(min: number, max: number, targetCount = 5): Tick[] {
  if (!isFinite(min) || !isFinite(max)) return [];
  if (min === max) {
    const pad = min === 0 ? 1 : Math.abs(min) * 0.5;
    min -= pad;
    max += pad;
  }
  if (min > max) [min, max] = [max, min];
  const step = niceStep(max - min, targetCount);
  const first = Math.ceil(min / step - 1e-9);
  const last = Math.floor(max / step + 1e-9);
  const ticks: Tick[] = [];
  for (let i = first; i <= last && ticks.length < 50; i++) {
    const value = i * step;
    ticks.push({ value, label: formatTick(value, step) });
  }
  return ticks;
}

/** Splits parallel display arrays into contiguous runs; a null in either axis breaks the run. */
export function splitSegments(
  xs: (number | null)[],
  ys: (number | null)[]
): Array<Array<[number, number]>> {
  const segments: Array<Array<[number, number]>> = [];
  let current: Array<[number, number]> = [];
  const n = Math.min(xs.length, ys.length);
  for (let i = 0; i < n; i++) {
    const x = xs[i];
    const y = ys[i];
    if (x === null || y === null || !isFinite(x) || !isFinite(y)) {
      if (current.length) segments.push(current);
      current = [];
    } else {
      current.push([x, y]);
    }
  }
  if (current.length) segments.push(current);
  return segments;
}

export function dataExtent(values: (number | null)[][]): [number, number] | null {
  let lo = Infinity;
  let hi = -Infinity;
  for (const arr of values)
    for (const v of arr) {
      if (v === null || !isFinite(v)) continue;
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
  if (lo === Infinity) return null;
  if (lo === hi) {
    const pad = lo === 0 ? 1 : Math.abs(lo) * 0.1;
    return [lo - pad, hi + pad];
  }
  const pad = (hi - lo) * 0.05;
  return [lo - pad, hi + pad];
}

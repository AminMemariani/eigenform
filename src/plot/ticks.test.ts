import { describe, expect, it } from "vitest";
import { computeTicks, splitSegments } from "./ticks";

describe("computeTicks", () => {
  it("produces distinct, ordered ticks for a ±1e-80 range", () => {
    const ticks = computeTicks(-1e-80, 1e-80, 5);
    expect(ticks.length).toBeGreaterThanOrEqual(3);
    for (let i = 1; i < ticks.length; i++) {
      expect(ticks[i].value).toBeGreaterThan(ticks[i - 1].value);
      expect(ticks[i].label).not.toBe(ticks[i - 1].label);
    }
    expect(ticks.some((t) => t.label === "0")).toBe(true);
    expect(ticks[ticks.length - 1].label).toMatch(/e-8[01]$/);
  });

  it("uses plain decimals for ordinary ranges and exponential for large ones", () => {
    const plain = computeTicks(0, 10, 5).map((t) => t.label);
    expect(plain).toEqual(["0", "2", "4", "6", "8", "10"]);
    const big = computeTicks(0, 1e7, 5).map((t) => t.label);
    expect(big[1]).toMatch(/e\+6$/);
  });

  it("handles degenerate min === max", () => {
    const ticks = computeTicks(3, 3);
    expect(ticks.length).toBeGreaterThan(1);
  });
});

describe("splitSegments", () => {
  it("breaks the polyline at nulls in either axis and never connects across", () => {
    const segs = splitSegments([0, 1, 2, 3, 4, 5], [0, 1, null, 3, 4, null]);
    expect(segs).toEqual([
      [
        [0, 0],
        [1, 1],
      ],
      [
        [3, 3],
        [4, 4],
      ],
    ]);
    const segs2 = splitSegments([0, null, 2], [0, 1, 2]);
    expect(segs2).toEqual([[[0, 0]], [[2, 2]]]);
  });
});

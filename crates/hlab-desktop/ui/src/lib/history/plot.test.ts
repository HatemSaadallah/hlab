import { describe, expect, it } from "vitest";
import type { MetricChart } from "$lib/ipc/bindings";
import { plotShape, sameData } from "./plot";

function chart(x: number[], loss: (number | null)[], labels = ["loss"]): MetricChart {
  return {
    id: "train/loss",
    group: "Training",
    title: "loss",
    xLabel: "step",
    x,
    lines: labels.map((label) => ({ label, values: loss })),
  };
}

describe("plotShape", () => {
  it("stays the same when only the numbers grow", () => {
    expect(plotShape(chart([1, 2], [3, 2]))).toBe(plotShape(chart([1, 2, 3], [3, 2, 1])));
  });

  it("changes when the lines change", () => {
    expect(plotShape(chart([1, 2], [3, 2]))).not.toBe(plotShape(chart([1, 2], [3, 2], ["l1", "l2"])));
  });

  it("changes when there are too many samples to draw as dots", () => {
    const many = Array.from({ length: 30 }, (_, index) => index);
    expect(plotShape(chart([1, 2], [3, 2]))).not.toBe(plotShape(chart(many, many)));
  });
});

describe("sameData", () => {
  it("tells a fetch with the same numbers from one with a new sample", () => {
    expect(sameData(chart([1, 2], [3, null]), chart([1, 2], [3, null]))).toBe(true);
    expect(sameData(chart([1, 2], [3, 2]), chart([1, 2, 3], [3, 2, 1]))).toBe(false);
    expect(sameData(chart([1, 2], [3, 2]), chart([1, 2], [3, 1]))).toBe(false);
  });
});

import { expect, test } from "vitest";
import { ALL_MOVES, compareVolume } from "../src/volume/compare";
import { gpuInNode } from "./gpu-in-node";

const device = await gpuInNode();

test.skipIf(!device)("立体の電解液: GPUとRustの値が一致する", async () => {
  const r = await compareVolume(device!, { nx: 16, ny: 56, nz: 32 }, ALL_MOVES);
  console.log(`${r.steps}刻み、濃さの幅 ${r.spread.toFixed(4)}、いちばん大きな差 ${r.worst.toExponential(1)}`);
  expect(r.spread).toBeGreaterThan(0.01); // 均一なまま比べても意味がない
  expect(r.worst).toBeLessThan(1e-4);
  expect(r.socGap).toBeLessThan(1e-3);
});

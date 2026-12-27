// 立体の電解液の、GPU（*.wgsl）とRust（volume.rs）の答え合わせ。
// 充電、放電、置いておく、かき混ぜる、を続けて行い、最後に全マスの差を調べる。

import { expect, test } from "vitest";
import { ALL_MOVES, compareVolume } from "../src/volume/compare";
import { gpuInNode } from "./gpu-in-node";

const device = await gpuInNode();

test.skipIf(!device)("立体の電解液: GPUとRustの値が一致する", async () => {
  const r = await compareVolume(device!, { nx: 16, ny: 56, nz: 32 }, ALL_MOVES);
  console.log(`${r.steps}刻み、濃さの幅 ${r.spread.toFixed(4)}、いちばん大きな差 ${r.worst.toExponential(1)}`);
  expect(r.spread).toBeGreaterThan(0.01); // 均一なまま比べても意味がない
  // 比重の差は0.0001まで。濃さの幅（0.01以上）と比べて100分の1以下
  expect(r.worst).toBeLessThan(1e-4);
  // GPUに残っている硫酸から求めた残量と、電流から数えた残量のずれ
  expect(r.socGap).toBeLessThan(1e-3);
});

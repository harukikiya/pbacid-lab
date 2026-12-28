// 残量の推定くらべの、GPU（estimate/*.wgsl）とRust（estimate/）の答え合わせ。
// 3つの使い方で2週間走らせ、日ごと、推定ごとのいちばんの外れを1台ずつ比べる。

import { expect, test } from "vitest";
import { compareRace } from "../src/estimate/compare";
import { gpuInNode } from "./gpu-in-node";

const device = await gpuInNode();

test.skipIf(!device)("残量の推定くらべ: GPUとRustの外れが一致する", async () => {
  const r = await compareRace(device!, 32);
  console.log(`${r.values}個のうち、0.1ポイントより違ったのは${r.different}個、違いの平均は${(r.mean * 100).toExponential(1)}ポイント`);
  expect(r.spread).toBeGreaterThan(0.2); // どれも同じ外れでは比べる意味がない
  // 「3mVより小さければ」のような分かれ道で、丸めの違いから別の道へ進む電池がまれにある
  expect(r.different / r.values).toBeLessThan(0.001);
  expect(r.mean).toBeLessThan(2e-5); // 平均で0.002ポイント
});

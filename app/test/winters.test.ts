// 「何年目の冬か」の、GPU（winters.wgsl）とRust（fleet/winters.rs）の答え合わせ。
// 16,384台を3通りの暮らし方で10年ぶん計算し、何日目に始動できなくなるかを1台ずつ比べる。

import { expect, test } from "vitest";
import { compareWinters } from "../src/winters/compare";
import { gpuInNode } from "./gpu-in-node";

const device = await gpuInNode();

test.skipIf(!device)("何年目の冬か: GPUとRustの日数が一致する", async () => {
  const r = await compareWinters(device!, 128);
  console.log(`${r.batteries}台のうち、日数が違ったのは${r.different}台、年まで違ったのは${r.yearChanged}台`);
  expect(r.daysSeen).toBeGreaterThan(200); // どれも同じ日数では比べる意味がない
  // 10年ぶんの丸めの違いで、目安ちょうどの電池がとなりの日へずれることがある
  expect(r.different / r.batteries).toBeLessThan(0.005);
  expect(r.yearChanged / r.batteries).toBeLessThan(0.0005);
});

import { expect, test } from "vitest";
import { compareFleet } from "../src/fleet/compare";
import { gpuInNode } from "./gpu-in-node";

const device = await gpuInNode();
const map = { size: 256, coldC: -30, hotC: 40, lowSoc: 0.2, highSoc: 1 };

test.skipIf(!device)("電池の大群: GPUとRustの日数が一致する", async () => {
  const r = await compareFleet(device!, map);
  console.log(`${r.batteries}台のうち、日数が違ったのは${r.different}台、違いは最大${r.widest}日`);
  expect(r.daysSeen).toBeGreaterThan(20); // どれも同じ日数では比べる意味がない
  // 合否の目安ちょうどの電池は、32ビットの丸めでとなりの日にずれることがある
  expect(r.different / r.batteries).toBeLessThan(0.001);
});

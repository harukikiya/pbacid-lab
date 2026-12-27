// 電池の大群をGPUとRustで計算し、結果の日数を1台ずつ比べる。
//
// 同じ式を2つの言語で書いているので、写し間違いや直し忘れが起きる。それを見つけるための
// 答え合わせ。係数は両方ともRustから来るので、ここで見つかるのは式と並びの間違い。
// テスト（test/fleet.test.ts）と、画面の「この端末で確かめる」の両方から使う。

import { Core, type Habit, type MapRange } from "../core";
import { FleetGpu } from "./engine";

/** ひととおりの使い方: 置きっぱなし、平日だけ短く、週末に長く。 */
export const HABITS: Habit[] = [
  { darkA: 0.03, crankA: 150, driveMin: 0, daysPerWeek: 0 },
  { darkA: 0.03, crankA: 150, driveMin: 10, daysPerWeek: 5 },
  { darkA: 0.05, crankA: 200, driveMin: 40, daysPerWeek: 2 },
];

/** 何台を比べ、何台の日数が違い、いちばん大きな違いは何日かを返す。 */
export async function compareFleet(device: GPUDevice, map: MapRange) {
  const core = await Core.create();
  core.newFleet(map);
  const gpu = await FleetGpu.create(device, map);
  // daysSeen は、結果に何通りの日数が出たか。全部が同じ答えなら比べても意味がないので数える
  const total = { batteries: 0, different: 0, widest: 0, daysSeen: 0 };
  for (const habit of HABITS) {
    core.setHabit(habit);
    await gpu.run(core);
    // a がGPU、b がRust。どちらも y·size + x の順に並んでいる
    const [a, b] = [await gpu.readFailDay(), core.runFleet()];
    total.batteries += a.length;
    total.daysSeen = Math.max(total.daysSeen, new Set(b).size);
    for (let i = 0; i < a.length; i++) {
      const gap = Math.abs(a[i] - b[i]);
      if (gap > 0) total.different++;
      total.widest = Math.max(total.widest, gap);
    }
  }
  gpu.destroy();
  return total;
}

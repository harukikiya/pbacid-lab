// 「何年目の冬か」の地図をGPUとRustで計算し、結果の日数を1台ずつ比べる。
// テスト（test/winters.test.ts）と、画面の「この端末で確かめる」の両方から使う。
//
// 完全な一致は求めない。10年ぶん足し続けるうちに、32ビットの丸めの違い（指数関数の最後の桁や、
// 掛け算と足し算をまとめて計算するかどうか）が積もり、目安ちょうどの電池が、となりの日へ移る。

import { Core, type Life } from "../core";
import { DAYS_PER_YEAR, DRIVE_MIN, WintersGpu } from "./engine";

/** ひととおりの暮らし方: ふつうの通勤、寒波と大きい始動電流、週末だけで劣化が遅い。 */
export const LIVES: Life[] = [
  { darkA: 0.03, crankA: 150, daysPerWeek: 5, snapC: 0, hardenDays: 90 },
  { darkA: 0.05, crankA: 220, daysPerWeek: 7, snapC: 10, hardenDays: 60 },
  { darkA: 0.01, crankA: 120, daysPerWeek: 2, snapC: 5, hardenDays: 180 },
];

/**
 * 何台を比べ、何台の日数が違ったか。`yearChanged` は、そのうち「何年目か」まで変わった台数、
 * `daysSeen` は、結果に何通りの日数が出たか（少なすぎると比べる意味がない）。
 */
export async function compareWinters(device: GPUDevice, size: number) {
  const core = await Core.create();
  core.newWinters(size, DRIVE_MIN.low, DRIVE_MIN.high);
  const gpu = await WintersGpu.create(device, size);
  const total = { batteries: 0, different: 0, yearChanged: 0, daysSeen: 0 };
  for (const life of LIVES) {
    core.setLife(life);
    await gpu.run(core);
    // a がGPU、b がRust。どちらも y·size + x の順に並んでいる
    const [a, b] = [await gpu.readFailDay(), core.runWinters()];
    total.batteries += a.length;
    total.daysSeen = Math.max(total.daysSeen, new Set(b).size);
    const year = (day: number) => Math.floor(day / DAYS_PER_YEAR);
    for (let i = 0; i < a.length; i++) {
      if (a[i] !== b[i]) total.different++;
      if (year(a[i]) !== year(b[i])) total.yearChanged++;
    }
  }
  gpu.destroy();
  return total;
}

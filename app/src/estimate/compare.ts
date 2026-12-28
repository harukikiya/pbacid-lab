// 推定くらべをGPUとRustで計算し、日ごとのいちばんの外れを1台ずつ比べる。
// テスト（test/estimate.test.ts）と、画面の「この端末で確かめる」の両方から使う。
//
// 完全な一致は求めない。途中に「3mVより小さければ」のような分かれ道があり、最後の桁の
// 違いで別の道へ進む電池が、まれに出る。そういう電池が少しだけなら、同じ式とみなす。

import { Core, RACE_USAGES } from "../core";
import { DAYS, METHODS, RaceGpu } from "./engine";

/** 比べる軸の組。7つのずれが、どれかで一度は軸になるようにする。 */
const AXES: [number, number][] = [[0, 1], [2, 4], [3, 5], [6, 0]];

/** 何個の値を比べ、いくつが0.1ポイントより違い、ふつうの違いはどれくらいかを返す。 */
export async function compareRace(device: GPUDevice, size: number, axes = AXES) {
  const core = await Core.create();
  core.newRace();
  // spread は、比べた値の幅。どれも同じ値なら比べても意味がないので調べておく
  const total = { values: 0, different: 0, mean: 0, spread: 0 };
  const gpu = await RaceGpu.create(device, size);
  for (let usage = 0; usage < RACE_USAGES; usage++) {
    core.setRaceUsage(usage);
    // 使い方ごとに全部の軸を試すと長いので、使い方を変えるたびに軸の組をずらしていく
    for (const [x, y] of axes.filter((_, i) => axes.length === 1 || i % RACE_USAGES === usage || i === usage + 1)) {
      core.setRaceAxes(size, x, y);
      await gpu.run(core, () => true);
      core.startRace();
      for (let day = 0; day < DAYS; day++) {
        // a がGPU、b がRust
        const [a, b] = [await gpu.readDay(day), core.raceDay(day)];
        for (let i = 0; i < size ** 2 * METHODS; i++) {
          const gap = Math.abs(a[i] - b[i]);
          total.values++;
          total.mean += gap;
          total.spread = Math.max(total.spread, Math.abs(b[i]));
          if (gap > 0.001) total.different++;
        }
      }
    }
  }
  gpu.destroy();
  total.mean /= total.values;
  return total;
}

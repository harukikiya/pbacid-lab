// 同じ条件をGPUとRustで進めて、いちばん大きな差を調べる。
// テスト（test/volume.test.ts）と、画面の「この端末で確かめる」の両方から使う。
//
// 完全な一致は求めない。32ビットの小数は、足す順番が違うだけで最後の桁が変わる。
// 数百刻みを重ねても差が小さいままなら、同じ式だとみなせる。

import { Core, type Shape } from "../core";
import { VolumeGpu } from "./engine";

/** 条件の1区間。電流 (A) は放電が正、充電が負。 */
export type Leg = { hours: number; currentA: number; mixing: boolean };

/** ひととおりの動きを通る条件: 充電、放電、置いておく、かき混ぜる。 */
export const ALL_MOVES: Leg[] = [
  { hours: 1, currentA: -8, mixing: false },
  { hours: 1, currentA: 15, mixing: false },
  { hours: 1, currentA: 0, mixing: false },
  { hours: 0.2, currentA: 0, mixing: true },
];

/** 比重の差のいちばん大きい所と、GPU側に残っている硫酸から求めた残量のずれを返す。 */
export async function compareVolume(device: GPUDevice, shape: Shape, legs: Leg[]) {
  const core = await Core.create();
  const gpu = await VolumeGpu.create(device, shape);
  let soc = 0.6;
  core.newVolume(shape, soc, 0.5);
  core.paint(0, 0.8, 0.3, 0.2, false); // 働かない所も1つ入れる
  // はじめの状態はRustで作り、同じものをGPUへ送る
  gpu.setAcid(core.acid());
  gpu.setPlate(core.plate());

  let steps = 0;
  for (const { hours, currentA, mixing } of legs) {
    const rates = core.rates(mixing);
    for (let left = Math.round((hours * 3600) / rates.dt); left > 0; ) {
      // 20刻みずつ進める。残量の変化は区切りごとに求め、そのあいだの硫酸は等分する
      // （画面を動かす simulation.ts の run と同じ手順）
      const count = Math.min(left, 20);
      const next = core.nextSoc(soc, currentA, rates.dt * count);
      const supply = core.supply(next - soc) / count;
      const encoder = device.createCommandEncoder();
      gpu.advance(encoder, count, supply, rates, core.meanAcid(next));
      device.queue.submit([encoder.finish()]);
      core.step(count, supply, mixing);
      soc = next;
      left -= count;
      steps += count;
    }
  }
  // a がGPU、b がRust。どちらも同じ並びの「比重 − 1」
  const [a, b] = [await gpu.readAcid(), core.acid()];
  const layers = await gpu.readLayers();
  gpu.destroy();
  // worst: いちばん大きな差。spread: 濃さの幅（均一なまま比べていないかの確認用）
  const worst = a.reduce((max, v, i) => Math.max(max, Math.abs(v - b[i])), 0);
  const spread = b.reduce((m, v) => Math.max(m, v), 0) - b.reduce((m, v) => Math.min(m, v), 1);
  // 高さごとの平均（4つおきの先頭）をさらに平均すると、全体の平均になる。measure の確認も兼ねる
  const mean = layers.filter((_, i) => i % 4 === 0).reduce((s, v) => s + v, 0) / shape.ny;
  return { worst, spread, steps, socGap: Math.abs(core.socOf(mean) - soc) };
}

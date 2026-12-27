// 同じ条件をGPUとRustで進めて、いちばん大きな差を調べる。
// テスト（test/volume.test.ts）と、画面の「この端末で確かめる」の両方から使う。

import { Core, type Shape } from "../core";
import { VolumeGpu } from "./engine";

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
  gpu.setAcid(core.acid());
  gpu.setPlate(core.plate());

  let steps = 0;
  for (const { hours, currentA, mixing } of legs) {
    const rates = core.rates(mixing);
    for (let left = Math.round((hours * 3600) / rates.dt); left > 0; ) {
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
  const [a, b] = [await gpu.readAcid(), core.acid()];
  const layers = await gpu.readLayers();
  gpu.destroy();
  const worst = a.reduce((max, v, i) => Math.max(max, Math.abs(v - b[i])), 0);
  const spread = b.reduce((m, v) => Math.max(m, v), 0) - b.reduce((m, v) => Math.min(m, v), 1);
  const mean = layers.filter((_, i) => i % 4 === 0).reduce((s, v) => s + v, 0) / shape.ny;
  return { worst, spread, steps, socGap: Math.abs(core.socOf(mean) - soc) };
}

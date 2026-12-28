// 推定くらべをGPUで計算する。計算の中身は race.wgsl と、同じフォルダーの .wgsl。
//
// 手順は大群（../fleet/engine.ts）と同じ。違いは、2週間を1日ずつ14回に分けて頼むこと。
// 途中の状態（racers）はGPUに置いたままなので、CPUから送るのは毎回16バイトで済む。

import type { Core } from "../core";
import { compile, readBack, storage, uniform } from "../gpu";
import belief from "./belief.wgsl?raw";
import coulomb from "./coulomb.wgsl?raw";
import kalman from "./kalman.wgsl?raw";
import observer from "./observer.wgsl?raw";
import race from "./race.wgsl?raw";
import restOcv from "./rest_ocv.wgsl?raw";
import truth from "./truth.wgsl?raw";

/** 計算する日数。Rustの usage.rs の DAYS と同じ。 */
export const DAYS = 14;
/** 競わせる推定の数。1台の結果は、この数の小数が並んだもの。 */
export const METHODS = 4;

/** race.wgsl の Racer が、4バイトの値でいくつぶんか。 */
const RACER = 19;

export class RaceGpu {
  /** 日ごと、電池ごとの、4つの推定のいちばんの外れ。描画もここを直接読む。 */
  readonly worst: GPUBuffer;
  private readonly racers: GPUBuffer;
  private readonly turn: GPUBuffer;

  /** .wgsl をつなげて翻訳する。区切りの改行は、ファイルの最後に改行がなくても困らないように。 */
  static async create(device: GPUDevice, size: number) {
    const module = await compile(
      device, [truth, belief, coulomb, restOcv, observer, kalman, race].join("\n"),
    );
    const pipeline = await device.createComputePipelineAsync({
      layout: "auto",
      compute: { module, entryPoint: "race" },
    });
    return new RaceGpu(device, size, pipeline);
  }

  private constructor(
    private readonly device: GPUDevice,
    readonly size: number,
    private readonly pipeline: GPUComputePipeline,
  ) {
    this.racers = storage(device, size ** 2 * RACER);
    this.worst = storage(device, size ** 2 * METHODS * DAYS);
    this.turn = uniform(device, 4);
  }

  /**
   * いまの条件で最初の日から計算する。1日終わるごとに `onDay` を呼ぶ。
   *
   * `onDay` が false を返したら、そこでやめる。計算の途中で条件が変わったときに、
   * 古い条件の残りを計算しないで済む。最後まで計算したら true を返す。
   */
  async run(core: Core, onDay: (day: number) => boolean): Promise<boolean> {
    // 刻みの列は使い方によって長さが違うので、毎回そのまま送る（多くて約800KB）
    const days = core.raceDays().slice();
    const moments = this.upload(core.raceMoments());
    const rules = this.upload(core.raceRules());
    const bindGroup = this.device.createBindGroup({
      layout: this.pipeline.getBindGroupLayout(0),
      entries: [rules, moments, this.racers, this.worst, this.turn]
        .map((buffer, binding) => ({ binding, resource: { buffer } })),
    });

    let finished = true;
    for (let day = 0; day < DAYS; day++) {
      this.device.queue.writeBuffer(this.turn, 0, new Uint32Array([this.size, day, days[day], days[day + 1]]));
      const encoder = this.device.createCommandEncoder();
      const pass = encoder.beginComputePass();
      pass.setPipeline(this.pipeline);
      pass.setBindGroup(0, bindGroup);
      pass.dispatchWorkgroups(Math.ceil(this.size / 8), Math.ceil(this.size / 8));
      pass.end();
      this.device.queue.submit([encoder.finish()]);
      // 1日ずつ終わりを待つ。まとめて頼むより少し遅いが、途中でやめられて、進むようすも描ける
      await this.device.queue.onSubmittedWorkDone();
      if (!onDay(day)) { finished = false; break; }
    }
    moments.destroy();
    rules.destroy();
    return finished;
  }

  /** 配列と同じ大きさのバッファを作って送る。 */
  private upload(data: Float32Array<ArrayBuffer>) {
    const buffer = storage(this.device, data.length);
    this.device.queue.writeBuffer(buffer, 0, data);
    return buffer;
  }

  /** `day` 日目の結果をCPUへ写す。1台につき、推定ごとの4つずつ。 */
  async readDay(day: number) {
    const bytes = this.size ** 2 * METHODS * 4;
    return new Float32Array(await readBack(this.device, this.worst, bytes, day * bytes));
  }

  /** GPUのメモリをすぐに返す。 */
  destroy() { for (const b of [this.racers, this.worst, this.turn]) b.destroy(); }
}

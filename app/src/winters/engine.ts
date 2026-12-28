// 「何年目の冬か」の地図をGPUで計算する。計算の中身は winters.wgsl。
//
// 手順は大群（../fleet/engine.ts）と同じ。違いは、10年を1年ずつ10回に分けて頼むこと。
// 途中の状態はGPUに置いたままなので、2回目からCPUが送るのは「何年目か」の4バイトだけ。

import type { Core } from "../core";
import { compile, readBack, storage, uniform } from "../gpu";
import code from "./winters.wgsl?raw";

/** 計算する年数。winters.rs の YEARS と同じ。 */
export const YEARS = 10;
/** 1年の日数。52週 × 7日。 */
export const DAYS_PER_YEAR = 364;
/** 計算する日数。結果がこの値なら「10年もった」。 */
export const DAYS = YEARS * DAYS_PER_YEAR;
/** 地図の下端と上端の、片道の走行（分）。 */
export const DRIVE_MIN = { low: 0, high: 60 };

export class WintersGpu {
  /** 電池ごとの、何日目に始動できなくなるか。描画もここを直接読む。 */
  readonly failDay: GPUBuffer;
  private readonly settings: GPUBuffer;
  private readonly weeks: GPUBuffer;
  private readonly plates: GPUBuffer;
  private readonly bindGroup: GPUBindGroup;

  static async create(device: GPUDevice, size: number) {
    const module = await compile(device, code);
    const pipeline = await device.createComputePipelineAsync({
      layout: "auto",
      compute: { module, entryPoint: "one_year" },
    });
    return new WintersGpu(device, size, pipeline);
  }

  private constructor(
    private readonly device: GPUDevice,
    readonly size: number,
    private readonly pipeline: GPUComputePipeline,
  ) {
    this.settings = uniform(device, 10);          // 小数8つ + 整数2つ
    this.weeks = storage(device, 52 * size * 8);  // 週 × 場所 × 小数8つ（512列で約850KB）
    this.plates = storage(device, size ** 2 * 2); // 1台につき、充電された分と硬くなった分
    this.failDay = storage(device, size ** 2);
    const buffers = [this.settings, this.weeks, this.plates, this.failDay];
    this.bindGroup = device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries: buffers.map((buffer, binding) => ({ binding, resource: { buffer } })),
    });
  }

  /** いまの暮らし方（core.setLife）で、全部の電池を新品から10年ぶん計算する。 */
  async run(core: Core) {
    const { queue } = this.device;
    // 小数と整数がまざった40バイト。書き方の説明は ../fleet/engine.ts の run にある
    const settings = new ArrayBuffer(40);
    new Float32Array(settings, 0, 8).set([
      ...core.wintersCommon(), DRIVE_MIN.low / 60, DRIVE_MIN.high / 60,
    ]);
    new Uint32Array(settings, 32, 2).set([this.size, 0]);
    queue.writeBuffer(this.settings, 0, settings);
    queue.writeBuffer(this.weeks, 0, core.wintersWeeks());

    for (let year = 0; year < YEARS; year++) {
      // 書きかえるのは36バイト目からの「何年目か」だけ。writeBuffer と submit は頼んだ順に
      // 片づくので、前の年の計算が終わる前に上書きしてしまう心配はない
      queue.writeBuffer(this.settings, 36, new Uint32Array([year]));
      const encoder = this.device.createCommandEncoder();
      const pass = encoder.beginComputePass();
      pass.setPipeline(this.pipeline);
      pass.setBindGroup(0, this.bindGroup);
      pass.dispatchWorkgroups(Math.ceil(this.size / 8), Math.ceil(this.size / 8));
      pass.end();
      queue.submit([encoder.finish()]);
    }
    await queue.onSubmittedWorkDone();
  }

  /** CPUで計算した結果を、描くために送る。 */
  setFailDay(days: Uint32Array<ArrayBuffer>) { this.device.queue.writeBuffer(this.failDay, 0, days); }

  /** 全部の結果。CPU版との照合にだけ使う。 */
  async readFailDay() { return new Uint32Array(await readBack(this.device, this.failDay)); }

  /** GPUのメモリをすぐに返す。 */
  destroy() { for (const b of [this.settings, this.weeks, this.plates, this.failDay]) b.destroy(); }
}

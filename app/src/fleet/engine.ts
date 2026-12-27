// 電池の大群をGPUで計算する。計算の中身は fleet.wgsl。

import type { Core, MapRange } from "../core";
import { compile, readBack, storage, uniform } from "../gpu";
import code from "./fleet.wgsl?raw";

/** 計算する日数。fleet.rs の DAYS と同じ。 */
export const DAYS = 365;

export class FleetGpu {
  /** 電池ごとの、何日目に始動できなくなるか。描画もここを直接読む。 */
  readonly failDay: GPUBuffer;
  private readonly common: GPUBuffer;
  private readonly climates: GPUBuffer;
  private readonly bindGroup: GPUBindGroup;

  static async create(device: GPUDevice, map: MapRange) {
    const module = await compile(device, code);
    const pipeline = await device.createComputePipelineAsync({
      layout: "auto",
      compute: { module, entryPoint: "live" },
    });
    return new FleetGpu(device, map, pipeline);
  }

  private constructor(
    private readonly device: GPUDevice,
    private readonly map: MapRange,
    private readonly pipeline: GPUComputePipeline,
  ) {
    this.common = uniform(device, 11);
    this.climates = storage(device, map.size * 5);
    this.failDay = storage(device, map.size ** 2);
    const buffers = [this.common, this.climates, this.failDay];
    this.bindGroup = device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries: buffers.map((buffer, binding) => ({ binding, resource: { buffer } })),
    });
  }

  /** いまの使い方（core.setHabit）で全部の電池を計算し、終わるまで待つ。 */
  async run(core: Core) {
    const { size, lowSoc, highSoc } = this.map;
    const common = new ArrayBuffer(44);
    new Float32Array(common, 0, 9).set([...core.fleetCommon(), lowSoc, highSoc]);
    new Uint32Array(common, 36, 2).set([size, DAYS]);
    this.device.queue.writeBuffer(this.common, 0, common);
    this.device.queue.writeBuffer(this.climates, 0, core.fleetClimates());

    const encoder = this.device.createCommandEncoder();
    const pass = encoder.beginComputePass();
    pass.setPipeline(this.pipeline);
    pass.setBindGroup(0, this.bindGroup);
    pass.dispatchWorkgroups(Math.ceil(size / 8), Math.ceil(size / 8));
    pass.end();
    this.device.queue.submit([encoder.finish()]);
    await this.device.queue.onSubmittedWorkDone();
  }

  /** CPUで計算した結果を、描くために送る。 */
  setFailDay(days: Uint32Array<ArrayBuffer>) { this.device.queue.writeBuffer(this.failDay, 0, days); }

  /** 全部の結果。CPU版との照合にだけ使う。 */
  async readFailDay() { return new Uint32Array(await readBack(this.device, this.failDay)); }

  destroy() {
    for (const b of [this.common, this.climates, this.failDay]) b.destroy();
  }
}

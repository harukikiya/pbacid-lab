// 電池の大群をGPUで計算する。計算の中身は fleet.wgsl。
//
// GPUを動かす手順は、どの計算でも同じ。
//
//   1回だけ:  .wgsl を読み込む → パイプラインを作る → バッファを用意する → つなぐ（bindGroup）
//   毎回:     設定値を送る → 命令を書きためる → submit で渡す → 終わるのを待つ
//
// 上の「1回だけ」が create とコンストラクター、「毎回」が run にあたる。

import type { Core, MapRange } from "../core";
import { compile, readBack, storage, uniform } from "../gpu";
// `?raw` を付けると、ファイルの中身をそのまま文字列として読み込む
import code from "./fleet.wgsl?raw";

/** 計算する日数。fleet.rs の DAYS と同じ。 */
export const DAYS = 365;

export class FleetGpu {
  /** 電池ごとの、何日目に始動できなくなるか。描画もここを直接読む。 */
  readonly failDay: GPUBuffer;
  /** 全部で共通の値（fleet.wgsl の Common）。 */
  private readonly common: GPUBuffer;
  /** 気温ごとの値（fleet.wgsl の Climate が、地図の列の数だけ並ぶ）。 */
  private readonly climates: GPUBuffer;
  private readonly bindGroup: GPUBindGroup;

  /** .wgsl の翻訳を待ってから作る。Async の付いた作り方だと、翻訳のあいだも画面が固まらない。 */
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
    // 引数の前の private readonly は、同じ名前の項目を作って代入するところまでを兼ねる書き方。
    // 数はどれも「4バイトの値がいくつか」。Common は 小数7 + 小数2 + 整数2 = 11
    this.common = uniform(device, 11);
    this.climates = storage(device, map.size * 5);
    this.failDay = storage(device, map.size ** 2);
    // .wgsl の @binding(0)、(1)、(2) の順に並べ、並び順をそのまま番号に使う
    const buffers = [this.common, this.climates, this.failDay];
    this.bindGroup = device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries: buffers.map((buffer, binding) => ({ binding, resource: { buffer } })),
    });
  }

  /**
   * いまの使い方（core.setHabit）で全部の電池を計算し、終わるまで待つ。
   *
   * 送るのは設定値と、気温ごとの係数だけ（512×512台でも約10KB）。結果の日数はGPUに置いたまま、
   * 描画がじかに読む。CPUとGPUのあいだの引っ越しは遅いので、量を減らすのが速さのこつ。
   */
  async run(core: Core) {
    const { size, lowSoc, highSoc } = this.map;
    // 小数と整数がまざった構造体は、同じ44バイトに2つの窓を開けて書く。
    //   0〜35バイト   小数9つ: Rustの Common の7つ、low_soc、high_soc
    //   36〜43バイト  整数2つ: size、days
    // 小数として書いた512と、整数として書いた512は、ビットの並びが違う。
    // .wgsl で u32 と宣言した所には、かならず整数の窓から書く
    const common = new ArrayBuffer(44);
    new Float32Array(common, 0, 9).set([...core.fleetCommon(), lowSoc, highSoc]);
    new Uint32Array(common, 36, 2).set([size, DAYS]);
    // writeBuffer は、呼んだ時点の中身を写し取ってから送る。だからWASMのメモリを
    // のぞく窓（fleetClimates）を渡しても、後で書きかわる心配はない
    this.device.queue.writeBuffer(this.common, 0, common);
    this.device.queue.writeBuffer(this.climates, 0, core.fleetClimates());

    // ここから submit の手前までは「書きためる」だけで、まだ何も動いていない
    const encoder = this.device.createCommandEncoder();
    const pass = encoder.beginComputePass();
    pass.setPipeline(this.pipeline);
    pass.setBindGroup(0, this.bindGroup);
    // 渡すのは人数ではなく組の数。1組が 8×8 人なので、8で割って切り上げる
    pass.dispatchWorkgroups(Math.ceil(size / 8), Math.ceil(size / 8));
    pass.end();
    this.device.queue.submit([encoder.finish()]); // ここで初めてGPUが動く
    // 頼んだらすぐ次の行へ進むので、時間を測るために終わりの知らせを待つ
    await this.device.queue.onSubmittedWorkDone();
  }

  /** CPUで計算した結果を、描くために送る。計算をどちらでしても、描くのは同じ仕組みになる。 */
  setFailDay(days: Uint32Array<ArrayBuffer>) { this.device.queue.writeBuffer(this.failDay, 0, days); }

  /** 全部の結果。CPU版との照合にだけ使う。 */
  async readFailDay() { return new Uint32Array(await readBack(this.device, this.failDay)); }

  /** GPUのメモリをすぐに返す。JavaScriptの片づけを待つと、大きなバッファがしばらく残る。 */
  destroy() {
    for (const b of [this.common, this.climates, this.failDay]) b.destroy();
  }
}

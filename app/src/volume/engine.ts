// 立体の電解液をGPUで進める。計算の中身は .wgsl、ここは「どの順に動かすか」だけ。
//
// 基本の手順は ../fleet/engine.ts と同じ。違いは3つ。
//
//   1. 関数が10個あり、順番に動かす（下の STEP）。
//   2. どの関数にも同じバッファをつなぐので、つなぎ方を1つだけ手で決めて使い回す。
//   3. 命令を書きためるノート（encoder）を外からもらう。計算と描画を1回の submit に
//      まとめ、結果を写さずにそのまま描くため。

import type { Rates, Shape } from "../core";
import { compile, readBack, storage, uniform } from "../gpu";
import diffuse from "./diffuse.wgsl?raw";
import flow from "./flow.wgsl?raw";
import grid from "./grid.wgsl?raw";
import react from "./react.wgsl?raw";
import show from "./show.wgsl?raw";
import swirl from "./swirl.wgsl?raw";

/**
 * 1刻みで動かす関数と、その順番。Rustの `Volume::step` と同じ。
 * Rustの1つの関数を、GPUでは「前の人たちが全部終わるのを待つ所」で分けている。
 *
 *   Rust       GPU
 *   react      weigh_rows → weigh_total → react
 *   diffuse    diffuse
 *   swirl      limit_rows → swirl_red → swirl_black
 *   flow       flow
 */
const STEP = [
  "weigh_rows", "weigh_total", "react",
  "diffuse",
  "limit_rows", "swirl_red", "swirl_black",
  "flow",
] as const;
// 上の8つの名前と、表示用の2つのどれか。綴りを間違えるとTypeScriptが教えてくれる
type Job = (typeof STEP)[number] | "measure" | "publish";

export class VolumeGpu {
  /** 描画が読む、立体の濃さ（平均との差）。 */
  readonly field: GPUTexture;
  /** 各マスの「比重 − 1」。 */
  readonly acid: GPUBuffer;
  /** 極板の状態。描画も読む。 */
  readonly plate: GPUBuffer;
  private readonly layers: GPUBuffer;
  private readonly params: GPUBuffer;
  private readonly bindGroup: GPUBindGroup;
  /** 外から触らないバッファ。片づけるときのためにだけ覚えておく。 */
  private readonly rest: GPUBuffer[];
  /** 関数ごとの、何組に分けて動かすか。.wgsl の @workgroup_size で割った数。 */
  private readonly groups: Record<Job, [number, number, number]>;

  static async create(device: GPUDevice, shape: Shape) {
    // どの .wgsl も同じ @binding を使うので、つなぎ方は1つで足りる。
    // 大群のように layout: "auto" に任せると、関数ごとに「実際に使う番号だけ」の
    // つなぎ方ができて、使い回せない。そこで番号と種類の一覧をここに書き下す
    const visibility = GPUShaderStage.COMPUTE;
    const layout = device.createBindGroupLayout({
      entries: [
        { binding: 0, visibility, buffer: { type: "uniform" } },
        ...[1, 2, 3, 4, 5, 6, 7].map((binding) => ({
          binding, visibility, buffer: { type: "storage" as const },
        })),
        { binding: 8, visibility, storageTexture: { format: "rgba16float", viewDimension: "3d" } },
      ],
    });
    const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [layout] });
    // grid.wgsl を先頭につないで翻訳し、中の関数を1つずつパイプラインにする。
    // Promise.all は、まとめて頼んで全部できるのを待つ書き方
    const load = async (code: string, ...names: Job[]) => {
      const module = await compile(device, grid + code);
      return Promise.all(names.map(async (entryPoint) => {
        const compute = { module, entryPoint };
        const pipeline = await device.createComputePipelineAsync({ layout: pipelineLayout, compute });
        return [entryPoint, pipeline] as const;
      }));
    };
    const loaded = await Promise.all([
      load(react, "weigh_rows", "weigh_total", "react"),
      load(diffuse, "diffuse"),
      load(swirl, "limit_rows", "swirl_red", "swirl_black"),
      load(flow, "flow"),
      load(show, "measure", "publish"),
    ]);
    // [名前, パイプライン] の組を、名前で引ける表にする
    const jobs = Object.fromEntries(loaded.flat()) as Record<Job, GPUComputePipeline>;
    return new VolumeGpu(device, shape, layout, jobs);
  }

  private constructor(
    private readonly device: GPUDevice,
    readonly shape: Shape,
    layout: GPUBindGroupLayout,
    private readonly jobs: Record<Job, GPUComputePipeline>,
  ) {
    const { nx, ny, nz } = shape;
    const cells = nx * ny * nz;
    // 個数は「4バイトの値がいくつか」。配列の大きさは grid.wgsl の一覧と同じ
    this.params = uniform(device, 9);
    this.acid = storage(device, cells);
    this.plate = storage(device, 2 * ny * nz * 2); // 2枚 × か所 × 値2つ
    this.layers = storage(device, ny * 4); // vec4f なので1段に4つ
    const next = storage(device, cells);
    const sums = storage(device, 2 * ny + 2);
    const spin = storage(device, cells);
    const push = storage(device, ny * nz);
    this.rest = [next, sums, spin, push];
    this.field = device.createTexture({
      size: [nx, ny, nz],
      dimension: "3d",
      format: "rgba16float",
      usage: GPUTextureUsage.STORAGE_BINDING | GPUTextureUsage.TEXTURE_BINDING,
    });
    // @binding の 0〜7 の順。8だけはバッファではなくテクスチャ
    const buffers = [this.params, this.acid, next, this.plate, sums, spin, push, this.layers];
    this.bindGroup = device.createBindGroup({
      layout,
      entries: [
        ...buffers.map((buffer, binding) => ({ binding, resource: { buffer } })),
        { binding: 8, resource: this.field.createView() },
      ],
    });
    // 組の数。.wgsl の @workgroup_size が (4, 4, 4) なら、各方向のマス数を4で割って切り上げる。
    // 人数の1組は64人まで（4×4×4 や 8×8）にしてある。よく使われる大きさ
    const by = (n: number, size: number) => Math.ceil(n / size);
    const everyCell: [number, number, number] = [by(nx, 4), by(ny, 4), by(nz, 4)];
    this.groups = {
      weigh_rows: [by(ny, 8), 2, 1],
      weigh_total: [1, 1, 1],
      react: [by(ny, 8), by(nz, 8), 2],
      diffuse: everyCell,
      limit_rows: [by(ny, 8), by(nz, 8), 1],
      swirl_red: everyCell,
      swirl_black: everyCell,
      flow: everyCell,
      measure: [by(ny, 8), 1, 1],
      publish: everyCell,
    };
  }

  /** 電解液をまるごと置きかえる（始めるときと、CPUで計算したとき）。 */
  setAcid(acid: Float32Array<ArrayBuffer>) { this.device.queue.writeBuffer(this.acid, 0, acid); }

  /** 極板の状態を送る。 */
  setPlate(plate: Float32Array<ArrayBuffer>) { this.device.queue.writeBuffer(this.plate, 0, plate); }

  /**
   * `count` 刻み進めて、描くための写しと画面用の数字を作る命令を書きためる。
   *
   * `supply` は極板1枚が1刻みで出し入れする硫酸、`level` は進めたあとの平均の「比重 − 1」。
   * `count` を0にすると、時間は進めずに写しと数字だけを作り直す（CPUで計算したとき）。
   *
   * 注意: 設定値は writeBuffer で送るので、encoder に書きためた命令より先に届く。
   * 1つの encoder で2回呼ぶと、1回目の計算も2回目の設定値で動いてしまう。
   * 条件を変えて続けて進めたいときは、呼ぶたびに submit する。
   */
  advance(encoder: GPUCommandEncoder, count: number, supply: number, rates: Rates, level: number) {
    const { nx, ny, nz } = this.shape;
    // grid.wgsl の Params と同じ並び。0〜11バイトが整数3つ、12〜35バイトが小数6つ
    const params = new ArrayBuffer(36);
    new Uint32Array(params, 0, 3).set([nx, ny, nz]);
    new Float32Array(params, 12, 6)
      .set([supply, rates.kx, rates.ky, rates.kz, rates.sink, level]);
    this.device.queue.writeBuffer(this.params, 0, params);

    const pass = encoder.beginComputePass();
    pass.setBindGroup(0, this.bindGroup);
    // 続けて並べた dispatch は、前のものが書き終わってから次が始まるように、
    // WebGPUが順番を守ってくれる。待ち合わせを自分で書く必要はない
    const run = (job: Job) => {
      pass.setPipeline(this.jobs[job]);
      pass.dispatchWorkgroups(...this.groups[job]);
    };
    for (let i = 0; i < count; i++) STEP.forEach(run);
    run("measure");
    run("publish");
    pass.end();
  }

  /** 高さごとの [平均, 最小, 最大, 0]。 */
  async readLayers() { return new Float32Array(await readBack(this.device, this.layers)); }

  /** 全マスの値。CPU版との照合にだけ使う。 */
  async readAcid() { return new Float32Array(await readBack(this.device, this.acid)); }

  destroy() {
    for (const b of [this.params, this.acid, this.plate, this.layers, ...this.rest]) b.destroy();
    this.field.destroy();
  }
}

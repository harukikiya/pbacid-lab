// 立体の電解液の「いま」を持ち、時間を進める。
// 計算はGPU（engine.ts）かCPU（Rust）のどちらかに頼み、途中で切りかえられる。
//
// 残量と、そこから決まる硫酸の出し入れの量は、いつもこちら（CPU）で数える。
// GPUは「どれだけ出し入れするか」を受け取って、場所ごとの濃さだけを計算する。
//
//   電流 → 次の残量 → 硫酸の量（supply） → GPUかRustで count 刻み進める
//            ↑                                        │
//            └── read() で読んだ実際の平均に合わせ直す ←┘   （view.ts の show）

import type { Core, Shape } from "../core";
import { VolumeGpu } from "./engine";

/** 画面に出す数字。比重で表す（計算の中の「比重 − 1」に1を足したもの）。 */
export type Reading = { mean: number; low: number; high: number; bottom: number; top: number };

/** 1コマで進める刻みの上限。重すぎるときは、この数を自動で減らす。 */
const MAX_STEPS = 400;

export class Simulation {
  /** 残量（0〜1）。 */
  soc = 0.9;
  /** 電池の中で過ぎた時間 (秒)。 */
  elapsedS = 0;
  /** 電流 (A)。放電が正、充電が負。 */
  currentA = 10;
  /** 振動でかき混ぜているか。 */
  mixing = false;
  /** 現実の1秒で、電池の時間を何分進めるか。 */
  minutesPerSecond = 10;
  useGpu: boolean;
  /** GPU側の電解液。CPUで計算しているときも、描くために持っておく。WebGPUがなければ null。 */
  gpu: VolumeGpu | null = null;
  /** 直前のコマで進めた刻みの数。 */
  steps = 0;
  /** 進めたい刻み数に届かなかったコマの割合（最近1秒ほどの平均）。 */
  behind = 0;
  /** 1コマで進めてよい刻みの数。端末の速さに合わせて増減する。 */
  private budget = 20;
  /** まだ進めていない刻みの数。1に満たない端数も、次のコマへ持ちこす。 */
  private owed = 0;
  private lugBias = 0.3;

  constructor(readonly core: Core, private readonly device: GPUDevice | null, public shape: Shape) {
    this.useGpu = device !== null;
  }

  /** 均一な電解液からやり直す。塗った所も消える。 */
  async restart({ shape = this.shape, soc = 0.9 } = {}) {
    // 細かさが変わったときだけ、GPUのバッファを作り直す。
    // 新しいほうができてから古いほうを片づける（途中で描く相手がいなくならないように）
    if (this.device && (!this.gpu || shape !== this.shape)) {
      const old = this.gpu;
      this.gpu = await VolumeGpu.create(this.device, shape);
      old?.destroy();
    }
    Object.assign(this, { shape, soc, elapsedS: 0, owed: 0 });
    this.core.newVolume(shape, soc, this.lugBias);
    this.gpu?.setAcid(this.core.acid());
    this.gpu?.setPlate(this.core.plate());
  }

  /** 計算する場所を変える。いまの電解液は引きつぐ。 */
  async switchTo(useGpu: boolean) {
    if (!this.gpu || useGpu === this.useGpu) return;
    // GPUからCPUへ移るときだけ、GPUの中身を読み戻してRustのメモリに書きこむ。
    // 反対向きは要らない。CPUで計算しているあいだも、結果を毎回GPUへ送っているため
    if (!useGpu) this.core.acid().set(await this.gpu.readAcid());
    this.useGpu = useGpu;
    this.budget = 4; // 速さが大きく変わるので、少なめから始めて様子を見る
  }

  /** 耳のそばに電流が偏る強さを変える。0なら極板のどこも同じ。 */
  setLugBias(lugBias: number) {
    this.lugBias = lugBias;
    this.core.setLugBias(lugBias);
    this.gpu?.setPlate(this.core.plate());
  }

  /** 極板を半径0.09（極板の高さを1とした長さ）で塗る。`alive` が偽なら弱らせ、真なら戻す。 */
  paint(side: 0 | 1, y: number, z: number, alive: boolean) {
    this.core.paint(side, y, z, 0.09, alive);
    this.gpu?.setPlate(this.core.plate());
  }

  /** 現実の `dt` 秒ぶん進める。GPUの命令は `encoder` に書きためる。 */
  advance(encoder: GPUCommandEncoder | null, dt: number) {
    const rates = this.core.rates(this.mixing);
    this.adjustBudget(dt);
    // 現実の dt 秒で進めたい電池の時間 (秒) を、1刻みの長さで割って刻みの数にする
    this.owed += (dt * this.minutesPerSecond * 60) / rates.dt;
    this.steps = Math.min(Math.floor(this.owed), this.budget);
    // 遅れたコマを1、間に合ったコマを0として、少しずつならした平均。
    // 0.03 は、およそ30コマぶんの平均になる重み
    this.behind += (Number(this.owed - this.steps >= 1) - this.behind) * 0.03;
    this.owed = Math.min(this.owed - this.steps, 1); // 追いつかないぶんは、ためこまない
    this.run(encoder, this.steps);
  }

  /** 決まった刻み数だけ進める。 */
  run(encoder: GPUCommandEncoder | null, count: number) {
    const rates = this.core.rates(this.mixing);
    // 残量の変化を count 刻みぶんまとめて求め、硫酸の出し入れは1刻みずつ等分する
    const next = this.core.nextSoc(this.soc, this.currentA, rates.dt * count);
    const supply = count > 0 ? this.core.supply(next - this.soc) / count : 0;
    this.soc = next;
    this.elapsedS += rates.dt * count;
    if (!this.useGpu) {
      this.core.step(count, supply, this.mixing);
      this.gpu?.setAcid(this.core.acid()); // 描くのはGPUなので、毎回まるごと送る
    }
    // CPUで計算したときも、刻み0で呼ぶ。描くための写しと、画面用の数字を作ってもらうため
    if (this.gpu && encoder) {
      this.gpu.advance(encoder, this.useGpu ? count : 0, supply, rates, this.core.meanAcid(next));
    }
  }

  /**
   * コマが間に合わなければ刻みを減らし、余裕があれば増やす。
   *
   * 端末の速さは調べても分からないので、動かしながら探る。0.03秒（1秒に約33コマ）より
   * 遅れたら4分の3に減らし、使い切っていれば1ずつ増やす。減らすときは速く、増やすときは
   * ゆっくりにすると、重くなったり軽くなったりをくり返しにくい。
   */
  private adjustBudget(dt: number) {
    if (dt > 0.03) this.budget = Math.max(1, Math.floor(this.budget * 0.75));
    else if (this.steps >= this.budget) this.budget = Math.min(MAX_STEPS, this.budget + 1);
  }

  /**
   * いまの数字を読む。`bottom` と `top` は、下から5分の1と上から5分の1の平均。
   * GPUのときは、終わるのを待って数KBだけ写す（全部のマスは読まない）。
   */
  async read(): Promise<Reading> {
    const layers = this.gpu ? await this.gpu.readLayers() : summarize(this.core.acid(), this.shape);
    // 高さごとに [平均, 最小, 最大] を切り出す
    const rows = Array.from({ length: this.shape.ny }, (_, y) => layers.subarray(y * 4, y * 4 + 3));
    const average = (part: Float32Array[]) => part.reduce((s, r) => s + r[0], 0) / part.length + 1;
    const band = Math.floor(rows.length / 5);
    return {
      mean: average(rows),
      low: Math.min(...rows.map((r) => r[1])) + 1,
      high: Math.max(...rows.map((r) => r[2])) + 1,
      bottom: average(rows.slice(0, band)),
      top: average(rows.slice(-band)),
    };
  }
}

/** WebGPUが使えないとき用に、高さごとの平均・最小・最大をCPUで求める（show.wgsl の measure）。 */
function summarize(acid: Float32Array, { nx, ny, nz }: Shape) {
  const layers = new Float32Array(ny * 4);
  for (let y = 0; y < ny; y++) {
    let [sum, low, high] = [0, Infinity, -Infinity];
    for (let z = 0; z < nz; z++) {
      for (let x = 0; x < nx; x++) {
        const c = acid[(z * ny + y) * nx + x];
        sum += c;
        low = Math.min(low, c);
        high = Math.max(high, c);
      }
    }
    layers.set([sum / (nx * nz), low, high], y * 4);
  }
  return layers;
}

// 立体の電解液の「いま」を持ち、時間を進める。
// 計算はGPU（engine.ts）かCPU（Rust）のどちらかに頼み、途中で切りかえられる。

import type { Core, Shape } from "../core";
import { VolumeGpu } from "./engine";

/** 画面に出す数字。比重で表す。 */
export type Reading = { mean: number; low: number; high: number; bottom: number; top: number };

/** 1コマで進める刻みの上限。重すぎるときは、この数を自動で減らす。 */
const MAX_STEPS = 400;

export class Simulation {
  soc = 0.9;
  elapsedS = 0;
  currentA = 10;
  mixing = false;
  /** 現実の1秒で、電池の時間を何分進めるか。 */
  minutesPerSecond = 10;
  useGpu: boolean;
  gpu: VolumeGpu | null = null;
  /** 直前のコマで進めた刻みの数。 */
  steps = 0;
  /** 進めたい刻み数に届かなかったコマの割合（最近1秒ほどの平均）。 */
  behind = 0;
  private budget = 20;
  private owed = 0;
  private lugBias = 0.3;

  constructor(readonly core: Core, private readonly device: GPUDevice | null, public shape: Shape) {
    this.useGpu = device !== null;
  }

  /** 均一な電解液からやり直す。塗った所も消える。 */
  async restart({ shape = this.shape, soc = 0.9 } = {}) {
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
    if (!useGpu) this.core.acid().set(await this.gpu.readAcid());
    this.useGpu = useGpu;
    this.budget = 4;
  }

  setLugBias(lugBias: number) {
    this.lugBias = lugBias;
    this.core.setLugBias(lugBias);
    this.gpu?.setPlate(this.core.plate());
  }

  paint(side: 0 | 1, y: number, z: number, alive: boolean) {
    this.core.paint(side, y, z, 0.09, alive);
    this.gpu?.setPlate(this.core.plate());
  }

  /** 現実の `dt` 秒ぶん進める。GPUの命令は `encoder` に書きためる。 */
  advance(encoder: GPUCommandEncoder | null, dt: number) {
    const rates = this.core.rates(this.mixing);
    this.adjustBudget(dt);
    this.owed += (dt * this.minutesPerSecond * 60) / rates.dt;
    this.steps = Math.min(Math.floor(this.owed), this.budget);
    this.behind += (Number(this.owed - this.steps >= 1) - this.behind) * 0.03;
    this.owed = Math.min(this.owed - this.steps, 1); // 追いつかないぶんは、ためこまない
    this.run(encoder, this.steps);
  }

  /** 決まった刻み数だけ進める。 */
  run(encoder: GPUCommandEncoder | null, count: number) {
    const rates = this.core.rates(this.mixing);
    const next = this.core.nextSoc(this.soc, this.currentA, rates.dt * count);
    const supply = count > 0 ? this.core.supply(next - this.soc) / count : 0;
    this.soc = next;
    this.elapsedS += rates.dt * count;
    if (!this.useGpu) {
      this.core.step(count, supply, this.mixing);
      this.gpu?.setAcid(this.core.acid()); // 描くのはGPUなので、毎回まるごと送る
    }
    if (this.gpu && encoder) {
      this.gpu.advance(encoder, this.useGpu ? count : 0, supply, rates, this.core.meanAcid(next));
    }
  }

  /** コマが間に合わなければ刻みを減らし、余裕があれば増やす。 */
  private adjustBudget(dt: number) {
    if (dt > 0.03) this.budget = Math.max(1, Math.floor(this.budget * 0.75));
    else if (this.steps >= this.budget) this.budget = Math.min(MAX_STEPS, this.budget + 1);
  }

  /** いまの数字を読む。残量も、実際に残っている硫酸に合わせ直す。 */
  async read(): Promise<Reading> {
    const layers = this.gpu ? await this.gpu.readLayers() : summarize(this.core.acid(), this.shape);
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

// 4つの地図を画面に描く。GPUでの描き方と、WebGPUが使えないときの描き方。
// 色の決め方は draw.wgsl と下の drawMap の2か所にあるので、直すときは両方を直す。

import type { Rgb } from "../colors";
import { attachCanvas, compile, screenPipeline, uniform } from "../gpu";
import code from "./draw.wgsl?raw";
import { METHODS, type RaceGpu } from "./engine";

/** less: 少なく見積もった所、even: ちょうど、more: 多く見積もった所、line: ±5ポイントの線。 */
export type MissColors = { less: Rgb; even: Rgb; more: Rgb; line: Rgb };

/** 収まっているとみなす外れ。5ポイント。draw.wgsl の FINE と同じ。 */
export const FINE = 0.05;
/** いちばん濃い色になる外れ。draw.wgsl の FULL と同じ。 */
const FULL = 0.2;

export class RaceRenderer {
  private worst!: GPUBuffer;
  private size = 0;

  /**
   * キャンバスは推定ごとに1枚、全部で4枚。
   *
   * 1枚に4つ並べて描くこともできるが、分けておけば、並べかたや見出しをHTMLとCSSだけで
   * 決められる。パイプライン（.wgslを動かせる形にしたもの）は、4枚で同じものを使う。
   */
  static async create(device: GPUDevice, canvases: HTMLCanvasElement[]) {
    const screens = canvases.map((canvas) => attachCanvas(device, canvas));
    const pipeline = await screenPipeline(device, await compile(device, code), screens[0].format);
    // 20は、draw.wgsl の View が4バイトの値で何個ぶんか（4つ + 色4つ × 4）
    const views = screens.map(() => uniform(device, 20));
    return new RaceRenderer(device, screens.map((s) => s.context), pipeline, views);
  }

  private constructor(
    private readonly device: GPUDevice,
    private readonly contexts: GPUCanvasContext[],
    private readonly pipeline: GPURenderPipeline,
    private readonly views: GPUBuffer[],
  ) {}

  /** どの計算結果を描くかを決める。 */
  show(engine: RaceGpu) {
    this.worst = engine.worst;
    this.size = engine.size;
  }

  /** `day` 日目（0から）の地図を4枚とも描く。 */
  draw(day: number, colors: MissColors) {
    const encoder = this.device.createCommandEncoder();
    this.contexts.forEach((context, method) => {
      const view = new Float32Array([
        0, 0, 0, 0,
        ...colors.less, 0, ...colors.even, 0, ...colors.more, 0, ...colors.line, 0,
      ]);
      // 先頭の3つは整数なので、同じメモリに整数の窓を開けて書き直す
      new Uint32Array(view.buffer, 0, 3).set([this.size, day, method]);
      // 4枚で違う値を送るので、バッファも4つ要る。1つを使い回すと、命令を渡すときには
      // 最後に書いた値だけが残っていて、4枚とも同じ絵になってしまう
      this.device.queue.writeBuffer(this.views[method], 0, view);
      const pass = encoder.beginRenderPass({
        colorAttachments: [{
          view: context.getCurrentTexture().createView(),
          loadOp: "clear",
          storeOp: "store",
        }],
      });
      pass.setPipeline(this.pipeline);
      pass.setBindGroup(0, this.device.createBindGroup({
        layout: this.pipeline.getBindGroupLayout(0),
        entries: [this.views[method], this.worst].map((buffer, binding) => ({ binding, resource: { buffer } })),
      }));
      pass.draw(3);
      pass.end();
    });
    this.device.queue.submit([encoder.finish()]);
  }
}

/** WebGPUが使えないときの代わり。1台を1画素とした絵を作り、引きのばしはCSSに任せる。 */
export function drawMap(
  canvas: HTMLCanvasElement, misses: Float32Array, size: number, method: number, colors: MissColors,
) {
  canvas.width = canvas.height = size;
  const image = new ImageData(size, size);
  // 横 x、縦 y の電池の外れ。右端と上端より先は、端の電池で代用する（draw.wgsl の miss_at と同じ）
  const missAt = (x: number, y: number) =>
    misses[(Math.min(y, size - 1) * size + Math.min(x, size - 1)) * METHODS + method];
  const fine = (x: number, y: number) => Math.abs(missAt(x, y)) <= FINE;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const miss = missAt(x, y);
      const strength = Math.sqrt(Math.min(Math.abs(miss) / FULL, 1));
      const pole = miss > 0 ? colors.more : colors.less;
      const onLine = fine(x, y) !== fine(x + 1, y) || fine(x, y) !== fine(x, y + 1);
      const color = onLine ? colors.line : colors.even.map((c, k) => c + (pole[k] - c) * strength);
      const row = size - 1 - y; // 絵は上から並ぶ
      image.data.set([...color.map((c) => c * 255), 255], (row * size + x) * 4);
    }
  }
  canvas.getContext("2d")!.putImageData(image, 0, 0);
}

/** ±5ポイントに収まった電池の割合を、推定ごとに数える。 */
export function shareWithin(misses: Float32Array): number[] {
  const fine = new Array<number>(METHODS).fill(0);
  for (let i = 0; i < misses.length; i++) if (Math.abs(misses[i]) <= FINE) fine[i % METHODS]++;
  return fine.map((n) => (n * METHODS) / misses.length);
}

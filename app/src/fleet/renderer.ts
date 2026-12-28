// 大群の地図を画面に描く。GPUでの描き方と、WebGPUが使えないときの描き方。
// 色の決め方は draw.wgsl と下の shadeOf の2か所にあるので、直すときは両方を直す。
//
// 「何年目の冬か」の地図（../winters/view.ts）も、.wgsl と色の決め方だけを替えて、ここを使う。

import { cssColor, type Rgb } from "../colors";
import { attachCanvas, compile, screenPipeline, uniform } from "../gpu";
import { DAYS } from "./engine";

/** soon: まもなく切れる、long: 長くもつ、dead: 始動できない、line: 等高線。 */
export type MapColors = { soon: Rgb; long: Rgb; dead: Rgb; line: Rgb };

/** 地図の色を style.css から読む。 */
export const readMapColors = (): MapColors => ({
  soon: cssColor("--soon"), long: cssColor("--long"), dead: cssColor("--dead"),
  line: cssColor("--map-line"),
});

export class FleetRenderer {
  private bindGroup!: GPUBindGroup;
  private size = 0;

  /** `code` は描き方の .wgsl、`days` は計算した日数。 */
  static async create(device: GPUDevice, canvas: HTMLCanvasElement, code: string, days: number) {
    const { context, format } = attachCanvas(device, canvas);
    const pipeline = await screenPipeline(device, await compile(device, code), format);
    // 20は、draw.wgsl の View が4バイトの値で何個ぶんか（4つ + 色4つ × 4）
    return new FleetRenderer(device, context, pipeline, uniform(device, 20), days);
  }

  private constructor(
    private readonly device: GPUDevice,
    private readonly context: GPUCanvasContext,
    private readonly pipeline: GPURenderPipeline,
    private readonly view: GPUBuffer,
    private readonly days: number,
  ) {}

  /** どの計算結果を描くかを決める。`failDay` は、電池ごとの日数が入ったGPUのバッファ。 */
  show(failDay: GPUBuffer, size: number) {
    this.size = size;
    this.bindGroup = this.device.createBindGroup({
      layout: this.pipeline.getBindGroupLayout(0),
      entries: [this.view, failDay].map((buffer, binding) => ({ binding, resource: { buffer } })),
    });
  }

  /**
   * `today` 日目の朝の地図を描く。
   *
   * 日を進めても、送り直すのはこの80バイトだけ。電池ごとの日数は計算し直さず、
   * 「今日までに切れたか」を画素ごとに比べるだけなので、なめらかに動く。
   */
  draw(today: number, colors: MapColors) {
    const view = new Float32Array([
      0, 0, today, 0,
      ...colors.soon, 0, ...colors.long, 0, ...colors.dead, 0, ...colors.line, 0,
    ]);
    // 先頭の2つ（size、days）は整数なので、同じメモリに整数の窓を開けて書き直す
    new Uint32Array(view.buffer, 0, 2).set([this.size, this.days]);
    this.device.queue.writeBuffer(this.view, 0, view);
    const encoder = this.device.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [{
        view: this.context.getCurrentTexture().createView(),
        loadOp: "clear",
        storeOp: "store",
      }],
    });
    pass.setPipeline(this.pipeline);
    pass.setBindGroup(0, this.bindGroup);
    pass.draw(3);
    pass.end();
    this.device.queue.submit([encoder.finish()]);
  }
}

/** 日数を、色の濃さ（0〜1）に直す。対数にするのは draw.wgsl と同じ。 */
export const shadeOf = (day: number) => Math.log2(1 + day) / Math.log2(1 + DAYS);

/**
 * WebGPUが使えないときの代わり。1台ずつ塗る（等高線はなし）。
 * 電池1台を1画素とした絵を作り、表示の大きさへの引きのばしはCSSに任せる。
 */
export function drawMap(
  canvas: HTMLCanvasElement, days: Uint32Array, size: number, today: number, colors: MapColors,
  shade = shadeOf,
) {
  canvas.width = canvas.height = size;
  const image = new ImageData(size, size);
  for (let i = 0; i < days.length; i++) {
    const rest = shade(days[i]);
    const color = days[i] <= today
      ? colors.dead
      : colors.soon.map((c, k) => c + (colors.long[k] - c) * rest);
    const row = size - 1 - Math.floor(i / size); // 絵は上から並ぶ
    image.data.set([...color.map((c) => c * 255), 255], (row * size + (i % size)) * 4);
  }
  canvas.getContext("2d")!.putImageData(image, 0, 0);
}

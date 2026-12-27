// GPUの中の立体を、そのまま画面に描く。

import { attachCanvas, compile, screenPipeline, uniform } from "../gpu";
import type { Rgb } from "../colors";
import { BOX, type Camera, PLATE_X, type Vec3 } from "./camera";
import code from "./draw.wgsl?raw";
import type { VolumeGpu } from "./engine";

/** 切り方。axis は 0=極板の間、1=高さ、2=幅。at は0〜1。 */
export type Cut = { axis: 0 | 1 | 2; at: number };

export type Look = {
  cut: Cut;
  /** 透かして見るか。 */
  haze: boolean;
  /** いちばん濃い色にする、平均との差。 */
  range: number;
  colors: { thin: Rgb; even: Rgb; thick: Rgb; ground: Rgb; line: Rgb };
};

export class VolumeRenderer {
  private bindGroup!: GPUBindGroup;

  static async create(device: GPUDevice, canvas: HTMLCanvasElement) {
    const { context, format } = attachCanvas(device, canvas);
    const pipeline = await screenPipeline(device, await compile(device, code), format);
    return new VolumeRenderer(device, canvas, context, pipeline, uniform(device, 48));
  }

  private constructor(
    private readonly device: GPUDevice,
    private readonly canvas: HTMLCanvasElement,
    private readonly context: GPUCanvasContext,
    private readonly pipeline: GPURenderPipeline,
    private readonly view: GPUBuffer,
  ) {}

  /** どの計算結果を描くかを決める。格子の細かさを変えたら呼び直す。 */
  show(engine: VolumeGpu) {
    this.bindGroup = this.device.createBindGroup({
      layout: this.pipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: this.view } },
        { binding: 1, resource: engine.field.createView() },
        { binding: 2, resource: this.device.createSampler({ magFilter: "linear", minFilter: "linear" }) },
        { binding: 3, resource: { buffer: engine.plate } },
      ],
    });
  }

  draw(encoder: GPUCommandEncoder, camera: Camera, look: Look) {
    const { eye, right, up, forward, zoom } = camera.frame();
    const { cut, colors } = look;
    // 切った面より目に近い側を取りのぞく
    const lo: Vec3 = [-BOX[0], -BOX[1], -BOX[2]];
    const hi: Vec3 = [...BOX];
    const plane = (cut.at * 2 - 1) * BOX[cut.axis];
    if (camera.sideOf(cut.axis) > 0) hi[cut.axis] = plane;
    else lo[cut.axis] = plane;
    const pixel = 2 / (this.canvas.height * zoom);
    this.device.queue.writeBuffer(this.view, 0, new Float32Array([
      ...eye, camera.aspect,
      ...right, zoom,
      ...up, pixel,
      ...forward, +look.haze,
      ...BOX, PLATE_X,
      ...lo, look.range,
      ...hi, cut.axis,
      ...colors.thin, 0,
      ...colors.even, 0,
      ...colors.thick, 0,
      ...colors.ground, 0,
      ...colors.line, 0,
    ]));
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
  }
}

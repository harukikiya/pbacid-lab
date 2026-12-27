// WebGPUの準備と、2つの見方で共通に使う部品。
//
// WebGPUの登場人物:
//   device    GPUの窓口。バッファもプログラムもここから作る
//   buffer    GPU側のメモリ。CPUからは writeBuffer で送り、読むときは写しを取る
//   pipeline  .wgsl の関数1つを、動かせる形にしたもの
//   bindGroup .wgsl の @binding(n) に、どのバッファをつなぐか
//   encoder   命令を書きためるノート。submit で初めてGPUが動く

/** GPUを使えるようにする。使えなければ理由を投げる。 */
export async function openGpu(): Promise<GPUDevice> {
  if (!navigator.gpu) throw new Error("このブラウザにはWebGPUがありません");
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
  if (!adapter) throw new Error("使えるGPUが見つかりません");
  return adapter.requestDevice();
}

/** .wgsl の var<storage> につなぐ配列。1要素4バイトで `length` 個。 */
export const storage = (device: GPUDevice, length: number) =>
  device.createBuffer({
    size: length * 4,
    usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_SRC | GPUBufferUsage.COPY_DST,
  });

/** .wgsl の var<uniform> につなぐ設定値。 */
export const uniform = (device: GPUDevice, length: number) =>
  device.createBuffer({
    size: Math.ceil(length / 4) * 16,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });

/** .wgsl を読み込む。書き間違いは、何行目かを添えて投げる。 */
export async function compile(device: GPUDevice, code: string): Promise<GPUShaderModule> {
  const module = device.createShaderModule({ code });
  const errors = (await module.getCompilationInfo()).messages.filter((m) => m.type === "error");
  if (errors.length > 0) {
    throw new Error(errors.map((m) => `WGSL ${m.lineNum}行目: ${m.message}`).join("\n"));
  }
  return module;
}

/** バッファの中身をCPUへ写す。GPUの計算が終わるのを待つので、毎回のコマでは使わない。 */
export async function readBack(device: GPUDevice, source: GPUBuffer, bytes = source.size) {
  const usage = GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST;
  const copy = device.createBuffer({ size: bytes, usage });
  const encoder = device.createCommandEncoder();
  encoder.copyBufferToBuffer(source, 0, copy, 0, bytes);
  device.queue.submit([encoder.finish()]);
  await copy.mapAsync(GPUMapMode.READ);
  const data = copy.getMappedRange().slice(0);
  copy.destroy();
  return data;
}

/** キャンバスをGPUの描き先にする。 */
export function attachCanvas(device: GPUDevice, canvas: HTMLCanvasElement) {
  const context = canvas.getContext("webgpu");
  if (!context) throw new Error("キャンバスでWebGPUを使えません");
  const format = navigator.gpu.getPreferredCanvasFormat();
  context.configure({ device, format, alphaMode: "opaque" });
  return { context, format };
}

/** 画面いっぱいに描くパイプライン。三角形1枚で覆い、色は .wgsl の `fragment` が決める。 */
export function screenPipeline(device: GPUDevice, module: GPUShaderModule, format: GPUTextureFormat) {
  return device.createRenderPipelineAsync({
    layout: "auto",
    vertex: { module, entryPoint: "cover" },
    fragment: { module, entryPoint: "fragment", targets: [{ format }] },
    primitive: { topology: "triangle-list" },
  });
}

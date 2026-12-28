// WebGPUの準備と、2つの見方で共通に使う部品。
//
// WebGPUは、ブラウザからGPUを使うための決まり。GPUはCPUとは別の計算機で、
// メモリも別（スマホでは同じ部品の上にあっても、別のものとして扱う）。
// だから「データを送る → 仕事を頼む → 必要なら結果を写して読む」という流れになる。
//
// WebGPUの登場人物:
//   device    GPUの窓口。バッファもプログラムもここから作る
//   queue     仕事を渡す窓口（device.queue）。渡した順に片づく
//   buffer    GPU側のメモリ。CPUからは writeBuffer で送り、読むときは写しを取る
//   texture   画像や立体の形をしたメモリ。点と点の間をなめらかに読める
//   module    .wgsl を翻訳したもの
//   pipeline  .wgsl の関数1つを、動かせる形にしたもの
//   bindGroup .wgsl の @binding(n) に、どのバッファをつなぐか
//   encoder   命令を書きためるノート。submit で初めてGPUが動く
//   pass      ノートの中の1区切り。計算の区切り（compute）と描画の区切り（render）がある
//
// 組み込みでたとえると、バッファはDMAの転送先、encoder はディスクリプターの並び、
// submit は「開始」のビットに近い。頼んだらCPUは待たずに先へ進む。

/** GPUを使えるようにする。使えなければ理由を投げる。 */
export async function openGpu(): Promise<GPUDevice> {
  // WebGPUは https のページ（と手元の localhost）でしか使えない。
  // 対応していないブラウザでは navigator.gpu そのものがない
  if (!navigator.gpu) throw new Error("このブラウザにはWebGPUがありません");
  // adapter は、その端末にあるGPUの1つ。device は、それを使うための接続
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
  if (!adapter) throw new Error("使えるGPUが見つかりません");
  // 何も頼まなければ、どの端末でも保証される上限（バッファの大きさや本数）で開く。
  // ここの計算はその範囲に収まっているので、端末ごとの違いを気にしなくてよい
  return adapter.requestDevice();
}

/**
 * .wgsl の var<storage> につなぐ配列。1要素4バイトで `length` 個。
 *
 * usage は使い道の申告。書いていない使い方をするとエラーになる。
 *   STORAGE   .wgsl から読み書きする
 *   COPY_SRC  readBack で写しを取る元にする
 *   COPY_DST  writeBuffer で送る先にする
 */
export const storage = (device: GPUDevice, length: number) =>
  device.createBuffer({
    size: length * 4,
    usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_SRC | GPUBufferUsage.COPY_DST,
  });

/**
 * .wgsl の var<uniform> につなぐ設定値。全部の担当が同じ値を読むだけの、小さなデータに使う。
 *
 * 大きさは16バイトの倍数に切り上げる。vec4f（小数4つ）を含む構造体は、
 * 大きさが16の倍数と決まっているため。足りないとエラーになるが、余る分には困らない。
 */
export const uniform = (device: GPUDevice, length: number) =>
  device.createBuffer({
    size: Math.ceil(length / 4) * 16,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });

/**
 * .wgsl を読み込む。書き間違いは、何行目かを添えて投げる。
 *
 * createShaderModule は書き間違いがあっても例外を投げない。何もしないと、
 * ずっと後で「パイプラインが無効」とだけ言われて原因が分からないので、ここで調べる。
 */
export async function compile(device: GPUDevice, code: string): Promise<GPUShaderModule> {
  const module = device.createShaderModule({ code });
  const errors = (await module.getCompilationInfo()).messages.filter((m) => m.type === "error");
  if (errors.length > 0) {
    throw new Error(errors.map((m) => `WGSL ${m.lineNum}行目: ${m.message}`).join("\n"));
  }
  return module;
}

/**
 * バッファの中身をCPUへ写す。GPUの計算が終わるのを待つので、毎回のコマでは使わない。
 *
 * CPUから読めるバッファ（MAP_READ）は、計算には使えない決まり。
 * そこで読むためのバッファを別に作り、GPUに写してもらってから開く。
 *
 * `from` は、何バイト目から写すか。大きな結果の一部だけが要るときに使う。
 */
export async function readBack(device: GPUDevice, source: GPUBuffer, bytes = source.size, from = 0) {
  const usage = GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST;
  const copy = device.createBuffer({ size: bytes, usage });
  const encoder = device.createCommandEncoder();
  encoder.copyBufferToBuffer(source, from, copy, 0, bytes);
  device.queue.submit([encoder.finish()]);
  await copy.mapAsync(GPUMapMode.READ); // 頼んだ仕事が全部終わるまで、ここで待つ
  // 開いた範囲は destroy すると読めなくなるので、slice で写しを取る
  const data = copy.getMappedRange().slice(0);
  copy.destroy();
  return data;
}

/**
 * キャンバスをGPUの描き先にする。
 *
 * 画素の並び（赤緑青の順か、青緑赤の順か）は端末によって速いほうが違うので、ブラウザに聞く。
 * alphaMode の opaque は、後ろのページを透かさないという指定。
 */
export function attachCanvas(device: GPUDevice, canvas: HTMLCanvasElement) {
  const context = canvas.getContext("webgpu");
  if (!context) throw new Error("キャンバスでWebGPUを使えません");
  const format = navigator.gpu.getPreferredCanvasFormat();
  context.configure({ device, format, alphaMode: "opaque" });
  return { context, format };
}

/**
 * 画面いっぱいに描くパイプライン。三角形1枚で覆い、色は .wgsl の `fragment` が決める。
 *
 * GPUの描画は「頂点の位置を決める関数（vertex）」と「画素の色を決める関数（fragment）」の
 * 2段でできている。ここでは形のあるものを並べず、画素ごとに自分で色を計算したいので、
 * 頂点は画面を覆うためだけに使う。
 *
 * layout の auto は、.wgsl の @binding から、つなぎ方を自動で決める指定。
 */
export function screenPipeline(device: GPUDevice, module: GPUShaderModule, format: GPUTextureFormat) {
  return device.createRenderPipelineAsync({
    layout: "auto",
    vertex: { module, entryPoint: "cover" },
    fragment: { module, entryPoint: "fragment", targets: [{ format }] },
    primitive: { topology: "triangle-list" },
  });
}

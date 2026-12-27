// ブラウザの外でWebGPUを使う。中身はChromeと同じDawnという実装。
//
// 画面を開かずに .wgsl を動かせるので、式を直すたびに `npm test` で確かめられる。
// SafariのWebGPUは別の実装なので、このテストが通ってもiPhoneで動く保証にはならない。
import { create, globals } from "webgpu";

/** GPUへの接続を1つ作る。GPUが見つからなければ null。 */
export async function gpuInNode(): Promise<GPUDevice | null> {
  // GPUBufferUsage のような、ブラウザなら最初からある名前を使えるようにする
  Object.assign(globalThis, globals);
  const gpu = create([]);
  // ブラウザと同じ navigator.gpu から取れるようにして、本体のコードをそのまま動かす
  Object.defineProperty(globalThis, "navigator", { value: { gpu }, configurable: true });
  const adapter = await gpu.requestAdapter();
  if (!adapter) return null;
  console.log(`GPU: ${adapter.info.description || adapter.info.vendor}`);
  return adapter.requestDevice();
}

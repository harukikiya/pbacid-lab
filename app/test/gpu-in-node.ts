// ブラウザの外でWebGPUを使う。中身はChromeと同じDawnという実装。
import { create, globals } from "webgpu";

export async function gpuInNode(): Promise<GPUDevice | null> {
  Object.assign(globalThis, globals);
  const gpu = create([]);
  Object.defineProperty(globalThis, "navigator", { value: { gpu }, configurable: true });
  const adapter = await gpu.requestAdapter();
  if (!adapter) return null;
  console.log(`GPU: ${adapter.info.description || adapter.info.vendor}`);
  return adapter.requestDevice();
}

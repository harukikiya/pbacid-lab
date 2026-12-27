// Vite（ヴィート）の設定。Viteの役目は2つ。
//
//   npm run dev    手元で開くためのサーバー。ファイルを保存すると画面に反映される
//   npm run build  .ts、.wgsl、.css、.wasm を、公開できる数個のファイルにまとめて dist/ に置く
//
// vitest は、同じ設定のままテストを動かす道具（npm test）。

import { defineConfig } from "vitest/config";

export default defineConfig({
  // GitHub Pagesの下の階層でも、手元でも動くように相対パスにする
  base: "./",
  // import で読み込んでよいファイルの種類に .wasm を足す
  assetsInclude: ["**/*.wasm"],
  build: { outDir: "dist", target: "es2022" },
  // WASMは1つ上の target/ にできるので、開発サーバーから読めるようにする
  server: { fs: { allow: [".."] } },
  // GPUの計算をCPUと突き合わせるテストは時間がかかるので、既定の5秒より長く待つ（ミリ秒）
  test: { testTimeout: 60_000 },
});

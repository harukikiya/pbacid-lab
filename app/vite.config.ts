import { defineConfig } from "vitest/config";

export default defineConfig({
  // GitHub Pagesの下の階層でも、手元でも動くように相対パスにする
  base: "./",
  assetsInclude: ["**/*.wasm"],
  build: { outDir: "dist", target: "es2022" },
  // WASMは1つ上の target/ にできるので、開発サーバーから読めるようにする
  server: { fs: { allow: [".."] } },
  test: { testTimeout: 60_000 },
});

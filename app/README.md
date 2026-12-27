# WebGPUで見る鉛蓄電池

計算、GPU、画面を別のファイルに分けた版。1つのファイルに1つの役割だけを置く。

## どこに何があるか

| 書くこと | 言語 | 場所 |
|---|---|---|
| 電池の式と係数 | Rust | `../crates/pbacid-core/src/volume.rs`、`fleet.rs` |
| Rustを呼ぶ窓口 | Rust、TypeScript | `../crates/pbacid-wasm/`、`src/core.ts` |
| 同じ式のGPU版 | WGSL | `src/volume/*.wgsl`、`src/fleet/fleet.wgsl` |
| GPUをどの順に動かすか | TypeScript | `src/*/engine.ts` |
| 絵の描き方 | WGSL | `src/*/draw.wgsl` |
| ボタンとつまみ | TypeScript | `src/*/view.ts` |
| 文章と並び、色 | HTML、CSS | `index.html`、`src/style.css` |

式を変えるときは、Rustを直し、同じ名前の `.wgsl` を直し、`npm test` で値が合うかを見る。
係数だけならRustを直せば、GPUにも同じ値が届く。

## 読む順番

やさしいほうから。大群は「1台を計算する関数」がそのままGPUで動くので、最初に向いている。

1. `../crates/pbacid-core/src/fleet.rs` — 1台の1日を計算する。
2. `src/fleet/fleet.wgsl` — 同じ関数のWGSL版。1と左右に並べて読む。
3. `src/gpu.ts` — WebGPUの登場人物（冒頭の説明）。
4. `src/fleet/engine.ts` — 2を動かす。バッファを用意し、命令を書きため、送る。
5. `test/fleet.test.ts` と `src/fleet/compare.ts` — GPUとRustの答え合わせ。
6. `../crates/pbacid-core/src/volume.rs` — 立体の電解液。冒頭の説明から。
7. `src/volume/` の `grid` → `react` → `diffuse` → `swirl` → `flow`（どれも `.wgsl`）
   — 6の関数と同じ名前、同じ順番。
8. `src/volume/engine.ts` — 7を1刻みの順に並べて動かす。
9. `src/volume/draw.wgsl` — 立体を光線で描く。
10. `src/main.ts` と `src/*/view.ts` — 画面とつなぐ。

コミットも同じまとまりで分けてある（`git log --reverse`）。

## 分けて増えた手間

- 動かす前に `npm install` と `npm run dev` が要る（HTMLを直接開くだけでは動かない）。
- 式を変えるとRustとWGSLの2か所を直す。その代わり、ずれは `npm test` で見つかる。

## 確かめ方

`npm test` は、Chromeと同じWebGPUの実装（Dawn）をブラウザなしで動かし、GPUの答えをRustと比べる。
GPUが見つからない環境では飛ばす。Safariは別の実装なので、iPhoneでは画面のいちばん下の
「突き合わせる」で同じ比較をする。

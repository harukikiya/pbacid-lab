# WebGPUで見る鉛蓄電池

計算、GPU、画面を別のファイルに分けた版。1つのファイルに1つの役割だけを置く。

## どこに何があるか

| 書くこと | 言語 | 場所 |
|---|---|---|
| 電池の式と係数 | Rust | `../crates/pbacid-core/src/volume.rs`、`fleet.rs`、`fleet/`、`estimate/` |
| Rustを呼ぶ窓口 | Rust、TypeScript | `../crates/pbacid-wasm/`、`src/core.ts` |
| 同じ式のGPU版 | WGSL | `src/volume/*.wgsl`、`src/fleet/fleet.wgsl`、`src/winters/winters.wgsl`、`src/estimate/*.wgsl` |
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
11. `../crates/pbacid-core/src/estimate/` — 残量の推定くらべ。順番は `mod.rs` の先頭にある。
    推定器は4つとも短いので、1〜5のあとに読んでもよい。
12. `src/estimate/` — 11と同じ名前の `.wgsl`。`race.wgsl` が全体をまとめ、`engine.ts` が
    1日ずつ動かす。答え合わせは `compare.ts` と `test/estimate.test.ts`。
13. `../crates/pbacid-core/src/fleet/places.rs` と `winters.rs` — 大群に季節と劣化を足す。
    1〜5のすぐ後に読める。
14. `src/winters/` — 13のGPU版。`winters.wgsl` は `fleet.wgsl` との違いだけを見ればよい。
    `engine.ts` は1年ずつ動かす。地図の描画と等高線の数字は `src/fleet/` のものを使い回す。

コミットも同じまとまりで分けてある（`git log --reverse`）。

## コメントの見方

同じ説明を何度も書かないよう、書く場所を決めてある。分からないことがあれば、次の所を見る。

| 知りたいこと | 書いてある所 |
|---|---|
| 式の意味、単位、仮定の値とその理由 | Rust（`volume.rs`、`fleet.rs`、`fleet/`、`estimate/`） |
| 劣化と季節の、何が測定で何が仮定か | Rustの `fleet/winters.rs` の先頭 |
| 推定ごとの考え方、強い所と弱い所 | Rustの `estimate/` の、各ファイルの先頭 |
| 推定器が知らないことの一覧 | Rustの `estimate/belief.rs` の先頭 |
| WGSLの読み方、`@binding` や `@workgroup_size` の意味 | `src/fleet/fleet.wgsl` の先頭 |
| GPUだから変えた書き方（同時に書く、全部足す） | `src/volume/` の `react.wgsl`、`swirl.wgsl` |
| 長い計算を区切って、途中の状態をGPUに置いておく書き方 | `src/estimate/race.wgsl` の先頭 |
| WebGPUの登場人物 | `src/gpu.ts` の先頭 |
| CPUからGPUへ送る値の並び（何バイト目に何があるか） | `src/*/engine.ts`、`src/*/renderer.ts` |
| RustとTypeScriptの配列の受け渡し | `../crates/pbacid-wasm/src/lib.rs` の先頭 |
| 立体を光線で描く方法 | `src/volume/draw.wgsl` |

`package.json` にはコメントを書けないので、ここに書く。`npm run` で使う命令は4つ。

- `wasm`: Rustの窓口を `.wasm` にする。ほかの3つも、最初にこれを動かす。
- `dev`: 手元で開く。保存すると画面に反映される（Rustを直したときは、もう一度 `npm run wasm`）。
- `build`: 型を検査してから、公開用のファイルを `dist/` に作る。
- `test`: GPUとRustの答え合わせ。

## 分けて増えた手間

- 動かす前に `npm install` と `npm run dev` が要る（HTMLを直接開くだけでは動かない）。
- 式を変えるとRustとWGSLの2か所を直す。その代わり、ずれは `npm test` で見つかる。

## 確かめ方

`npm test` は、Chromeと同じWebGPUの実装（Dawn）をブラウザなしで動かし、GPUの答えをRustと比べる。
GPUが見つからない環境では飛ばす。Safariは別の実装なので、iPhoneでは画面のいちばん下の
「突き合わせる」で同じ比較をする。

# pbacid-lab

車載12V鉛蓄電池（6セル直列スターターバッテリー）の原理を学ぶための、
Rustコア＋WebGPUシミュレーターの学習プロジェクト。

<a href="https://harukikiya.github.io/pbacid-lab/simulator.html"><picture><source media="(min-width: 544px) and (max-width: 767px), (min-width: 861px)" srcset="docs/readme/hide.svg" width="0" height="0"><source media="(prefers-color-scheme: dark)" srcset="docs/readme/relax-narrow-dark.svg"><img src="docs/readme/relax-narrow-light.svg" width="100%" align="absbottom" alt=""></picture><picture><source media="(max-width: 543px), (min-width: 768px) and (max-width: 860px), (min-width: 1131px)" srcset="docs/readme/hide.svg" width="0" height="0"><source media="(prefers-color-scheme: dark)" srcset="docs/readme/relax-mid-dark.svg"><img src="docs/readme/relax-mid-light.svg" width="100%" align="absbottom" alt=""></picture><picture><source media="(max-width: 1130px)" srcset="docs/readme/hide.svg" width="0" height="0"><source media="(prefers-color-scheme: dark)" srcset="docs/readme/relax-wide-dark.svg"><img src="docs/readme/relax-wide-light.svg" width="100%" align="absbottom" alt="動く図。左は極板2枚のあいだの硫酸の濃さ、右は端子電圧。10Aを30分流して止めると、電圧は12.14Vから12.41Vへ、53分かけてゆっくり戻る。"></picture></a>

10Aを30分流して止めると、端子電圧は12.07Vから12.14Vへ跳ね上がる。
そこから落ち着く先（OCV）の12.41Vにほぼ戻るまで、53分かかる。
そのあいだに、極板のあいだの硫酸のむらは左右にならされ、上下の差は残る。
どれも教育用モデルの計算で、実測ではない。

**触ってみる**: [3Dシミュレーター](https://harukikiya.github.io/pbacid-lab/simulator.html) ／
[6つの現象](https://harukikiya.github.io/pbacid-lab/patterns.html) ／ [WebGPUで見る](https://harukikiya.github.io/pbacid-lab/gpu/index.html) ／
[すべてのページ](https://harukikiya.github.io/pbacid-lab/)

<details><summary>図の数字と、もとにした計算</summary>

| 時刻 | 端子電圧 | 比重の差（左右） | 比重の差（上下） |
|---|---|---|---|
| 流す前 | 12.56V | 0.000 | 0.000 |
| 止めた直後 | 12.14V | 0.044 | 0.036 |
| 60分後 | 12.41V | 0.000 | 0.037 |

- 左右は負極の横と真ん中、上下は下の端と上の端の、比重の平均の差。
- 「ほぼ戻る」は、OCVとの差が5mVより小さくなるまで。
- 電圧は `cell.rs`、硫酸の濃さは `volume.rs`（奥行き1マスの断面）で計算した。
  描くのは `crates/pbacid-core/examples/readme_figures/`。
- 図の横幅は、実際の極板のあいだよりずっと広げてある。
- 電圧の戻りと左右のむらが同じくらいの速さで落ち着くのは、モデルがどちらにも時定数15分を置いているため。
  実物の戻り方が、硫酸のむらだけで決まるとは限らない。
- `web/simulator.html` は、濃さの差に合わせて時定数を伸ばすので、戻るまでがもう少し長い。

</details>

- 原型: Museが構築（2026-12-25）
- 育成: Claude Code（写経・改造しながら学ぶ前提）
- 公開: GitHub Pages（原理ドキュメント＋3Dシミュレーター＋cargo doc）

## 何が見えるか

- **OCVへの収束**: クランキングや充放電を止めた後、端子電圧が分極緩和とともに
  開回路電圧（OCV）へ漸近する過程。放電後は下から、充電後は上から収束する。
- **硫酸濃度分布**: 電極間の拡散・成層化をWebGPUコンピュートで計算し3D表示。
- **車載シナリオ**: クランキング150A、補充電、暗電流30mA、休止後OCVによるSOC推定。
- **WebGPUで見る鉛蓄電池**: 電解液を数十万マスの立体のまま計算し、好きな所で切って
  濃さの偏りを見る。もう1つは、気温と最初の残量だけが違う26万台を1年ぶん計算し、
  始動できる境目を地図にする。季節の気温と劣化を入れて10年続け、何年目の冬に始動
  できなくなるかを見る地図もある。
- **残量の推定くらべ**: シミュレーターを正解役にして、4つの推定（電流の積算、休んだ電圧で
  直す、オブザーバ、EKF）を競わせる。センサーのずれや電池の古さを変えた6.6万台で、
  どの推定がどんな条件で外れるかを地図にする。
- **6つの現象**: 寒い朝の始動、暗電流の放置、ちょい乗り、サルフェーション、成層化、
  弱いセル。1つの現象に絞り、条件を変えると結果がその場で変わる。

<a href="https://harukikiya.github.io/pbacid-lab/patterns.html"><picture><source media="(min-width: 544px) and (max-width: 767px), (min-width: 861px)" srcset="docs/readme/hide.svg" width="0" height="0"><source media="(prefers-color-scheme: dark)" srcset="docs/readme/weak-cell-narrow-dark.svg"><img src="docs/readme/weak-cell-narrow-light.svg" width="100%" align="absbottom" alt=""></picture><picture><source media="(max-width: 543px), (min-width: 768px) and (max-width: 860px), (min-width: 1131px)" srcset="docs/readme/hide.svg" width="0" height="0"><source media="(prefers-color-scheme: dark)" srcset="docs/readme/weak-cell-mid-dark.svg"><img src="docs/readme/weak-cell-mid-light.svg" width="100%" align="absbottom" alt=""></picture><picture><source media="(max-width: 1130px)" srcset="docs/readme/hide.svg" width="0" height="0"><source media="(prefers-color-scheme: dark)" srcset="docs/readme/weak-cell-wide-dark.svg"><img src="docs/readme/weak-cell-wide-light.svg" width="100%" align="absbottom" alt="動く図。左は6つのセルの残量、右は端子電圧。容量60%のセルが1つあると120分で終わり、全部健康なら196分もつ。"></picture></a>

「弱いセル」の例。6つのうち1つだけ容量が60%だと、10Aを流し続けて120分で終わる。
全部健康なら196分なので、39%短い。ほかの5つには残り40%あるのに、もう使えない。
終わる30分前でも、健康な電池との電圧の差は0.06Vしかなく、端子電圧だけでは気づきにくい。
計算は `patterns/weak_cell.rs`。

## 構成

```text
crates/pbacid-core/   Rustモデル本体（ゼロ依存）
  src/patterns/       現象を1つに絞った計算（6つ、patterns.html の参照実装）
  src/volume.rs       立体の電解液（app の見方1の参照実装）
  src/fleet.rs        電池の大群（app の見方2の参照実装）
  src/fleet/winters.rs   大群に季節と劣化を足し、10年続ける（同じ見方の「何年目の冬まで」）
  src/fleet/places.rs    日本の7か所の季節の気温（気象庁の平年値）
  src/estimate/       残量の推定くらべ（app の見方3の参照実装）
  src/measured.rs     公開データに合わせた係数の組と、実測とのずれ
  src/measured/crank.rs  始動の200Aと気温の効きを、実測に合わせる
  src/measured/rated.rs  寒さの式を、始動用36機種の公称値で確かめる
  src/measured/spread.rs 条件を2000通り振って、始動の実測と統計で比べる
  src/measured/page.rs   web/measured.html と web/spread.html に埋める数字を作る
  data/               公開データの抜き書き（出典とライセンスは data/README.md）
  src/acid.rs         硫酸の抵抗率と気温（寒さの式の土台になる、1934年の測定）
  src/cell.rs         SOC・OCV曲線・内部抵抗・Peukert・分極緩和（OCV収束）
  src/diffusion.rs    電極間2D拡散グリッド（CPU参照実装、成層化含む）
  tests/              結合テスト（勾配とτを連動させたときの収束）
  examples/           CLIデモ（クランキング→OCV収束、推定器の調整など）
  examples/readme_figures/  このREADMEの動く図を計算から作る
crates/pbacid-wasm/   Rustの計算をブラウザから呼ぶ窓口（計算は書かない）
app/                  WebGPUで見る鉛蓄電池（TypeScript＋WGSL＋Vite、読む順番は app/README.md）
web/                  GitHub Pages用静的サイト（1ファイルずつ完結）
  index.html          入口（原理の要点）
  simulator.html      WebGPU拡散＋3D表示＋電圧カーブ（JSフォールバック付き）
  patterns.html       6つの現象を1つずつ触る（JSのみ、計算は patterns/ と同じ式）
  measured.html       実測と比べる（数字はRustで計算済み）
  spread.html         条件を2000通り振って、始動の実測と統計で比べる（同上）
docs/principles.md    原理ドキュメント
docs/readme/          このREADMEの図（readme_figures が書き出す。手で直さない）
.github/workflows/    cargo test → cargo doc → app のビルド → Pagesデプロイ
```

## ローカル実行

```sh
cargo test                       # ユニットテスト＋doctest
cargo run --example cranking_ocv # CLIデモ
cargo run --example patterns     # CLIデモ（6つの現象の要点）
cargo run --release --example tune_estimators  # 推定器の調整を選んだ表
cargo run --release --example winters  # 何年目の冬に始動できなくなるかの表
cargo run --example measured     # CLIデモ（実測とのずれと、合わせた係数）
cargo run --example measured_page  # web/measured.html に埋める数字を1行で書き出す
cargo run --release --example spread  # 条件を2000通り振った、始動の実測との比べの表
cargo run --release --example spread_page  # web/spread.html に埋める数字を1行で書き出す
cargo run --example readme_figures  # docs/readme/ の動く図を作り直す
cargo doc --open                 # APIドキュメント
python3 -m http.server -d web    # シミュレーター（http://localhost:8000）

# WebGPUの画面（最初の1回だけ上の2行）
rustup target add wasm32-unknown-unknown
(cd app && npm install)
(cd app && npm run dev)          # http://localhost:5173
(cd app && npm test)             # GPUの計算をRustと突き合わせる
```

## 学習ロードマップ（読む順番）

1. `docs/principles.md` — 反応式、OCVとSOC、緩和、Peukert、成層化、車載シナリオ表
2. `crates/pbacid-core/src/lib.rs` — クレート全体像と前提・省略
3. `crates/pbacid-core/src/cell.rs` — 端子電圧の分解 `V = OCV − I·R − V_pol`、
   2成分分極（速い/遅い）の緩和。テスト `terminal_voltage_converges_to_ocv_after_stop` が主題
4. `crates/pbacid-core/src/diffusion.rs` — 陽解法FTCS、ノイマン境界、浮力移流による成層化
5. `web/simulator.html` — 同じ式のJS版とWebGPUコンピュート版。CPU参照実装との対応を見る
6. `crates/pbacid-core/src/patterns/` と `web/patterns.html` — 現象ごとに1ファイル。
   `cold_crank` → `parked` → `short_trips` → `sulfation` → `weak_cell` → `stratification` の
   順がやさしい。Rustを1つ写したら、JSの同じ名前の節を写して数字を見比べる
7. `app/` — 計算（Rust）、GPU（WGSL）、画面（TypeScript）を別のファイルに分けた版。
   `app/README.md` の順に読む
8. `crates/pbacid-core/src/estimate/` — 残量の推定。`mod.rs` の先頭に、読む順番と全体の図がある。
   `truth.rs`（正解役）→ `belief.rs`（推定器が信じている電池）の違いをつかんでから、
   `coulomb` → `rest_ocv` → `observer` → `kalman` と、短い順に写す
9. `crates/pbacid-core/src/measured.rs` — 実測データから係数を求める。`cell.rs` の
   「二段の回復」を、逆向きにたどって抵抗と時定数を出す。続けて `measured/crank.rs` を
   読むと、同じ考え方で、始動の抵抗と気温の効きが出る。結果の図は `web/measured.html`。
   最後に `measured/spread.rs` で、分からない条件を振って、外れが条件のせいか式のせいかを
   見分ける。結果の図は `web/spread.html`
10. 発展課題（下記TODO）から1つ選んで実装する

## Claude Codeへの引き継ぎメモ

### 前提（事実）

- 対象は車載12V系（6セル）。電圧表示は12V系基本、セル単体値併記。
- 教育用モデル。既定の係数の大きさは典型オーダーで、実測値ではない。拡散は無次元スケーリング。
- 電池ごとに実測へ合わせた係数は、`measured.rs` に別の組として置く。既定値とは混ぜない。
  既定に取り入れたのは、大きさによらない形だけ（寒さで何倍になるか、分極がどの電流から鈍るか）。
- 寒さの式を使う所は3か所ある。Rustの `cell.rs` と、`web/simulator.html`、`web/patterns.html` の
  JS（`acidRatio`）。分極の `asinh` も同じ。変えるときは3か所そろえる。`app/` は係数を
  Rustから受け取るので、WGSLの式の形だけをそろえる。
- 劣化の速さ（25℃で90日、10℃で2倍）は仮定のまま。寿命の統計（平均55か月）には合わせず、
  桁が合うかを確かめるのに使った。合わせて決め直すなら、確かめに使える別のデータが要る。
- 低温での充電の入りにくさ（`short_trips.rs` の `COLD_CHARGE_PER_C`、1℃あたり0.034）は、抵抗とは
  別の仮定として残した。始動の測定は、充電については何も言わないため。
- `web/measured.html` と `web/spread.html` は、Rustで計算した数字を描くだけ。式は書かず、数字は
  `measured_page` と `spread_page` の出力で置きかえる。ずれたらテストが失敗する。
- このREADMEの図と、図のそばの文の数字も、Rustの計算から作る。式を変えたら `readme_figures` で作り直す。
  ずれたらテスト（`tests/readme_figures.rs`）が失敗する。
- `measured/spread.rs` で振る幅は、係数を合わせるのに使った30回、流す前の電圧、文献だけから
  決める。比べる相手（流した後の電圧）に合うように幅を動かさない。容量の±10%だけは仮定。
- Rustコアはゼロ依存を維持する方針（学習しやすさ・将来のWASM化のため）。
- `web/` は単一HTML・外部依存なし。`app/` は役割ごとにファイルを分け、Viteでまとめる。
  動くときに読み込む外部のコードはどちらにもない（`app/` の依存は開発用だけ）。
- 新しい計算はRustに書き、`app/` からWASMで呼ぶ。WGSLには同じ式を書き、係数はRustから渡す。
  両方の値が合うことを `npm test` で確かめる。
- WebGPU不可時は、`web/` はJS、`app/` はWASMで計算し、代わりの表示と方式バッジを出す。
- 表示モード切替（端末/ライト/ダーク）付き、黄色は使わない。

### 禁止事項

- 係数や物理量を「実測値」「製品仕様」のように書かない。根拠のない数値を足さない。
- モデルの前提・省略事項の明記を消さない。
- 推定器に、正解役だけが知っていること（ほんとうの容量、表面電荷など）を渡さない。
- テストを弱めて通す変更をしない。物理的妥当性（単調性・保存則・収束）を守る。

### TODO（育成候補、優先順）

`app/` では1と3が済んでいる。`web/` の `simulator.html` と `patterns.html` は、JSに
同じ式を置いたまま。

1. **WASM連携**: Rustコアを `wasm32-unknown-unknown` の素のcdylib＋手書きグルーで
   Web側から呼ぶ（wasm-bindgen導入は要否を検討してから）。原型ではJSに同じ式を置いた。
2. （対応済み）拡散グリッドの勾配指標と緩和時定数τの連動。
   `DiffusionGrid::relaxation_tau_s` で求め、`Battery::set_relaxation_tau_s` に渡す。
   画面で連動するのは `web/simulator.html` だけ。`app/` と `patterns.html` のτは固定のまま。
3. WebGPU側で成層化もコンピュート化（現状は拡散のみGPU、成層化はJS）。
4. 実測データとの比較: `measured.rs` に、密閉型17Ahの放電と休止、車載AGM 92Ahの抵抗の表、
   始動用15Ahの200A・3秒、36機種の公称値を入れ、寒さと分極の式を直した。残りは、−15℃より
   下の測定、45Ah級の測定、残量で抵抗が増える式（実測は50%までほとんど変わらない）、充電の測定。
5. サルフェーションと容量劣化: `patterns/sulfation.rs` に簡易モデルを入れ、走行の計算への
   組み込みは `fleet/winters.rs` で済ませた。残りは、硬くなる時定数を実測に合わせることと、
   格子の腐食（いつも満充電の電池にも寿命が来る理由）を足すこと。
6. セル間ばらつき: `patterns/weak_cell.rs` に放電側を入れた。
   残りは、充電を繰り返したときのバランス崩れ。
7. `web/simulator.html` の格子は、長く放電すると比重がマイナスになる（硫酸の出入りが
   SOCと無関係なため）。`app/` の見方1は別の式なので、水を下回らない。
8. 残量の推定（`estimate/`）: 気温の変化、電流計の倍率のずれ、測る値の刻み、満充電を見つけて
   100%に合わせ直す処理を足す。いまは推定器に正解と同じOCVの直線と分極の式を渡しているので、
   これも別の近似に置きかえると、実物に近い外れになる。

## ライセンス

MIT（LICENSE参照）。`crates/pbacid-core/data/` の実測データは、出典ごとの条件に従う
（同じフォルダの README.md）。
`crates/pbacid-core/src/fleet/places.rs` の気温は、気象庁ホームページの平年値を加工して作った。

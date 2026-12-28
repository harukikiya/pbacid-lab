# 実測データ

`src/measured.rs` が読む、公開データの抜き書き。元のファイルは大きいので、突き合わせに要る
行だけを残した。値は変えていない（丸めた桁は下に書いた）。

## bboxx-17ah — 密閉型（VRLA）12V 17Ah の放電と休止

- 元: Valentin Sulzer「faster-lead-acid」<https://github.com/valentinsulzer/faster-lead-acid> の `inputs/`
- 論文: Sulzer ほか, Faster Lead-Acid Battery Simulations from Porous-Electrode Theory: Part I
  <https://doi.org/10.1149/2.0301910jes>（電池は「17 Ah BBOXX Solar Home battery」）
- ライセンス: BSD 3-Clause（同じフォルダの `LICENSE`）
- 種類: 太陽光の家庭用電源に使う密閉型。**車の始動用ではない**

| ファイル | 中身 | 条件 |
|---|---|---|
| `gitt_battery2.csv` | 0.85Aで1時間放電し2時間休む、を空になるまで繰り返す | 電池2。係数を合わせるのに使う |
| `gitt_battery1.csv` | 同じ試験。21回目で放電をやめた | 電池1。確かめ用 |
| `gitt_rest.csv` | 上の2つの、休止2時間後の電圧とオーム抵抗 | 抵抗はインピーダンス測定で虚部が0になる点 |
| `constant_current.csv` | 3.0 / 2.5 / 2.0 / 1.5 / 1.0 / 1.0 / 0.5A の放電（run 1〜7） | 別の1個。18〜26℃。確かめ用 |

間引き方: 電流を切り替えた直後は10秒ごと、そのあとは5分ごと（定電流放電は10分ごと）。
`current_a` は前の行からその行までに流れた電流で、放電を正にした。インピーダンス測定の
10分間は除いた。GITTの気温は元のファイルに記録がない。

## epa-agm-92ah — 車載AGM 12V 92Ah のパルス放電

- 元: Lee ほか, Modeling and Validation of 12V Lead-Acid Battery for Stop-Start Technology,
  SAE 2017-01-1211 の付録 表1〜5。米国環境保護庁（EPA）がPDFを公開している
  <https://www.epa.gov/sites/default/files/2017-06/documents/sae-2017-01-1211-modeling-validation-of-12v-lead-acid-battery-for-stop-start-technology.pdf>
- 権利: 本文に「米国政府の著作物で、著作権の保護を受けない。外国の著作権は及ぶことがある」とある
- 種類: アイドリングストップ車の交換用（Duracell SLI49AGM）

`discharge_pulse.csv` は、10秒の放電パルスから論文の著者が求めた、オーム抵抗 `r_s`、
短い側と長い側の分極の抵抗 `r_st` `r_lt` と容量 `c_st` `c_lt`。**電圧の波形そのものではない**。
時定数は抵抗×容量。付録の表は気温に触れていない。表から手で書き写した。

## cvut-15ah — 始動用 12V 15Ah の、200A・3秒のパルス放電

- 元: Tomas Finsterle, Jan Kasper, Šárka Paušová, Karel Bouzek
  「Dataset for Suitability of Sodium-Ion Based Battery Pack as a Cold-Start Alternative to a
  Conventional 12V/15Ah Lead Acid Starter Battery」（チェコ工科大学）
  <https://doi.org/10.5281/zenodo.17459188>
- ライセンス: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。下の間引きを加えた
- 種類: 始動用。シミュレーターが想定する45Ahより小さく、200Aは容量のわりに大きい電流

`pulses.csv` は、鉛蓄電池の5ファイル（`VZ1_044_021_CVUT_D_00011`〜`00015`）を1回1行にしたもの。

| 列 | 中身 |
|---|---|
| `temp_c` | 気温の条件（℃）。00011から順に −15、−5、5、15、25℃ |
| `pulse` | その気温で何回目か |
| `ah_before` | その回より前に出た電気の量（Ah） |
| `rest_v` | 流す直前の電圧（V）。5分休んだ後（1回目だけは試験の始めから30秒後） |
| `load_0.1s` 〜 `load_3s` | 流し始めてからの電圧（V） |
| `after_1s` 〜 `after_300s` | 止めてからの電圧（V） |

- 電流は200.0〜200.1Aで一定なので、列にしていない。
- 途中で約8.4Vまで下がり、3秒流せずに止まった16回は除いた（171回のうち155回を残した）。
- 流し始めの0秒の値は除いた。電流が立ち上がる途中で、値がばらつく。
- 測った順は25、−5、−15、5、15℃（2025年8月18〜24日）。同じ電池なら、25℃は最も新しい状態。
- 25℃では、200Aで合わせて8.83Ah出した後、充電で9.17Ah戻している。

## odyssey-rated — 始動用AGM 36機種の、気温3つでの始動電流（公称値）

- 元: ODYSSEY Battery Specifications（EnerSys）
  <https://www.odysseybattery.com/odyssey-battery-specifications/>（2026年12月28日に閲覧）
- 記号の意味: 同社のFAQ <https://eu.odysseybattery.com/faqs/>。どれも30秒流して7.2Vを保てる電流で、
  HCAは27℃、MCAは0℃、CCAは−18℃
- 種類: 極板の薄い密閉型（AGM）、8〜220Ah。**メーカーの公称値で、測定そのものではない**

`cranking_amps.csv` は、容量（20時間率、Ah）と3つの電流（A）だけを書き写したもの。端子の形だけが
違うなど、4つの数が全部同じ機種は1つにまとめた。寒さの式の確かめに使い、係数を決めるのには
使っていない。

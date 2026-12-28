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

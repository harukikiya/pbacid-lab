// 「この端末で確かめる」: いま使っているGPUの計算を、Rustの計算と突き合わせる。
// 同じ比べ方を npm test でも使う。
//
// npm test が動かすのは、Chromeと同じ実装のGPU。Safariは別の実装なので、iPhoneで正しく
// 計算できているかは、iPhoneの上で比べるしかない。そのための入口がこのボタン。

import { compareRace } from "./estimate/compare";
import { compareFleet } from "./fleet/compare";
import { $ } from "./ui";
import { ALL_MOVES, compareVolume } from "./volume/compare";
import { compareWinters } from "./winters/compare";

/** ボタンに働きを付ける。WebGPUがなければ、比べる相手がないので何もしない。 */
export function startCheck(device: GPUDevice | null) {
  const button = $<HTMLButtonElement>("check");
  if (!device) return;
  button.onclick = async () => {
    button.disabled = true;
    $("check-result").textContent = "計算しています…";
    try {
      const v = await compareVolume(device, { nx: 16, ny: 56, nz: 32 }, ALL_MOVES);
      const f = await compareFleet(device, { size: 256, coldC: -30, hotC: 40, lowSoc: 0.2, highSoc: 1 });
      const w = await compareWinters(device, 128);
      const e = await compareRace(device, 24);
      // 合格の線は npm test と同じ
      const good = v.worst < 1e-4 && f.different / f.batteries < 0.001
        && w.different / w.batteries < 0.005 && w.yearChanged / w.batteries < 0.0005
        && e.different / e.values < 0.001 && e.mean < 2e-5;
      $("check-result").textContent = [
        good ? "一致しました。" : "ずれがあります。",
        `電解液: ${v.steps}刻み進めて、比重の差は最大${v.worst.toFixed(7)}（濃さの幅は${v.spread.toFixed(3)}）。`,
        `地図: ${f.batteries.toLocaleString("ja-JP")}台のうち、日数が違ったのは${f.different}台。`,
        `何年目の冬か: ${w.batteries.toLocaleString("ja-JP")}台のうち、日数が違ったのは${w.different}台、年まで違ったのは${w.yearChanged}台。`,
        `残量の推定: ${e.values.toLocaleString("ja-JP")}個の外れのうち、0.1ポイントより違ったのは${e.different}個。`,
      ].join("");
    } catch (e) {
      $("check-result").textContent = `確かめられませんでした: ${(e as Error).message}`;
    }
    button.disabled = false;
  };
}

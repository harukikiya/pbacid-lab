// 「この端末で確かめる」: いま使っているGPUの計算を、Rustの計算と突き合わせる。
// 同じ比べ方を npm test でも使う。
//
// npm test が動かすのは、Chromeと同じ実装のGPU。Safariは別の実装なので、iPhoneで正しく
// 計算できているかは、iPhoneの上で比べるしかない。そのための入口がこのボタン。

import { $ } from "./ui";
import { ALL_MOVES, compareVolume } from "./volume/compare";

/** ボタンに働きを付ける。WebGPUがなければ、比べる相手がないので何もしない。 */
export function startCheck(device: GPUDevice | null) {
  const button = $<HTMLButtonElement>("check");
  if (!device) return;
  button.onclick = async () => {
    button.disabled = true;
    $("check-result").textContent = "計算しています…";
    try {
      const v = await compareVolume(device, { nx: 16, ny: 56, nz: 32 }, ALL_MOVES);
      // 合格の線は npm test と同じ
      const good = v.worst < 1e-4;
      $("check-result").textContent = [
        good ? "一致しました。" : "ずれがあります。",
        `電解液: ${v.steps}刻み進めて、比重の差は最大${v.worst.toFixed(7)}（濃さの幅は${v.spread.toFixed(3)}）。`,
      ].join("");
    } catch (e) {
      $("check-result").textContent = `確かめられませんでした: ${(e as Error).message}`;
    }
    button.disabled = false;
  };
}

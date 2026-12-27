// 「この端末で確かめる」: いま使っているGPUの計算を、Rustの計算と突き合わせる。
// 同じ比べ方を npm test でも使う。

import { compareFleet } from "./fleet/compare";
import { $ } from "./ui";
import { ALL_MOVES, compareVolume } from "./volume/compare";

export function startCheck(device: GPUDevice | null) {
  const button = $<HTMLButtonElement>("check");
  if (!device) return;
  button.onclick = async () => {
    button.disabled = true;
    $("check-result").textContent = "計算しています…";
    try {
      const v = await compareVolume(device, { nx: 16, ny: 56, nz: 32 }, ALL_MOVES);
      const f = await compareFleet(device, { size: 256, coldC: -30, hotC: 40, lowSoc: 0.2, highSoc: 1 });
      const good = v.worst < 1e-4 && f.different / f.batteries < 0.001;
      $("check-result").textContent = [
        good ? "一致しました。" : "ずれがあります。",
        `電解液: ${v.steps}刻み進めて、比重の差は最大${v.worst.toFixed(7)}（濃さの幅は${v.spread.toFixed(3)}）。`,
        `地図: ${f.batteries.toLocaleString("ja-JP")}台のうち、日数が違ったのは${f.different}台。`,
      ].join("");
    } catch (e) {
      $("check-result").textContent = `確かめられませんでした: ${(e as Error).message}`;
    }
    button.disabled = false;
  };
}

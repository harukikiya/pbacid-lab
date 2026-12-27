// 等高線の数字と、選んだ1台のグラフ。文字は絵に描かず、HTMLとSVGで重ねる。
// GPUで文字を描くのは手間がかかるうえ、HTMLなら拡大してもぼやけず、色も表示モードに合う。

import type { Core, Morning } from "../core";
import { DAYS } from "./engine";

/** 等高線を引く日数。draw.wgsl の LEVELS と同じ。 */
const LEVELS = [1, 10, 20, 30, 60, 180, 365];

/**
 * 等高線の数字を、右よりの1列に沿って置く。
 *
 * 線の場所はGPUの中にしかないが、知りたいのは1列の7か所だけ。GPUから全部を読み戻さず、
 * その場所の電池だけをRustで計算し直して探す。
 */
export function placeLabels(box: HTMLElement, core: Core, size: number) {
  const x = Math.round(size * 0.86);
  let last = Infinity;
  // 上から順に置き、近すぎる数字は飛ばす。線が重なる所では、長くもつほうの数字が残る
  box.replaceChildren(...LEVELS.toReversed().flatMap((level) => {
    // 残量が多いほど長くもつので、二分探索で線の高さが分かる。
    // 512段でも、調べるのは10台ほどで済む。終わったとき lo は、level 日以上もつ最初の段
    let [lo, hi] = [0, size];
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (core.failDay(x, mid) >= level) hi = mid;
      else lo = mid + 1;
    }
    const height = (lo / size) * 100;
    if (lo >= size || last - height < 6) return []; // 線がない、または前の数字と近すぎる
    last = height;
    const label = document.createElement("span");
    label.textContent = level === 1 ? "今日まで" : level === DAYS ? "1年" : `${level}日`;
    label.style.bottom = `${height}%`;
    return [label];
  }));
}

/**
 * 朝ごとの始動の電圧のグラフ（SVGの中身）。`pass` は合否の目安 (V)、`width` は幅 (px)。
 *
 * SVGは図形を文字で書く形式。`M x y` で始点へ動き、`L x y` で直線を引き、`H x` で横に引く。
 */
export function historyChart(mornings: Morning[], pass: number, width: number) {
  // まわりの余白と、全体の高さ (px)
  const [left, right, top, bottom, height] = [44, 8, 12, 24, 150];
  const volts = mornings.map((m) => m.volt);
  // 縦の範囲は、線と目安の両方が入るように決める。空に近いと電圧が極端に下がり、
  // ほかの日の差がつぶれて見えなくなるので、下は6Vの少し下で打ち切る
  const [min, max] = [Math.max(6, Math.min(pass, ...volts)) - 0.2, Math.max(pass, ...volts) + 0.2];
  // 値を画面の位置に直す関数。画面の y は下向きに増えるので、大きい電圧ほど小さい y にする
  const x = (day: number) => left + ((width - left - right) * day) / (mornings.length - 1);
  const y = (v: number) => top + ((height - top - bottom) * (max - Math.max(v, min))) / (max - min);
  const path = volts.map((v, d) => `${d ? "L" : "M"}${x(d).toFixed(1)} ${y(v).toFixed(1)}`).join("");
  const text = (tx: number, ty: number, anchor: string, s: string) =>
    `<text x="${tx}" y="${ty}" text-anchor="${anchor}">${s}</text>`;
  return `<svg viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">
    <path class="pass" d="M${left} ${y(pass)}H${width - right}"/>
    <path class="volt" d="${path}"/>
    ${text(left - 6, y(pass) + 5, "end", `${pass.toFixed(1)}V`)}
    ${text(left - 6, y(volts[0]) + 5, "end", Math.abs(y(volts[0]) - y(pass)) > 16 ? `${volts[0].toFixed(1)}V` : "")}
    ${text(left, height - 6, "start", "0日目")}
    ${text(width - right, height - 6, "end", `${mornings.length - 1}日目`)}
  </svg>`;
}

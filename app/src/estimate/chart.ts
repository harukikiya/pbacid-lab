// 選んだ1台の2週間を、線のグラフ（SVG）にする。SVGの書きかたは ../fleet/labels.ts の説明を参照。
//
// 4つの推定を全部重ねると、2ポイントほどの差しかない線が重なって見分けられない。
// そこで、ほんとうの残量と、選んだ推定1つだけを描く。

import type { RacePoint } from "../core";
import { DAYS } from "./engine";

/** まわりの余白と、全体の高さ (px)。 */
const [LEFT, RIGHT, TOP, BOTTOM, HEIGHT] = [44, 8, 10, 24, 170];

/**
 * グラフの中身。`today` は地図で見ている日（0から）で、薄い帯で示す。
 * `cursor` は、さわっている所の番号。なければ null。
 */
export function socChart(
  points: RacePoint[], method: number, today: number, cursor: number | null, width: number,
) {
  const values = points.flatMap((p) => [p.truth, p.guesses[method]]);
  // 縦の範囲は10ポイントきざみに広げる。目盛りが切りのよい数になり、線も端に張りつかない
  const low = Math.max(0, Math.floor(Math.min(...values) * 10) / 10);
  const high = Math.min(1, Math.max(low + 0.1, Math.ceil(Math.max(...values) * 10) / 10));
  const x = (day: number) => LEFT + ((width - LEFT - RIGHT) * day) / DAYS;
  const y = (soc: number) => TOP + ((HEIGHT - TOP - BOTTOM) * (high - soc)) / (high - low);
  const path = (value: (p: RacePoint) => number) =>
    points.map((p, i) => `${i ? "L" : "M"}${x(p.day).toFixed(1)} ${y(value(p)).toFixed(1)}`).join("");
  const text = (tx: number, ty: number, anchor: string, s: string) =>
    `<text x="${tx}" y="${ty}" text-anchor="${anchor}">${s}</text>`;
  const scale = [low, (low + high) / 2, high].map((soc) =>
    `<path class="grid" d="M${LEFT} ${y(soc)}H${width - RIGHT}"/>` +
    text(LEFT - 6, y(soc) + 5, "end", `${Math.round(soc * 100)}%`)).join("");
  const at = cursor === null ? "" : points[cursor];
  return `<svg viewBox="0 0 ${width} ${HEIGHT}" width="${width}" height="${HEIGHT}">
    <rect class="day" x="${x(today)}" y="${TOP}" width="${x(1) - x(0)}" height="${HEIGHT - TOP - BOTTOM}"/>
    ${scale}
    <path class="truth" d="${path((p) => p.truth)}"/>
    <path class="guess" d="${path((p) => p.guesses[method])}"/>
    ${at && `<path class="cursor" d="M${x(at.day)} ${TOP}V${HEIGHT - BOTTOM}"/>`}
    ${text(LEFT, HEIGHT - 6, "start", "木曜の0時")}
    ${text(x(7), HEIGHT - 6, "middle", "1週間")}
    ${text(width - RIGHT, HEIGHT - 6, "end", "2週間")}
  </svg>`;
}

/** 横の位置 (px) に近い記録の番号。記録はほぼ等間隔なので、割合で見当がつく。 */
export function nearest(points: RacePoint[], px: number, width: number) {
  const day = ((px - LEFT) / (width - LEFT - RIGHT)) * DAYS;
  let best = 0;
  for (let i = 1; i < points.length; i++) {
    if (Math.abs(points[i].day - day) < Math.abs(points[best].day - day)) best = i;
  }
  return best;
}

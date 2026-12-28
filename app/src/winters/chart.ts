// 選んだ1台の、10年ぶんのグラフ（SVGの中身）。
//
// 縦は「合否の目安までの余裕」。始動の電圧そのものを描くと、目安も季節で上下するので、
// どこで割り込んだかが読みにくい。引き算してしまえば、0の線を下回った所が答えになる。

import type { WeekPoint } from "../core";
import { YEARS } from "./engine";

/** `weeks` は週ごとの経過（切れた週で終わる）、`failed` は切れたか、`width` は幅 (px)。 */
export function marginChart(weeks: WeekPoint[], failed: boolean, width: number) {
  const [left, right, top, bottom, height] = [40, 10, 14, 24, 160];
  const high = Math.ceil(Math.max(...weeks.map((w) => w.margin)) * 2) / 2; // 0.5V刻みに切り上げる
  // 1年目だけで切れても線が見えるように、横の幅は切れた年の終わりまで（短くても2年ぶん）
  const years = Math.min(YEARS, Math.max(2, Math.ceil(weeks.length / 52)));
  const x = (week: number) => left + ((width - left - right) * week) / (years * 52);
  const y = (v: number) => top + ((height - top - bottom) * (high - Math.max(v, -0.2))) / (high + 0.2);
  const line = weeks.map((w, i) => `${i ? "L" : "M"}${x(i).toFixed(1)} ${y(w.margin).toFixed(1)}`).join("");
  const text = (tx: number, ty: number, anchor: string, s: string) =>
    `<text x="${tx}" y="${ty}" text-anchor="${anchor}">${s}</text>`;
  // 11月から3月を薄く塗る。4月が0週なので、冬は年の7/12から12/12まで
  const winters = Array.from({ length: years }, (_, i) => {
    const [from, to] = [x((i + 7 / 12) * 52), x((i + 1) * 52)];
    return `<rect class="winter" x="${from.toFixed(1)}" y="${top}" width="${(to - from).toFixed(1)}" height="${height - top - bottom}"/>`
      + text((x(i * 52) + to) / 2, height - 6, "middle", `${i + 1}年`);
  }).join("");
  const last = weeks.length - 1;
  return `<svg viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">
    ${winters}
    <path class="pass" d="M${left} ${y(0)}H${width - right}"/>
    <path class="volt" d="${line}"/>
    ${failed ? `<circle class="end" cx="${x(last)}" cy="${y(weeks[last].margin)}" r="5"/>` : ""}
    ${text(left - 6, y(0) + 5, "end", "0V")}
    ${text(left - 6, y(high) + 5, "end", `${high.toFixed(1)}V`)}
  </svg>`;
}

// CSSで決めた色をGPUへ渡せる数にする。色の指定は style.css だけに書く。

export type Rgb = [number, number, number];

/** CSS変数の、いまの表示（ライト・ダーク）での色。各成分は0〜1。 */
export function cssColor(name: string): Rgb {
  const probe = document.createElement("i");
  probe.style.color = `var(${name})`;
  document.body.append(probe);
  const [r, g, b] = getComputedStyle(probe).color.match(/[\d.]+/g)!.map(Number);
  probe.remove();
  return [r / 255, g / 255, b / 255];
}

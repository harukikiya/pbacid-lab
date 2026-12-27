// CSSで決めた色をGPUへ渡せる数にする。色の指定は style.css だけに書く。
//
// GPUの絵はCSSの外で描かれるので、CSS変数をそのままでは使えない。色を2か所に書くと
// 片方だけ直してずれるため、CSSから読み取って渡す。

/** 赤、緑、青。各成分は0〜1（CSSは0〜255、WGSLは0〜1で色を表す）。 */
export type Rgb = [number, number, number];

/**
 * CSS変数の、いまの表示（ライト・ダーク）での色。各成分は0〜1。
 *
 * 変数の中身は `light-dark(#fff, #000)` のような文字のままなので、どちらの色になるかは
 * ブラウザに決めてもらう。見えない要素に色として付け、結果の `rgb(12, 34, 56)` を読む。
 */
export function cssColor(name: string): Rgb {
  const probe = document.createElement("i");
  probe.style.color = `var(${name})`;
  document.body.append(probe); // ページに入れないと、色が計算されない
  // 文字列から数を3つ抜き出す。末尾の ! は「null にはならない」とTypeScriptに伝える印
  const [r, g, b] = getComputedStyle(probe).color.match(/[\d.]+/g)!.map(Number);
  probe.remove();
  return [r / 255, g / 255, b / 255];
}

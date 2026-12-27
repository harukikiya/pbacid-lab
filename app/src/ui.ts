// 画面の部品を扱う小さな道具。
//
// 画面は index.html に全部書いてあり、ここでは id で探して、動きを付けるだけ。
// ReactなどのUIライブラリは使っていない。

/**
 * id で部品を探す。なければすぐに止める（綴りの間違いに早く気づくため）。
 * `$<HTMLCanvasElement>("x")` のように書くと、その種類の部品として扱える。
 */
export const $ = <T extends HTMLElement = HTMLElement>(id: string) => {
  const found = document.getElementById(id);
  if (!found) throw new Error(`#${id} がありません`);
  return found as T;
};

/**
 * 1つだけ選べるボタンの列。`<div id="..."><button data-value="...">` を想定。
 * 返す関数で、プログラムから選び直せる。
 */
export function choice(id: string, onPick: (value: string) => void) {
  const buttons = [...$(id).querySelectorAll<HTMLButtonElement>("button")];
  // aria-pressed は「押された状態」を表す属性。読み上げにも伝わり、CSSの色分けにも使う
  const mark = (value: string) => {
    for (const b of buttons) b.setAttribute("aria-pressed", String(b.dataset.value === value));
  };
  for (const b of buttons) {
    b.onclick = () => {
      mark(b.dataset.value!);
      onPick(b.dataset.value!);
    };
  }
  return mark;
}

/**
 * つまみ。`<input type=range id="x">` と、値を出す `<output id="x-value">` の組。
 *
 * `label` は値を表示の文字にする関数、`onMove` は指で動かしたときに呼ばれる関数。
 * 返す関数でプログラムから値を変えられる。そのときは `onMove` を呼ばないので、
 * つまみどうしが互いを動かし合って止まらなくなることがない。
 */
export function slider(id: string, label: (value: number) => string, onMove: (value: number) => void) {
  const input = $<HTMLInputElement>(id);
  const show = () => { $(`${id}-value`).textContent = label(input.valueAsNumber); };
  input.oninput = () => {
    show();
    onMove(input.valueAsNumber);
  };
  show();
  return (value: number) => {
    input.valueAsNumber = value;
    show();
  };
}

/**
 * キャンバスの点の数を、表示の大きさと画面の細かさに合わせる。変わったら true。
 *
 * iPhoneなどは、CSSの1pxを実際の2〜3個の点で表示する。キャンバスの点の数を
 * 合わせないと、ぼやけて見える。`maxScale` は、点が増えすぎて重くならないための上限。
 */
export function fitCanvas(canvas: HTMLCanvasElement, maxScale = 2) {
  const scale = Math.min(devicePixelRatio || 1, maxScale);
  const width = Math.max(1, Math.round(canvas.clientWidth * scale));
  const height = Math.max(1, Math.round(canvas.clientHeight * scale));
  if (canvas.width === width && canvas.height === height) return false;
  canvas.width = width;
  canvas.height = height;
  return true;
}

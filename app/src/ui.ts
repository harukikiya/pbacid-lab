// 画面の部品を扱う小さな道具。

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

/** つまみ。`<input type=range id="x">` と、値を出す `<output id="x-value">` の組。 */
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

/** キャンバスの点の数を、表示の大きさと画面の細かさに合わせる。変わったら true。 */
export function fitCanvas(canvas: HTMLCanvasElement, maxScale = 2) {
  const scale = Math.min(devicePixelRatio || 1, maxScale);
  const width = Math.max(1, Math.round(canvas.clientWidth * scale));
  const height = Math.max(1, Math.round(canvas.clientHeight * scale));
  if (canvas.width === width && canvas.height === height) return false;
  canvas.width = width;
  canvas.height = height;
  return true;
}

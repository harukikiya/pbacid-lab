// WebGPUが使えないときの代わり。立体はあきらめて、切り口だけを平らな絵で見せる。
//
// 計算はRust（WASM）、絵は昔からある2Dのキャンバス。1マスを1画素とした小さな絵を作り、
// 引きのばして貼る。引きのばすときに、マスの間はブラウザがなめらかにつなぐ。

import type { Rgb } from "../colors";
import type { Shape } from "../core";
import { BOX } from "./camera";
import type { Look } from "./renderer";

/** 切り口を1枚描く。`level` は平均の「比重 − 1」で、この値がまん中の色になる。 */
export function drawSlice(
  canvas: HTMLCanvasElement, acid: Float32Array, shape: Shape, level: number, look: Look,
) {
  const { nx, ny, nz } = shape;
  const { axis, at } = look.cut;
  // 切る軸の、何番目のマスを見せるか。at が1のときに外へ出ないよう、上限を付ける
  const layer = Math.min([nx, ny, nz][axis] - 1, Math.floor(at * [nx, ny, nz][axis]));
  // 切り口の横と縦に、どの向きを置くか（0=x、1=y、2=z）。
  // 極板と平行（x を固定）なら 横z・縦y、上から（y を固定）なら 横x・縦z、手前から（z を固定）なら 横x・縦y
  const [across, down] = ([[2, 1], [0, 2], [0, 1]] as const)[axis];
  const [w, h] = [[nx, ny, nz][across], [nx, ny, nz][down]];
  const image = new ImageData(w, h);
  for (let row = 0; row < h; row++) {
    for (let col = 0; col < w; col++) {
      const cell = [0, 0, 0];
      cell[axis] = layer;
      cell[across] = col;
      cell[down] = h - 1 - row; // 絵は上から並ぶので、高さをひっくり返す
      const [x, y, z] = cell;
      // 平均との差を、色の幅を1とした値にする（draw.wgsl の richness と同じ）
      const r = (acid[(z * ny + y) * nx + x] - level) / look.range;
      image.data.set([...tint(r, look.colors).map((v) => v * 255), 255], (row * w + col) * 4);
    }
  }
  // 小さなキャンバスにそのまま置いてから、大きなキャンバスへ引きのばす。
  // putImageData には大きさを変える働きがないため
  const small = Object.assign(document.createElement("canvas"), { width: w, height: h });
  small.getContext("2d")!.putImageData(image, 0, 0);

  const g = canvas.getContext("2d")!;
  g.fillStyle = `rgb(${look.colors.ground.map((v) => v * 255)})`;
  g.fillRect(0, 0, canvas.width, canvas.height);
  // 形の比は立体の図（BOX）に合わせ、まわりに少し余白を残す（0.86倍）
  const scale = Math.min(canvas.width / BOX[across], canvas.height / BOX[down]) * 0.86;
  const [W, H] = [BOX[across] * scale, BOX[down] * scale];
  g.drawImage(small, (canvas.width - W) / 2, (canvas.height - H) / 2, W, H);
}

/** draw.wgsl の tint と同じ色の決め方。 */
function tint(r: number, { thin, even, thick }: Look["colors"]): Rgb {
  const side = r > 0 ? thick : thin;
  const k = Math.min(Math.abs(r), 1) ** 0.75;
  return even.map((v, i) => v + (side[i] - v) * k) as Rgb;
}

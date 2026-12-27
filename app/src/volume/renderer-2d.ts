// WebGPUが使えないときの代わり。立体はあきらめて、切り口だけを平らな絵で見せる。

import type { Rgb } from "../colors";
import type { Shape } from "../core";
import { BOX } from "./camera";
import type { Look } from "./renderer";

export function drawSlice(
  canvas: HTMLCanvasElement, acid: Float32Array, shape: Shape, level: number, look: Look,
) {
  const { nx, ny, nz } = shape;
  const { axis, at } = look.cut;
  const layer = Math.min([nx, ny, nz][axis] - 1, Math.floor(at * [nx, ny, nz][axis]));
  // 切り口の横と縦に、どの向きを置くか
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
      const r = (acid[(z * ny + y) * nx + x] - level) / look.range;
      image.data.set([...tint(r, look.colors).map((v) => v * 255), 255], (row * w + col) * 4);
    }
  }
  const small = Object.assign(document.createElement("canvas"), { width: w, height: h });
  small.getContext("2d")!.putImageData(image, 0, 0);

  const g = canvas.getContext("2d")!;
  g.fillStyle = `rgb(${look.colors.ground.map((v) => v * 255)})`;
  g.fillRect(0, 0, canvas.width, canvas.height);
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

// 立体を見る位置と、画面の点から極板の上の場所を求める計算。

export type Vec3 = [number, number, number];

/** 描く箱の半分の大きさ。極板の間は実際は数mmなので、見やすく広げてある。 */
export const BOX: Vec3 = [0.42, 0.9, 0.513];
/** 箱の中心から極板までの距離。 */
export const PLATE_X = BOX[0] + 0.07;

const DISTANCE = 4.2;
const CENTER_Y = 0.04; // 上に耳が出るぶん、少し上を中心にする
const ZOOM = 3.4;

const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

export class Camera {
  private yaw = 0.62;
  private pitch = 0.3;
  aspect = 1;

  /** 指で動かした量（画面のpx）だけ回す。 */
  rotate(dx: number, dy: number) {
    this.yaw -= dx * 0.008;
    this.pitch = Math.min(1.35, Math.max(-0.35, this.pitch + dy * 0.008));
  }

  /** 目の位置と、右・上・前の向き。 */
  frame() {
    const [sy, cy] = [Math.sin(this.yaw), Math.cos(this.yaw)];
    const [sp, cp] = [Math.sin(this.pitch), Math.cos(this.pitch)];
    const back: Vec3 = [sy * cp, sp, cy * cp];
    return {
      eye: [back[0] * DISTANCE, back[1] * DISTANCE + CENTER_Y, back[2] * DISTANCE] as Vec3,
      right: [cy, 0, -sy] as Vec3,
      up: [-sy * sp, cp, -cy * sp] as Vec3,
      forward: [-back[0], -back[1], -back[2]] as Vec3,
      zoom: ZOOM * Math.min(1, this.aspect / 0.8), // 縦長の画面でも横がはみ出さない
    };
  }

  /**
   * 画面の点（横縦とも −1〜1、上が正）から見える、手前の極板の場所。
   * 返す長さは極板の高さを1とする。極板に当たらなければ null。
   */
  plateAt(sx: number, sy: number) {
    const { eye, right, up, forward, zoom } = this.frame();
    const dir = [0, 1, 2].map((i) =>
      forward[i] * zoom + right[i] * sx * this.aspect + up[i] * sy) as Vec3;
    const hits = ([0, 1] as const).flatMap((side) => {
      const x = side === 0 ? -PLATE_X : PLATE_X;
      const t = (x - eye[0]) / dir[0];
      const y = eye[1] + t * dir[1];
      const z = eye[2] + t * dir[2];
      const inside = t > 0 && Math.abs(y) <= BOX[1] && Math.abs(z) <= BOX[2];
      return inside ? [{ side, t, y: (y + BOX[1]) / 2 / BOX[1], z: (z + BOX[2]) / 2 / BOX[1] }] : [];
    });
    return hits.sort((a, b) => a.t - b.t)[0] ?? null;
  }

  /** その軸で見て、箱のどちら側に目があるか（+1 か −1）。切った手前側を取りのぞくのに使う。 */
  sideOf(axis: 0 | 1 | 2) {
    const e: Vec3 = [0, 0, 0];
    e[axis] = 1;
    return dot(this.frame().eye, e) >= 0 ? 1 : -1;
  }
}

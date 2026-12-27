// 立体を見る位置と、画面の点から極板の上の場所を求める計算。
//
// 図の中の座標は、箱の中心を原点にした x（極板の間、右が正極）、y（上）、z（幅）。
// 長さに実際の単位はなく、極板の高さが1.8になる大きさで描く。
// 目は原点を中心にした球の上を動き、いつも中心を見ている。

/** 位置や向き。x、y、z の順。 */
export type Vec3 = [number, number, number];

/**
 * 描く箱の半分の大きさ。極板の間は実際は数mmなので、見やすく広げてある。
 *
 * 高さと幅の比は、電極の実寸（114mmと65mm）に合わせてある: 0.9 × 65 ÷ 114 ≒ 0.513。
 * 極板の間（0.42）は見やすさで決めた値で、計算の式には関係しない。
 */
export const BOX: Vec3 = [0.42, 0.9, 0.513];
/** 箱の中心から極板までの距離。電解液と極板のさかいが見えるように、少し離す。 */
export const PLATE_X = BOX[0] + 0.07;

/** 目から中心までの距離。 */
const DISTANCE = 4.2;
const CENTER_Y = 0.04; // 上に耳が出るぶん、少し上を中心にする
/** 拡大率。大きいほど望遠になる。3.4だと、上下に見える角度は約33度。 */
const ZOOM = 3.4;

const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

export class Camera {
  // 目の向き（ラジアン）。yaw は横まわり、pitch は見下ろす角度
  private yaw = 0.62;
  private pitch = 0.3;
  /** 画面の横 ÷ 縦。 */
  aspect = 1;

  /** 指で動かした量（画面のpx）だけ回す。 */
  rotate(dx: number, dy: number) {
    // 0.008ラジアンは約0.5度。真上や真下を越えると上下が入れかわって見えるので、その手前で止める
    this.yaw -= dx * 0.008;
    this.pitch = Math.min(1.35, Math.max(-0.35, this.pitch + dy * 0.008));
  }

  /**
   * 目の位置と、右・上・前の向き。
   *
   * 3つの向きは互いに直角で、長さは1。画面の点 (sx, sy) を通る光線は
   * `前 × 拡大率 ＋ 右 × sx × 横縦比 ＋ 上 × sy` の向きになる。draw.wgsl の fragment と、
   * 下の plateAt が、この同じ式を使う。
   */
  frame() {
    const [sy, cy] = [Math.sin(this.yaw), Math.cos(this.yaw)];
    const [sp, cp] = [Math.sin(this.pitch), Math.cos(this.pitch)];
    // 中心から目へ向かう向き。前（forward）はこの逆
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
   *
   * 光線の上の点は `目 + t × 向き`。x が極板の位置になる t を解き、そのときの y と z が
   * 極板の中に収まっているかを見る。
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
    // 2枚とも当たることがあるので、近いほう（t が小さいほう）を選ぶ
    return hits.sort((a, b) => a.t - b.t)[0] ?? null;
  }

  /** その軸で見て、箱のどちら側に目があるか（+1 か −1）。切った手前側を取りのぞくのに使う。 */
  sideOf(axis: 0 | 1 | 2) {
    const e: Vec3 = [0, 0, 0];
    e[axis] = 1;
    return dot(this.frame().eye, e) >= 0 ? 1 : -1;
  }
}

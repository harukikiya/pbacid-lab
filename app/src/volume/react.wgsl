// 1. 極板の表面で硫酸を出し入れする（volume.rs の react）
//
// 「全部足す」はGPUが苦手な計算。大勢が同時に1か所へ足せないので、
// 高さごとの小計（weigh_rows）を出してから、それを合計（weigh_total）する。
//
//   weigh_rows   1人が1段（同じ高さ）を受け持ち、幅方向の重みを足す   → sums の前半
//   weigh_total  2人が極板を1枚ずつ受け持ち、小計を足す               → sums の最後の2つ
//   react        1人が極板の1か所を受け持ち、合計で割って硫酸を配る   → acid
//
// 前の関数が全部終わってから次の関数が始まることは、WebGPUが約束している
// （engine.ts が dispatch を分けて並べているため）。

// 極板のすぐ前のマスの番号。side は0が負極、1が正極。
// select(偽のとき, 真のとき, 条件) は、条件で値を選ぶ組み込みの関数。順番に注意
fn surface(side: u32, y: u32, z: u32) -> u32 {
  return index(select(0u, p.nx - 1u, side == 1u), y, z);
}

// その場所がどれだけ働くか。耳からの近さ × 健康さ × 硫酸の濃さ（volume.rs の weights）
fn weight(side: u32, y: u32, z: u32) -> f32 {
  let spot = plate[plate_index(side, y, z)];
  // 充電では硫酸が足りなくなることがないので、濃さは関係しない
  let fuel = select(1.0, acid[surface(side, y, z)], p.supply < 0.0);
  return spot.reach * spot.alive * fuel;
}

// 番号の x を高さ、y を極板の側として使う。立体の計算でも、担当の番号に何を当てるかは自由
@compute @workgroup_size(8)
fn weigh_rows(@builtin(global_invocation_id) id: vec3u) {
  let y = id.x;
  let side = id.y;
  if (y >= p.ny) { return; }
  var sum = 0.0;
  for (var z = 0u; z < p.nz; z++) { sum += weight(side, y, z); }
  sums[side * p.ny + y] = sum;
}

// 2人で1組。組は1つだけ動かすので、番号は0（負極）と1（正極）しか出ない
@compute @workgroup_size(2)
fn weigh_total(@builtin(global_invocation_id) id: vec3u) {
  let side = id.x;
  var sum = 0.0;
  for (var y = 0u; y < p.ny; y++) { sum += sums[side * p.ny + y]; }
  sums[2u * p.ny + side] = sum;
}

@compute @workgroup_size(8, 8)
fn react(@builtin(global_invocation_id) id: vec3u) {
  let y = id.x;
  let z = id.y;
  let side = id.z;
  if (y >= p.ny || z >= p.nz) { return; }
  // 1刻みで使えるのは、表面にある硫酸の半分まで。放電では supply も share も負
  let share = max(p.supply / sums[2u * p.ny + side], -0.5);
  // weight は acid を読むが、読むのは自分のマスだけ。ほかの人が書きかえた値は混ざらない
  acid[surface(side, y, z)] += share * weight(side, y, z);
}

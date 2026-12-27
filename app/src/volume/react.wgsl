// 1. 極板の表面で硫酸を出し入れする（volume.rs の react）
//
// 「全部足す」はGPUが苦手な計算。大勢が同時に1か所へ足せないので、
// 高さごとの小計（weigh_rows）を出してから、それを合計（weigh_total）する。

// 極板のすぐ前のマス。side は0が負極、1が正極
fn surface(side: u32, y: u32, z: u32) -> u32 {
  return index(select(0u, p.nx - 1u, side == 1u), y, z);
}

// その場所がどれだけ働くか
fn weight(side: u32, y: u32, z: u32) -> f32 {
  let spot = plate[plate_index(side, y, z)];
  // 充電では硫酸が足りなくなることがないので、濃さは関係しない
  let fuel = select(1.0, acid[surface(side, y, z)], p.supply < 0.0);
  return spot.reach * spot.alive * fuel;
}

@compute @workgroup_size(8)
fn weigh_rows(@builtin(global_invocation_id) id: vec3u) {
  let y = id.x;
  let side = id.y;
  if (y >= p.ny) { return; }
  var sum = 0.0;
  for (var z = 0u; z < p.nz; z++) { sum += weight(side, y, z); }
  sums[side * p.ny + y] = sum;
}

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
  // 1刻みで使えるのは、表面にある硫酸の半分まで
  let share = max(p.supply / sums[2u * p.ny + side], -0.5);
  acid[surface(side, y, z)] += share * weight(side, y, z);
}

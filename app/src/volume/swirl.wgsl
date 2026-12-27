// 3. 濃さの左右の差から、液の回り方を決める（volume.rs の swirl）

const MAX_FLOW = 0.25; // 1刻みで液が進むのは、このマス数まで

// 段ごとに、いちばん速い所でも MAX_FLOW に収まる強さを決める
@compute @workgroup_size(8, 8)
fn limit_rows(@builtin(global_invocation_id) id: vec3u) {
  let y = id.x;
  let z = id.y;
  if (y >= p.ny || z >= p.nz) { return; }
  var sum = 0.0;
  for (var x = 0u; x < p.nx; x++) { sum += next[index(x, y, z)]; }
  let mean = sum / f32(p.nx);
  var widest = 1e-6;
  for (var x = 0u; x < p.nx; x++) { widest = max(widest, abs(next[index(x, y, z)] - mean)); }
  push[z * p.ny + y] = min(p.sink, MAX_FLOW / widest);
}

// 市松模様に塗り分けて、赤い角だけ、次に黒い角だけを直す。となりは必ず違う色なので、
// 読んでいる値をほかの担当が同時に書きかえることがない
@compute @workgroup_size(4, 4, 4)
fn swirl_red(@builtin(global_invocation_id) id: vec3u) { relax(id, 0u); }

@compute @workgroup_size(4, 4, 4)
fn swirl_black(@builtin(global_invocation_id) id: vec3u) { relax(id, 1u); }

fn relax(id: vec3u, color: u32) {
  let x = id.x;
  let y = id.y;
  let z = id.z;
  // 左の端と下の端は壁なので、いつも0のまま
  if (outside(id) || x == 0u || y == 0u || (x + y) % 2u != color) { return; }
  let around = spin_at(x - 1u, y, z) + spin_at(x + 1u, y, z)
             + spin_at(x, y - 1u, z) + spin_at(x, y + 1u, z);
  let left = (next[index(x - 1u, y - 1u, z)] + next[index(x - 1u, y, z)]) / 2.0;
  let right = (next[index(x, y - 1u, z)] + next[index(x, y, z)]) / 2.0;
  let strength = min(push[z * p.ny + y - 1u], push[z * p.ny + y]);
  spin[index(x, y, z)] = (around + strength * (left - right)) / 4.0;
}

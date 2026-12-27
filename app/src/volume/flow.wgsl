// 4. 流れに乗って硫酸が動く（volume.rs の flow）。next を読んで acid に書く

// さかいを通る硫酸は、流れてくる側の濃さで決まる
fn carried(v: f32, from_here: f32, from_there: f32) -> f32 {
  return v * select(from_there, from_here, v > 0.0);
}

@compute @workgroup_size(4, 4, 4)
fn flow(@builtin(global_invocation_id) id: vec3u) {
  if (outside(id)) { return; }
  let x = id.x;
  let y = id.y;
  let z = id.z;
  // このマスの4つの角
  let sw = spin_at(x, y, z);
  let se = spin_at(x + 1u, y, z);
  let nw = spin_at(x, y + 1u, z);
  let ne = spin_at(x + 1u, y + 1u, z);
  let here = next[index(x, y, z)];
  var out = 0.0;
  if (x + 1u < p.nx) { out += carried(ne - se, here, next[index(x + 1u, y, z)]); } // 右へ
  if (x > 0u) { out -= carried(nw - sw, next[index(x - 1u, y, z)], here); }        // 左から
  if (y + 1u < p.ny) { out += carried(nw - ne, here, next[index(x, y + 1u, z)]); } // 上へ
  if (y > 0u) { out -= carried(sw - se, next[index(x, y - 1u, z)], here); }        // 下から
  acid[index(x, y, z)] = here - out;
}

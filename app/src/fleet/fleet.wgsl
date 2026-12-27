// 電池1台ごとに、何日目の朝に始動できなくなるかを計算する。
// 計算の意味は crates/pbacid-core/src/fleet.rs の同じ名前の関数を参照。
//
// どの電池もほかの電池の結果を使わない。だから何十万台でも一斉に計算できる。

struct Common { // fleet.rs の Common
  ocv_empty_v: f32,
  ocv_span_v: f32,
  polarization_v: f32,
  exhaustion_v: f32,
  crank_loss: f32,
  drive_h: f32,
  days_per_week: f32,
  // ここから下は地図の範囲
  low_soc: f32,
  high_soc: f32,
  size: u32,
  days: u32,
}

struct Climate { // fleet.rs の Climate。気温ごとに1つ
  drop_full_v: f32,
  drop_low_v: f32,
  pass_v: f32,
  kept: f32,
  loss_per_h: f32,
}

@group(0) @binding(0) var<uniform> c: Common;
@group(0) @binding(1) var<storage, read> climates: array<Climate>;
@group(0) @binding(2) var<storage, read_write> fail_day: array<u32>;

const DAY_OUT_H = 10.0; // 行きの始動から帰りの始動まで

fn crank_v(w: Climate, soc: f32) -> f32 {
  let s = max(soc - c.crank_loss, 0.0);
  let used = 1.0 - s;
  return c.ocv_empty_v + c.ocv_span_v * s
    - (w.drop_full_v + w.drop_low_v * used * used)
    - c.polarization_v
    - c.exhaustion_v * used / max(s, 1e-3);
}

fn park(w: Climate, soc: f32, hours: f32) -> f32 {
  return max(soc - w.loss_per_h * hours, 0.0);
}

fn drive(w: Climate, soc: f32) -> f32 {
  return 1.0 - (1.0 - max(soc - c.crank_loss, 0.0)) * w.kept;
}

fn next_morning(w: Climate, soc: f32, day: u32) -> f32 {
  if (f32(day % 7u) >= c.days_per_week) { return park(w, soc, 24.0); }
  let evening = park(w, drive(w, soc), DAY_OUT_H - c.drive_h);
  return park(w, drive(w, evening), 24.0 - DAY_OUT_H - c.drive_h);
}

@compute @workgroup_size(8, 8)
fn live(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= c.size || id.y >= c.size) { return; }
  let w = climates[id.x];
  var soc = c.low_soc + (c.high_soc - c.low_soc) * f32(id.y) / f32(c.size - 1u);
  var day = 0u;
  for (; day < c.days; day++) {
    if (crank_v(w, soc) < w.pass_v) { break; }
    soc = next_morning(w, soc, day);
  }
  fail_day[id.y * c.size + id.x] = day;
}

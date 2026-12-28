// 推定器が信じている電池。式の意味は crates/pbacid-core/src/estimate/belief.rs を参照。
//
// Rustでは Belief の関数（b.count など）だったものを、WGSLでは b を最初の引数に取る
// ふつうの関数にしている。WGSLには、構造体に付けた関数がない。

struct Belief { // belief.rs の Belief。小数11個
  capacity_ah: f32,
  charge_in: f32,
  ocv_empty_v: f32,
  ocv_span_v: f32,
  ohm_full: f32,
  ohm_low: f32,
  fast_ohm: f32,
  slow_ohm: f32,
  knee_a: f32,
  charging_a: f32,
  cranking_a: f32,
}

struct Seen { current_a: f32, voltage_v: f32, dt_s: f32, keep_slow: f32 }

fn count(b: Belief, soc: f32, seen: Seen) -> f32 {
  let ah = seen.current_a * seen.dt_s / 3600.0;
  let used_ah = select(ah, ah * b.charge_in, ah < 0.0);
  return clamp(soc - used_ah / b.capacity_ah, 0.0, 1.0);
}

fn next_slow(b: Belief, slow_v: f32, seen: Seen) -> f32 {
  let goal = bent_a(seen.current_a, b.knee_a) * b.slow_ohm;
  return goal + (slow_v - goal) * seen.keep_slow;
}

fn voltage_tells(b: Belief, seen: Seen) -> bool {
  return seen.current_a > -b.charging_a && seen.current_a < b.cranking_a;
}

fn expected_v(b: Belief, soc: f32, slow_v: f32, current_a: f32) -> f32 {
  let used = 1.0 - soc;
  return b.ocv_empty_v + b.ocv_span_v * soc
    - current_a * (b.ohm_full + b.ohm_low * used * used)
    - bent_a(current_a, b.knee_a) * b.fast_ohm
    - slow_v;
}

fn soc_at(b: Belief, ocv_v: f32) -> f32 {
  return clamp((ocv_v - b.ocv_empty_v) / b.ocv_span_v, 0.0, 1.0);
}

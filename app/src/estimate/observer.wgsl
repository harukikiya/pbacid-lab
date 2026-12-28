// 推定3: オブザーバ。意味は crates/pbacid-core/src/estimate/observer.rs を参照。

struct Observer { soc: f32, slow_v: f32, sum_vs: f32 }

fn observer_new(soc: f32) -> Observer { return Observer(soc, 0.0, 0.0); }

fn observer_step(b: Belief, t: Tuning, s: Observer, seen: Seen) -> Observer {
  let counted = count(b, s.soc, seen);
  let slow_v = next_slow(b, s.slow_v, seen);
  let gap_v = select(
    0.0,
    seen.voltage_v - expected_v(b, counted, slow_v, seen.current_a),
    voltage_tells(b, seen),
  );
  let sum_vs = s.sum_vs + gap_v * seen.dt_s;
  let p = min(t.observer_p * seen.dt_s, 0.5);
  let soc = clamp(counted + p * gap_v + t.observer_i * sum_vs * seen.dt_s, 0.0, 1.0);
  return Observer(soc, slow_v, sum_vs);
}

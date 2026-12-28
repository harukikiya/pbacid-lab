// 推定4: EKF。意味は crates/pbacid-core/src/estimate/kalman.rs を参照。
//
// WGSLには行列の型（mat2x2f）もあるが、Rustと1行ずつ見比べられるように成分で書いた。

struct Kalman { soc: f32, slow_v: f32, p00: f32, p01: f32, p11: f32 }

fn kalman_new(t: Tuning, soc: f32) -> Kalman {
  return Kalman(soc, 0.0, t.kalman_start * t.kalman_start, 0.0, t.kalman_slow_v * t.kalman_slow_v);
}

fn kalman_step(b: Belief, t: Tuning, s: Kalman, seen: Seen) -> Kalman {
  // 1. 予測
  let soc = count(b, s.soc, seen);
  let slow_v = next_slow(b, s.slow_v, seen);
  let keep = seen.keep_slow;
  let p00 = s.p00 + t.kalman_drift * t.kalman_drift * seen.dt_s;
  let p01 = s.p01 * keep;
  let p11 = s.p11 * keep * keep + (1.0 - keep * keep) * t.kalman_slow_v * t.kalman_slow_v;
  if (!voltage_tells(b, seen)) { return Kalman(soc, slow_v, p00, p01, p11); }

  // 2. 差
  let gap_v = seen.voltage_v - expected_v(b, soc, slow_v, seen.current_a);
  let h0 = b.ocv_span_v + 2.0 * seen.current_a * b.ohm_low * (1.0 - soc);
  let h1 = -1.0;

  // 3. 重み
  let noise = t.kalman_noise_v * t.kalman_noise_v;
  let c0 = p00 * h0 + p01 * h1;
  let c1 = p01 * h0 + p11 * h1;
  let spread = h0 * c0 + h1 * c1 + noise;
  let k0 = c0 / spread;
  let k1 = c1 / spread;

  // 4. 更新（Joseph形）
  let a00 = 1.0 - k0 * h0;
  let a01 = -k0 * h1;
  let a10 = -k1 * h0;
  let a11 = 1.0 - k1 * h1;
  let b00 = a00 * p00 + a01 * p01;
  let b01 = a00 * p01 + a01 * p11;
  let b10 = a10 * p00 + a11 * p01;
  let b11 = a10 * p01 + a11 * p11;
  return Kalman(
    clamp(soc + k0 * gap_v, 0.0, 1.0),
    slow_v + k1 * gap_v,
    b00 * a00 + b01 * a01 + k0 * k0 * noise,
    b00 * a10 + b01 * a11 + k0 * k1 * noise,
    b10 * a10 + b11 * a11 + k1 * k1 * noise,
  );
}

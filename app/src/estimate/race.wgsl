// 4つの推定を競わせる。何万台もの電池を、1日ぶんずつ進める。
// 意味は crates/pbacid-core/src/estimate/mod.rs を参照。
//
// WGSLの読み方と @binding の意味は ../fleet/fleet.wgsl の先頭にある。
//
// 大群（fleet.wgsl）との違いは、1日ごとに区切って何度も呼ぶこと。2週間を一度に頼むと、
// GPUを長く占めてしまい、画面が固まったり、止められたりする。区切るために、
// 1台ごとの途中の状態を racers に書いておき、次の日の計算で続きから始める。

struct Case { // mod.rs の Case。小数7つ
  current_offset_a: f32,
  voltage_offset_v: f32,
  start_error: f32,
  health: f32,
  resistance: f32,
  surface_v: f32,
  charge_in: f32,
}

struct Tuning { // mod.rs の Tuning。小数11個
  rest_span_s: f32,
  rest_a: f32,
  settled_v: f32,
  shrink_max: f32,
  ahead_max_v: f32,
  observer_p: f32,
  observer_i: f32,
  kalman_start: f32,
  kalman_drift: f32,
  kalman_slow_v: f32,
  kalman_noise_v: f32,
}

// mod.rs の Rules に、Field を続けたもの。小数が 28 + 21 = 49個。
//
// 設定値なのに uniform ではなく storage で受け取るのは、並びの決まりのため。
// uniform では、中に入れた構造体や配列が16バイトの区切りから始まる決まりで、Rustの
// repr(C) と隙間がずれる。storage なら4バイトの小数が隙間なく並び、そのまま送れる
struct Rules {
  real: Real,
  belief: Belief,
  tuning: Tuning,
  corner: array<f32, 7>,
  across: array<f32, 7>,
  up: array<f32, 7>,
}

struct Racer { // mod.rs の Racer。小数19個（76バイト）
  truth: Truth,
  counted: f32,
  rest: RestOcv,
  observer: Observer,
  kalman: Kalman,
}

struct Turn { size: u32, day: u32, first: u32, end: u32 } // 今回進める日と、刻みの範囲

const START_SOC = 0.70; // mod.rs と同じ値にする

@group(0) @binding(0) var<storage, read> rules: Rules;
@group(0) @binding(1) var<storage, read> moments: array<Moment>;
@group(0) @binding(2) var<storage, read_write> racers: array<Racer>;
// 1台につき vec4f が1つ。4つの成分が、4つの推定の「その日いちばんの外れ」。
// 日ごとに size × size 個ずつ、うしろへ続く
@group(0) @binding(3) var<storage, read_write> worst: array<vec4f>;
@group(0) @binding(4) var<uniform> turn: Turn;

// 場所 at の電池の、i 番めのずれ
fn error_at(at: vec2f, i: u32) -> f32 { return rules.corner[i] + rules.across[i] * at.x + rules.up[i] * at.y; }

fn case_at(at: vec2f) -> Case {
  return Case(
    error_at(at, 0u), error_at(at, 1u), error_at(at, 2u), error_at(at, 3u),
    error_at(at, 4u), error_at(at, 5u), error_at(at, 6u),
  );
}

fn racer_new(k: Case) -> Racer {
  let guess = clamp(START_SOC + k.start_error, 0.0, 1.0);
  return Racer(
    truth_rested(START_SOC), guess, rest_new(guess), observer_new(guess),
    kalman_new(rules.tuning, guess),
  );
}

@compute @workgroup_size(8, 8)
fn race(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= turn.size || id.y >= turn.size) { return; }
  let me = id.y * turn.size + id.x;
  let k = case_at(vec2f(id.xy));
  let b = rules.belief;
  let t = rules.tuning;

  // 大きな配列を毎刻み読み書きすると遅いので、手元に写して計算し、最後に書き戻す
  var r: Racer;
  if (turn.day == 0u) { r = racer_new(k); } else { r = racers[me]; }
  var day_worst = vec4f(0.0);

  for (var i = turn.first; i < turn.end; i++) {
    let m = moments[i];
    let now = truth_step(rules.real, k, r.truth, m);
    let seen = Seen(
      now.current_a + k.current_offset_a + m.noise_a,
      now.voltage_v + k.voltage_offset_v + m.noise_v,
      m.dt_s,
      m.keep_slow,
    );
    r.truth = now.truth;
    r.counted = coulomb_step(b, r.counted, seen);
    r.rest = rest_step(b, t, r.rest, seen);
    r.observer = observer_step(b, t, r.observer, seen);
    r.kalman = kalman_step(b, t, r.kalman, seen);

    // Rustでは4つを for で回すが、vec4f なら4つまとめて引き算も比べることもできる。
    // select は成分ごとに選ぶ
    let miss = vec4f(r.counted, r.rest.soc, r.observer.soc, r.kalman.soc) - r.truth.soc;
    day_worst = select(day_worst, miss, abs(miss) > abs(day_worst));
  }

  racers[me] = r;
  worst[turn.day * turn.size * turn.size + me] = day_worst;
}

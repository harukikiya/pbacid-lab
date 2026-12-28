// 正解役の電池を1刻み進める。式の意味は crates/pbacid-core/src/estimate/truth.rs を参照。
//
// このフォルダーの .wgsl は、engine.ts が1つにつなげて翻訳する。WGSLでは関数や構造体を
// 書く順番は自由なので、どのファイルからも、ほかのファイルの名前が見える。

struct Moment { // usage.rs の Moment。小数9つ（36バイト）
  dt_s: f32,
  load_a: f32,
  engine: f32,
  leak: f32,
  keep_fast: f32,
  keep_slow: f32,
  keep_surface: f32,
  noise_a: f32,
  noise_v: f32,
}

struct Real { // truth.rs の Real。小数9つ
  capacity_ah: f32,
  ocv_empty_v: f32,
  ocv_span_v: f32,
  ohm_full: f32,
  ohm_low: f32,
  fast_ohm: f32,
  slow_ohm: f32,
  knee_a: f32,
  alternator_v: f32,
}

struct Truth { soc: f32, fast_v: f32, slow_v: f32, surface_v: f32 }

// Rustは (Truth, Terminal) の組を返す。WGSLには組がないので、2つを入れた構造体を返す
struct TruthAndTerminal { truth: Truth, current_a: f32, voltage_v: f32 }

fn truth_rested(soc: f32) -> Truth { return Truth(soc, 0.0, 0.0, 0.0); }

// 行き先 goal まで近づける。keep は、差が何割残るか
fn toward(now: f32, goal: f32, keep: f32) -> f32 { return goal + (now - goal) * keep; }

// 分極から見た電流。大きくなるほど頭打ちに近づく
fn bent_a(current_a: f32, knee_a: f32) -> f32 { return knee_a * asinh(current_a / knee_a); }

fn truth_step(r: Real, k: Case, t: Truth, m: Moment) -> TruthAndTerminal {
  let capacity_ah = r.capacity_ah * k.health;
  let engine = m.engine > 0.0;

  // select(偽のとき, 真のとき, 条件) は、Rustの if 式にあたる。並びが逆なので注意
  let current_a = select(m.load_a, (t.soc - 1.0) * capacity_ah, engine);
  let ah = current_a * m.dt_s / 3600.0;
  let used_ah = select(ah, ah * k.charge_in, engine);
  let soc = clamp(t.soc - used_ah / capacity_ah - m.leak, 0.0, 1.0);

  let bent = bent_a(current_a, r.knee_a);
  let fast_v = toward(t.fast_v, bent * r.fast_ohm, m.keep_fast);
  let slow_v = toward(t.slow_v, bent * r.slow_ohm, m.keep_slow);
  let surface_v = toward(t.surface_v, select(0.0, k.surface_v, engine), m.keep_surface);

  let used = 1.0 - soc;
  let ohm = (r.ohm_full + r.ohm_low * used * used) * k.resistance;
  let own_v = r.ocv_empty_v + r.ocv_span_v * soc - current_a * ohm - fast_v - slow_v + surface_v;
  let voltage_v = select(own_v, r.alternator_v, engine);

  return TruthAndTerminal(Truth(soc, fast_v, slow_v, surface_v), current_a, voltage_v);
}

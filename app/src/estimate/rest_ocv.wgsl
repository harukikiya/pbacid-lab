// 推定2: 休んだ電圧で直す。意味は crates/pbacid-core/src/estimate/rest_ocv.rs を参照。

struct RestOcv { soc: f32, sum_vs: f32, span_s: f32, spans: f32, v1: f32, v2: f32 }

fn rest_new(soc: f32) -> RestOcv { return RestOcv(soc, 0.0, 0.0, 0.0, 0.0, 0.0); }

fn rest_step(b: Belief, t: Tuning, s: RestOcv, seen: Seen) -> RestOcv {
  let soc = count(b, s.soc, seen);
  if (abs(seen.current_a) > t.rest_a) { return rest_new(soc); }

  let sum_vs = s.sum_vs + seen.voltage_v * seen.dt_s;
  let span_s = s.span_s + seen.dt_s;
  // Rustの { soc, sum_vs, span_s, ..s } は「残りは s のまま」。WGSLでは全部を書く
  if (span_s < t.rest_span_s) { return RestOcv(soc, sum_vs, span_s, s.spans, s.v1, s.v2); }

  let v3 = sum_vs / span_s;
  let spans = min(s.spans + 1.0, 3.0);
  // var は書きかえられる変数。直せるときだけ soc を入れかえて返す
  var next = RestOcv(soc, 0.0, 0.0, spans, s.v2, v3);
  if (spans < 3.0) { return next; }
  let d1 = s.v2 - s.v1;
  let d2 = v3 - s.v2;
  if (abs(v3 - s.v1) < t.settled_v) {
    next.soc = soc_at(b, (s.v1 + s.v2 + v3) / 3.0);
    return next;
  }
  if (d1 * d2 > 0.0 && abs(d2) < t.shrink_max * abs(d1)) {
    let ahead_v = d2 * d2 / (d1 - d2);
    if (abs(ahead_v) < t.ahead_max_v) { next.soc = soc_at(b, v3 + ahead_v); }
  }
  return next;
}

// 電池1台ごとに、何日目の朝に始動できなくなるかを計算する。
// 計算の意味は crates/pbacid-core/src/fleet.rs の同じ名前の関数を参照。
//
// どの電池もほかの電池の結果を使わない。だから何十万台でも一斉に計算できる。
//
// ===== WGSLの読み方 =====
//
// WGSLはGPUに書かせるための言語で、見た目はRustに近い。
//
//   let   変えられない値          var   変えられる変数
//   f32   32ビットの小数          u32   32ビットの符号なし整数（数字の後ろの u も同じ印）
//   vec3u u32が3つの組。id.x のように取り出す
//
// Rustとの大きな違いは、下の live が「電池1台ぶんの仕事」だけを書いた関数だということ。
// for で全部の電池を回す代わりに、GPUが何十万人もの担当に同じ関数を渡し、
// それぞれが自分の番号（global_invocation_id）を見て、自分の1台を計算する。

// ===== CPUから届くデータ =====
//
// @group(0) @binding(n) は差し込み口の番号。engine.ts の bindGroup が、同じ番号に
// バッファをつなぐ。構造体の並びは、送る側（Rustの repr(C) と engine.ts）と同じにする。
//
//   var<uniform>              全員が同じ値を読む、小さな設定値
//   var<storage, read>        読むだけの大きな配列
//   var<storage, read_write>  書きこめる大きな配列

struct Common { // fleet.rs の Common。小数7つ（28バイト）
  ocv_empty_v: f32,
  ocv_span_v: f32,
  polarization_v: f32,
  exhaustion_v: f32,
  crank_loss: f32,
  drive_h: f32,
  days_per_week: f32,
  // ここから下は地図の範囲。engine.ts が後ろに足す（小数2つと整数2つで、合計44バイト）
  low_soc: f32,
  high_soc: f32,
  size: u32,
  days: u32,
}

struct Climate { // fleet.rs の Climate。気温ごとに1つ（小数5つで20バイト）
  drop_full_v: f32,
  drop_low_v: f32,
  pass_v: f32,
  kept: f32,
  loss_per_h: f32,
}

@group(0) @binding(0) var<uniform> c: Common;
@group(0) @binding(1) var<storage, read> climates: array<Climate>;   // 横 size 個ぶん
@group(0) @binding(2) var<storage, read_write> fail_day: array<u32>; // 結果。size × size 台ぶん

const DAY_OUT_H = 10.0; // 行きの始動から帰りの始動まで (時間)。fleet.rs と同じ値にする

// ===== 1台の計算。fleet.rs と左右に並べて読む =====
//
// Rustでは Common と Climate を両方とも引数で渡すが、WGSLでは Common（c）は
// どの関数からも見える。気温ごとの値（w）だけを渡せばよい。

// 残量 soc で始動したときの、いちばん低い電圧 (V)
fn crank_v(w: Climate, soc: f32) -> f32 {
  let s = max(soc - c.crank_loss, 0.0);
  let used = 1.0 - s;
  // OCV − I·R − 分極 − 尽きる直前の落ち込み
  return c.ocv_empty_v + c.ocv_span_v * s
    - (w.drop_full_v + w.drop_low_v * used * used)
    - c.polarization_v
    - c.exhaustion_v * used / max(s, 1e-3);
}

// hours 時間停める。暗電流と自己放電で減る
fn park(w: Climate, soc: f32, hours: f32) -> f32 {
  return max(soc - w.loss_per_h * hours, 0.0);
}

// 1回走る。始動で減ってから、満充電までの足りない量が kept 倍に縮む
fn drive(w: Climate, soc: f32) -> f32 {
  return 1.0 - (1.0 - max(soc - c.crank_loss, 0.0)) * w.kept;
}

// 朝から次の朝まで
fn next_morning(w: Climate, soc: f32, day: u32) -> f32 {
  if (f32(day % 7u) >= c.days_per_week) { return park(w, soc, 24.0); }
  let evening = park(w, drive(w, soc), DAY_OUT_H - c.drive_h);
  return park(w, drive(w, evening), 24.0 - DAY_OUT_H - c.drive_h);
}

// ===== GPUの担当1人ぶんの仕事 =====
//
// @workgroup_size(8, 8) は、8×8＝64人で1組という意味。GPUは組の単位で仕事を配る。
// 何組動かすかは、engine.ts の dispatchWorkgroups が決める。
//
// id は全体を通した自分の番号。x を気温の列、y を最初の残量の行とみなす。
@compute @workgroup_size(8, 8)
fn live(@builtin(global_invocation_id) id: vec3u) {
  // 組の数は切り上げなので、台数が8で割り切れないと余る担当が出る。余った担当は帰る
  if (id.x >= c.size || id.y >= c.size) { return; }
  let w = climates[id.x];
  // 最初の残量。y = 0 が low_soc、いちばん上が high_soc（fleet.rs の Map::soc_at）
  var soc = c.low_soc + (c.high_soc - c.low_soc) * f32(id.y) / f32(c.size - 1u);
  // fleet.rs の first_fail_day。day を for の外に置くのは、止まった日を後で使うため。
  // 早く終わった担当は、同じ組のほかの担当が終わるまで待つことになる。となりどうしの電池は
  // 条件が近く、終わる日も近いので、8×8のまとまりで配ると待ちが少ない
  var day = 0u;
  for (; day < c.days; day++) {
    if (crank_v(w, soc) < w.pass_v) { break; }
    soc = next_morning(w, soc, day);
  }
  // 自分の場所にだけ書く。書く場所が人によって違うので、ぶつからない
  fail_day[id.y * c.size + id.x] = day;
}

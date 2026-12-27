// 大群の地図を描く。画面の1点がどの電池にあたるかを求め、その電池の日数を色にする。
//
// 日数は、計算（fleet.wgsl）が書いたバッファをそのまま読む。CPUへ写して絵にしてから
// 送り返す、という手間がないので、26万台でも描くのは一瞬で済む。
//
// 読む順番は fragment から。cover の三角形の説明は ../volume/draw.wgsl と同じ。

// renderer.ts の draw が、同じ並びで送る。先頭の16バイトが整数2つと小数2つ、
// 続けて色が4つ（16バイトずつ）で、合計80バイト
struct View {
  size: u32,      // 横と縦の台数
  days: u32,      // 計算した日数
  today: f32,     // 何日目の朝の地図か
  spare: f32,     // 使わない。次の vec4f は16バイトの区切りから始まる決まりなので、その埋め草
  soon: vec4f,    // まもなく始動できなくなる電池の色
  long: vec4f,    // 長くもつ電池の色
  dead: vec4f,    // 始動できない電池の色
  line: vec4f,    // 等高線
}

@group(0) @binding(0) var<uniform> v: View;
@group(0) @binding(1) var<storage, read> fail_day: array<u32>;

// at は地図の場所。左下が (0, 0)、右上が (1, 1)
struct Screen { @builtin(position) pixel: vec4f, @location(0) at: vec2f }

@vertex
fn cover(@builtin(vertex_index) i: u32) -> Screen {
  let at = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Screen(vec4f(at * 2.0 - 1.0, 0.0, 1.0), at);
}

// 横 cell.x、縦 cell.y の電池の日数。右端と上端では「となり」が外へ出るので、端で止める
fn day_at(cell: vec2u) -> u32 {
  let inside = min(cell, vec2u(v.size - 1u));
  return fail_day[inside.y * v.size + inside.x];
}

@fragment
fn fragment(in: Screen) -> @location(0) vec4f {
  let cell = vec2u(in.at * f32(v.size));
  let day = day_at(cell);
  // 日数は短いほうの違いが大事なので、対数で色に直す
  // （1日と10日の違いは、300日と309日の違いより大事）。1を足すのは、0日でも計算できるように。
  // 結果は0日で0、365日で1になる
  let rest = log2(1.0 + f32(day)) / log2(1.0 + f32(v.days));
  var color = mix(v.soon.rgb, v.long.rgb, rest);
  let gone = f32(day) <= v.today;
  if (gone) { color = v.dead.rgb; }
  // 右と上の電池と見くらべて、区切りの日数をまたいでいたら線を引く。
  // 3台のうち短いほうが区切りの手前、長いほうが区切り以上なら、そこが境目になる
  let right = day_at(cell + vec2u(1u, 0u));
  let above = day_at(cell + vec2u(0u, 1u));
  let low = min(day, min(right, above));
  let high = max(day, max(right, above));
  var levels = array<u32, 7>(1u, 10u, 20u, 30u, 60u, 180u, 365u); // labels.ts の LEVELS と同じ
  for (var i = 0; i < 7; i++) {
    if (low < levels[i] && high >= levels[i]) { color = mix(color, v.line.rgb, select(0.75, 0.3, gone)); }
  }
  return vec4f(color, 1.0);
}

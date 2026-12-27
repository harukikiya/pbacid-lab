// 大群の地図を描く。画面の1点がどの電池にあたるかを求め、その電池の日数を色にする。

struct View {
  size: u32,      // 横と縦の台数
  days: u32,      // 計算した日数
  today: f32,     // 何日目の朝の地図か
  spare: f32,
  soon: vec4f,    // まもなく始動できなくなる電池の色
  long: vec4f,    // 長くもつ電池の色
  dead: vec4f,    // 始動できない電池の色
  line: vec4f,    // 等高線
}

@group(0) @binding(0) var<uniform> v: View;
@group(0) @binding(1) var<storage, read> fail_day: array<u32>;

struct Screen { @builtin(position) pixel: vec4f, @location(0) at: vec2f }

@vertex
fn cover(@builtin(vertex_index) i: u32) -> Screen {
  let at = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Screen(vec4f(at * 2.0 - 1.0, 0.0, 1.0), at);
}

fn day_at(cell: vec2u) -> u32 {
  let inside = min(cell, vec2u(v.size - 1u));
  return fail_day[inside.y * v.size + inside.x];
}

@fragment
fn fragment(in: Screen) -> @location(0) vec4f {
  let cell = vec2u(in.at * f32(v.size));
  let day = day_at(cell);
  // 日数は短いほうの違いが大事なので、対数で色に直す
  let rest = log2(1.0 + f32(day)) / log2(1.0 + f32(v.days));
  var color = mix(v.soon.rgb, v.long.rgb, rest);
  let gone = f32(day) <= v.today;
  if (gone) { color = v.dead.rgb; }
  // 右と上の電池と見くらべて、区切りの日数をまたいでいたら線を引く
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

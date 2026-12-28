// 「何年目の冬か」の地図を描く。../fleet/draw.wgsl と同じ作りで、違うのは色と線の決め方だけ。
//
//   fleet/draw.wgsl  日数の対数で色を決める（1日と10日の違いを見せたいので）
//   ここ             何年目かで色を決める（1年ごとに1段。冬が来るたびに段が変わる）

struct View { // renderer.ts の draw が送る。並びは fleet/draw.wgsl と同じ
  size: u32,
  days: u32,
  today: f32,
  spare: f32,
  soon: vec4f,
  long: vec4f,
  dead: vec4f,
  line: vec4f,
}

@group(0) @binding(0) var<uniform> v: View;
@group(0) @binding(1) var<storage, read> fail_day: array<u32>;

const DAYS_PER_YEAR = 364u; // engine.ts と同じ値にする

struct Screen { @builtin(position) pixel: vec4f, @location(0) at: vec2f }

@vertex
fn cover(@builtin(vertex_index) i: u32) -> Screen {
  let at = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Screen(vec4f(at * 2.0 - 1.0, 0.0, 1.0), at);
}

// 横 cell.x、縦 cell.y の電池が、何年目に切れるか（0から。10年もてば10）
fn year_at(cell: vec2u) -> u32 {
  let inside = min(cell, vec2u(v.size - 1u));
  return fail_day[inside.y * v.size + inside.x] / DAYS_PER_YEAR;
}

@fragment
fn fragment(in: Screen) -> @location(0) vec4f {
  let cell = vec2u(in.at * f32(v.size));
  let inside = min(cell, vec2u(v.size - 1u));
  let gone = f32(fail_day[inside.y * v.size + inside.x]) <= v.today;
  let year = year_at(cell);
  // 1年目がいちばん薄く、10年もつ所がいちばん濃い。段ごとに同じ色なので、塗り絵のように見える
  var color = mix(v.soon.rgb, v.long.rgb, f32(year * DAYS_PER_YEAR) / f32(v.days));
  if (gone) { color = v.dead.rgb; }
  // 右か上の電池と年が違えば、そこが段の境目。線を引く
  if (year_at(cell + vec2u(1u, 0u)) != year || year_at(cell + vec2u(0u, 1u)) != year) {
    color = mix(color, v.line.rgb, select(0.75, 0.3, gone));
  }
  return vec4f(color, 1.0);
}

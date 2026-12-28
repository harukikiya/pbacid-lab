// 推定1つぶんの地図を描く。画面の1点がどの電池にあたるかを求め、その電池の外れを色にする。
//
// 外れには向きがあるので、2色を使う。多く見積もった所は more、少なく見積もった所は less、
// ちょうどの所は even。外れが大きいほど色が濃い。
//
// cover の三角形の説明は ../volume/draw.wgsl と同じ。

// renderer.ts の draw が、同じ並びで送る。整数4つと、色が4つ（16バイトずつ）で80バイト
struct View {
  size: u32,     // 横と縦の台数
  day: u32,      // 何日目の外れか（0から）
  method: u32,   // どの推定か（0〜3）
  spare: u32,    // 使わない。次の vec4f を16バイトの区切りから始めるための埋め草
  less: vec4f,
  even: vec4f,
  more: vec4f,
  line: vec4f,   // ±5ポイントの線
}

@group(0) @binding(0) var<uniform> v: View;
@group(0) @binding(1) var<storage, read> worst: array<vec4f>;

const FULL = 0.20; // この大きさの外れ（20ポイント）で、いちばん濃い色になる。renderer.ts と同じ
const FINE = 0.05; // 線を引く外れ（5ポイント）。renderer.ts と同じ

struct Screen { @builtin(position) pixel: vec4f, @location(0) at: vec2f }

@vertex
fn cover(@builtin(vertex_index) i: u32) -> Screen {
  let at = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Screen(vec4f(at * 2.0 - 1.0, 0.0, 1.0), at);
}

fn miss_at(cell: vec2u) -> f32 {
  let inside = min(cell, vec2u(v.size - 1u));
  // [v.method] で、vec4f の4つの成分から1つを番号で選ぶ
  return worst[v.day * v.size * v.size + inside.y * v.size + inside.x][v.method];
}

@fragment
fn fragment(in: Screen) -> @location(0) vec4f {
  let cell = vec2u(in.at * f32(v.size));
  let miss = miss_at(cell);
  // 平方根で色を決める。まっすぐ比例させると、3ポイントと6ポイントの違いが見えにくい
  let strength = sqrt(min(abs(miss) / FULL, 1.0));
  var color = mix(v.even.rgb, select(v.less.rgb, v.more.rgb, miss > 0.0), strength);
  // 右と上の電池と見くらべて、±5ポイントをまたいでいたら線を引く
  let fine = abs(miss) <= FINE;
  let right = abs(miss_at(cell + vec2u(1u, 0u))) <= FINE;
  let above = abs(miss_at(cell + vec2u(0u, 1u))) <= FINE;
  if (fine != right || fine != above) { color = v.line.rgb; }
  return vec4f(color, 1.0);
}

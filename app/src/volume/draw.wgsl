// 立体の電解液を描く。画面の1点ごとに目から光線を1本のばし、
// 手前から「極板 → 電解液 → 極板」の順に通りぬけて色を重ねる（レイマーチング）。
// 濃さはGPUの中の立体テクスチャから直接読むので、CPUは絵に関わらない。

struct View {
  eye: vec4f,     // 目の位置。w は画面の横÷縦
  right: vec4f,   // 目から見た右。w は拡大率
  up: vec4f,      // 上。w は1画素の大きさ
  forward: vec4f, // 前。w は1なら透かして見る
  box: vec4f,     // 箱の半分の大きさ。w は極板までの距離
  keep_lo: vec4f, // 切ったあとに残す範囲の下の角。w は色の幅（平均との差）
  keep_hi: vec4f, // 上の角。w は切り口の軸（0, 1, 2）
  thin: vec4f,    // 薄い所、平均、濃い所の色
  even: vec4f,
  thick: vec4f,
  ground: vec4f,  // 背景
  line: vec4f,    // 枠線
}

@group(0) @binding(0) var<uniform> v: View;
@group(0) @binding(1) var field: texture_3d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;
@group(0) @binding(3) var<storage, read> plate: array<vec2f>; // x=電流の届きやすさ、y=働き

struct Screen { @builtin(position) pixel: vec4f, @location(0) at: vec2f }

// 画面をすっぽり覆う大きな三角形
@vertex
fn cover(@builtin(vertex_index) i: u32) -> Screen {
  let at = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
  return Screen(vec4f(at, 0.0, 1.0), at);
}

// 手前から奥へ重ねていく色。a は「どれだけ埋まったか」
fn over(front: vec4f, color: vec3f, alpha: f32) -> vec4f {
  return front + vec4f(color, 1.0) * alpha * (1.0 - front.a);
}

// 平均との差を、色の幅を1とした値にする
fn richness(q: vec3f) -> f32 {
  let uvw = (q + v.box.xyz) / (2.0 * v.box.xyz);
  return textureSampleLevel(field, smooth_sampler, uvw, 0.0).r / v.keep_lo.w;
}

fn tint(r: f32) -> vec3f {
  let side = select(v.thin.rgb, v.thick.rgb, r > 0.0);
  return mix(v.even.rgb, side, pow(min(abs(r), 1.0), 0.75));
}

// 光線が箱に入る距離と出る距離。入る距離のほうが大きければ当たっていない
fn cross_box(eye: vec3f, dir: vec3f, lo: vec3f, hi: vec3f) -> vec2f {
  let a = (lo - eye) / dir;
  let b = (hi - eye) / dir;
  let near = min(a, b);
  let far = max(a, b);
  return vec2f(max(max(near.x, near.y), near.z), min(min(far.x, far.y), far.z));
}

// 箱の辺の近くなら1
fn edge(q: vec3f, width: f32) -> f32 {
  let gap = v.box.xyz - abs(q);
  let mid = gap.x + gap.y + gap.z - min(gap.x, min(gap.y, gap.z)) - max(gap.x, max(gap.y, gap.z));
  return 1.0 - smoothstep(width * 0.5, width * 1.5, mid);
}

// 切り口と外側の面。同じ濃さをつなぐ線（等高線）を重ねる。normal は面に垂直な軸だけ1
fn surface(q: vec3f, normal: vec3f, pixel: f32) -> vec3f {
  let r = richness(q);
  // 3つの向きに少しずらして、面に沿った濃さの変わり方の急さを測る
  let e = 0.02;
  let change = vec3f(
    richness(q + vec3f(e, 0.0, 0.0)) - richness(q - vec3f(e, 0.0, 0.0)),
    richness(q + vec3f(0.0, e, 0.0)) - richness(q - vec3f(0.0, e, 0.0)),
    richness(q + vec3f(0.0, 0.0, e)) - richness(q - vec3f(0.0, 0.0, e)));
  let slope = length(change * (1.0 - normal)) / (2.0 * e);
  let every = 0.25;
  let to_line = abs(fract(r / every + 0.5) - 0.5) * every / max(slope, 0.01);
  let on_line = 1.0 - smoothstep(pixel * 0.7, pixel * 1.7, to_line);
  // ほとんど平らな所では線が太くにじむので、薄くする
  return mix(tint(r), v.line.rgb, on_line * 0.38 * smoothstep(0.1, 0.4, slope));
}

// 極板。鉛の格子のすき間から、向こうの電解液が見える
fn through_plate(front: vec4f, eye: vec3f, dir: vec3f, side: u32, near: bool) -> vec4f {
  let x = select(-v.box.w, v.box.w, side == 1u);
  let t = (x - eye.x) / dir.x;
  let q = eye + t * dir;
  if (t <= 0.0) { return front; }
  let metal = select(vec3f(0.52, 0.55, 0.60), vec3f(0.50, 0.33, 0.22), side == 1u);
  // 耳: 負極は幅の2割、正極は8割の所
  let lug = (select(0.2, 0.8, side == 1u) * 2.0 - 1.0) * v.box.z;
  if (q.y > v.box.y && q.y < v.box.y + 0.16 && abs(q.z - lug) < 0.09) {
    return over(front, metal, 0.95);
  }
  if (abs(q.y) > v.box.y || abs(q.z) > v.box.z) { return front; }
  let at = (q.yz + v.box.yz) / (2.0 * v.box.yz);
  let size = textureDimensions(field);
  let cell = min(vec2u(at * vec2f(size.yz)), size.yz - 1u);
  let alive = plate[(side * size.z + cell.y) * size.y + cell.x].y;
  let mesh = abs(fract(at * vec2f(16.0, 9.0)) - 0.5) * 2.0;
  let wire = max(smoothstep(0.80, 0.90, mesh.x), smoothstep(0.84, 0.93, mesh.y));
  if (alive < 0.5) { return over(front, mix(vec3f(0.93, 0.95, 0.97), metal, wire * 0.35), 0.9); }
  return over(front, metal, mix(select(0.6, 0.10, near), select(0.95, 0.75, near), wire));
}

fn through_acid(front: vec4f, eye: vec3f, dir: vec3f, jitter: f32) -> vec4f {
  var color = front;
  let whole = cross_box(eye, dir, -v.box.xyz, v.box.xyz);
  if (whole.x >= whole.y) { return color; }
  color = over(color, v.line.rgb, edge(eye + dir * whole.x, 0.008) * 0.55);
  let kept = cross_box(eye, dir, v.keep_lo.xyz, v.keep_hi.xyz);
  let hit = kept.x < kept.y;
  if (v.forward.w > 0.5) {
    // 透かす: 平均から離れた所だけが、もやのように色づく
    let steps = 64.0;
    let dt = (whole.y - whole.x) / steps;
    for (var i = 0.0; i < steps; i += 1.0) {
      let r = richness(eye + dir * (whole.x + (i + jitter) * dt));
      color = over(color, tint(r), 1.0 - exp(-12.0 * max(abs(r) - 0.1, 0.0) * dt));
    }
  } else if (hit) {
    let q = eye + dir * kept.x;
    // どの面に当たったかで、少しだけ明るさを変える
    let near = min(abs(q - v.keep_lo.xyz), abs(q - v.keep_hi.xyz));
    let normal = step(near, near.yzx) * step(near, near.zxy); // いちばん近い軸だけ1
    let shade = mix(0.86, 1.0, normal[u32(v.keep_hi.w)]);
    color = over(color, surface(q, normal, v.up.w * kept.x) * shade, 1.0);
  }
  return over(color, v.line.rgb, edge(eye + dir * whole.y, 0.008) * 0.35);
}

@fragment
fn fragment(in: Screen) -> @location(0) vec4f {
  let eye = v.eye.xyz;
  let dir = normalize(v.forward.xyz * v.right.w
    + v.right.xyz * in.at.x * v.eye.w + v.up.xyz * in.at.y);
  // 粗い刻みの縞をぼかすため、開始位置を画素ごとに少しずらす
  let jitter = fract(sin(dot(in.pixel.xy, vec2f(12.99, 78.23))) * 43758.5);
  let near = select(0u, 1u, dir.x < 0.0); // 先に通る極板
  var color = vec4f(0.0);
  color = through_plate(color, eye, dir, near, true);
  color = through_acid(color, eye, dir, jitter);
  color = through_plate(color, eye, dir, 1u - near, false);
  color = over(color, v.ground.rgb, 1.0);
  return vec4f(color.rgb, 1.0);
}

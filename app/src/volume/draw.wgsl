// 立体の電解液を描く。画面の1点ごとに目から光線を1本のばし、
// 手前から「極板 → 電解液 → 極板」の順に通りぬけて色を重ねる（レイマーチング）。
// 濃さはGPUの中の立体テクスチャから直接読むので、CPUは絵に関わらない。
//
// 3Dの絵は三角形をたくさん並べて描くことが多いが、それで見えるのは表面だけ。
// ここで見たいのは中身なので、光線をたどって途中の濃さを読む方法にした。
//
//   目 ----> [極板] ----> [電解液の箱] ----> [極板] ----> 背景
//
// 座標は camera.ts と同じ。箱の中心が原点で、x が極板の間、y が上、z が幅。
// 向きを表す値（dir など）は長さ1、t は目からの距離。
//
// 読む順番は、下の fragment（全体の流れ）→ through_acid → surface → through_plate がよい。

// renderer.ts の draw が、同じ順番で送る。小数4つずつが12個で192バイト。
//
// vec3f を並べると、WGSLでは1つ16バイトずつに置かれる（12バイトのすぐ後ろには続かない）。
// 送る側とずれやすいので、はじめから vec4f にして、余る w に別の値を1つ入れてある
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

// 頂点の関数から画素の関数へ渡す値。pixel は画素の位置、at は画面の場所（−1〜1、上が正）。
// at は頂点にだけ値を決めておけば、途中の画素の値はGPUが割り振ってくれる
struct Screen { @builtin(position) pixel: vec4f, @location(0) at: vec2f }

// 画面をすっぽり覆う大きな三角形。頂点は (−1, −1)、(3, −1)、(−1, 3)。
// 画面は −1〜1 の範囲なので、はみ出た所は捨てられる。
// 四角形（三角形2枚）にすると、つなぎ目の画素を2回計算することになる
@vertex
fn cover(@builtin(vertex_index) i: u32) -> Screen {
  let at = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
  return Screen(vec4f(at, 0.0, 1.0), at);
}

// 手前から奥へ重ねていく色。a は「どれだけ埋まったか」（0〜1）。
// 手前が埋まっているほど、奥の色は少ししか足されない。alpha は足す色の濃さ
fn over(front: vec4f, color: vec3f, alpha: f32) -> vec4f {
  return front + vec4f(color, 1.0) * alpha * (1.0 - front.a);
}

// 平均との差を、色の幅を1とした値にする。0が平均、+1でいちばん濃い色、−1でいちばん薄い色。
// テクスチャの場所は、マスの番号ではなく、端から端までを0〜1とした割合で指定する。
// マスとマスの間は、sampler（linear）がまわりの8マスからなめらかにつなぐ
fn richness(q: vec3f) -> f32 {
  let uvw = (q + v.box.xyz) / (2.0 * v.box.xyz);
  return textureSampleLevel(field, smooth_sampler, uvw, 0.0).r / v.keep_lo.w;
}

// 濃さを色にする。0.75乗は、平均に近い小さな差も見分けやすくするため
fn tint(r: f32) -> vec3f {
  let side = select(v.thin.rgb, v.thick.rgb, r > 0.0);
  return mix(v.even.rgb, side, pow(min(abs(r), 1.0), 0.75));
}

// 光線が箱に入る距離と出る距離。入る距離のほうが大きければ当たっていない。
//
// 箱を、x、y、z の3組の平行な壁に分けて考える。それぞれの壁の間に入る距離と出る距離を
// 求め、「3つとも入った」所が入口、「どれか1つでも出た」所が出口になる
fn cross_box(eye: vec3f, dir: vec3f, lo: vec3f, hi: vec3f) -> vec2f {
  let a = (lo - eye) / dir;
  let b = (hi - eye) / dir;
  let near = min(a, b);
  let far = max(a, b);
  return vec2f(max(max(near.x, near.y), near.z), min(min(far.x, far.y), far.z));
}

// 箱の辺の近くなら1。width は線の太さ。
//
// gap は3組の面までの近さ。面の上では1つが0、辺の上では2つが0になる。
// だから「2番目に小さい値」が0に近ければ辺の近く。合計から最小と最大を引くと2番目が残る
fn edge(q: vec3f, width: f32) -> f32 {
  let gap = v.box.xyz - abs(q);
  let mid = gap.x + gap.y + gap.z - min(gap.x, min(gap.y, gap.z)) - max(gap.x, max(gap.y, gap.z));
  return 1.0 - smoothstep(width * 0.5, width * 1.5, mid);
}

// 切り口と外側の面。同じ濃さをつなぐ線（等高線）を重ねる。normal は面に垂直な軸だけ1。
// pixel は、その場所で画素1つがどれだけの長さにあたるか
fn surface(q: vec3f, normal: vec3f, pixel: f32) -> vec3f {
  let r = richness(q);
  // 3つの向きに少しずらして、面に沿った濃さの変わり方の急さを測る
  let e = 0.02;
  let change = vec3f(
    richness(q + vec3f(e, 0.0, 0.0)) - richness(q - vec3f(e, 0.0, 0.0)),
    richness(q + vec3f(0.0, e, 0.0)) - richness(q - vec3f(0.0, e, 0.0)),
    richness(q + vec3f(0.0, 0.0, e)) - richness(q - vec3f(0.0, 0.0, e)));
  let slope = length(change * (1.0 - normal)) / (2.0 * e);
  // 等高線を引く間隔。色の幅の4分の1ごと
  let every = 0.25;
  // いちばん近い等高線までの「濃さの差」を、変わり方の急さで割ると「長さ」になる。
  // 長さで太さを決めるので、急な所でもゆるい所でも、線は画面で同じ太さに見える
  let to_line = abs(fract(r / every + 0.5) - 0.5) * every / max(slope, 0.01);
  let on_line = 1.0 - smoothstep(pixel * 0.7, pixel * 1.7, to_line);
  // ほとんど平らな所では線が太くにじむので、薄くする
  return mix(tint(r), v.line.rgb, on_line * 0.38 * smoothstep(0.1, 0.4, slope));
}

// 極板。鉛の格子のすき間から、向こうの電解液が見える。
// 厚みのない板とみなし、光線が x = ±v.box.w を通る点の色を決める。
// near が真なら手前の極板。奥が見えるように、格子のすき間を薄くする
fn through_plate(front: vec4f, eye: vec3f, dir: vec3f, side: u32, near: bool) -> vec4f {
  let x = select(-v.box.w, v.box.w, side == 1u);
  let t = (x - eye.x) / dir.x;
  let q = eye + t * dir;
  if (t <= 0.0) { return front; } // 目より後ろにある
  // 負極（鉛）は灰色、正極（二酸化鉛）は茶色
  let metal = select(vec3f(0.52, 0.55, 0.60), vec3f(0.50, 0.33, 0.22), side == 1u);
  // 耳: 負極は幅の2割、正極は8割の所。volume.rs の reach と同じ場所
  let lug = (select(0.2, 0.8, side == 1u) * 2.0 - 1.0) * v.box.z;
  if (q.y > v.box.y && q.y < v.box.y + 0.16 && abs(q.z - lug) < 0.09) {
    return over(front, metal, 0.95);
  }
  if (abs(q.y) > v.box.y || abs(q.z) > v.box.z) { return front; }
  // 極板の上の場所を0〜1の割合にして、どのマスかを求める。at.x が高さ、at.y が幅
  let at = (q.yz + v.box.yz) / (2.0 * v.box.yz);
  let size = textureDimensions(field);
  let cell = min(vec2u(at * vec2f(size.yz)), size.yz - 1u);
  let alive = plate[(side * size.z + cell.y) * size.y + cell.x].y;
  // 高さを16、幅を9に分けた格子の線。mesh は、線の間の真ん中で0、線の上で1
  let mesh = abs(fract(at * vec2f(16.0, 9.0)) - 0.5) * 2.0;
  let wire = max(smoothstep(0.80, 0.90, mesh.x), smoothstep(0.84, 0.93, mesh.y));
  // 弱らせた所は、硫酸鉛のつもりで白くする
  if (alive < 0.5) { return over(front, mix(vec3f(0.93, 0.95, 0.97), metal, wire * 0.35), 0.9); }
  return over(front, metal, mix(select(0.6, 0.10, near), select(0.95, 0.75, near), wire));
}

// 電解液。切って見るときは面の色だけ、透かすときは中を通りながら色を重ねる
fn through_acid(front: vec4f, eye: vec3f, dir: vec3f, jitter: f32) -> vec4f {
  var color = front;
  let whole = cross_box(eye, dir, -v.box.xyz, v.box.xyz);
  if (whole.x >= whole.y) { return color; }
  color = over(color, v.line.rgb, edge(eye + dir * whole.x, 0.008) * 0.55);
  // 切り取ったあとに残った部分だけの箱。whole との差が、取りのぞいた所
  let kept = cross_box(eye, dir, v.keep_lo.xyz, v.keep_hi.xyz);
  let hit = kept.x < kept.y;
  if (v.forward.w > 0.5) {
    // 透かす: 平均から離れた所だけが、もやのように色づく。
    // 箱の中を64等分して、1区切りごとに濃さを読む。もやの中を dt だけ進むときに
    // さえぎられる割合は 1 − exp(−もやの濃さ × dt)。こうすると、区切りの数を変えても
    // 全体の濃さが変わらない。平均との差が0.1以下の所は、透明のままにする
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

// 画面の1点の色を決める。GPUは画素の数だけ、これを同時に動かす
@fragment
fn fragment(in: Screen) -> @location(0) vec4f {
  let eye = v.eye.xyz;
  // 目からこの画素へ向かう光線。camera.ts の plateAt と同じ式
  let dir = normalize(v.forward.xyz * v.right.w
    + v.right.xyz * in.at.x * v.eye.w + v.up.xyz * in.at.y);
  // 粗い刻みの縞をぼかすため、開始位置を画素ごとに少しずらす。
  // 数字に意味はなく、画素の場所からでたらめに見える0〜1の数を作るための決まり文句
  let jitter = fract(sin(dot(in.pixel.xy, vec2f(12.99, 78.23))) * 43758.5);
  let near = select(0u, 1u, dir.x < 0.0); // 先に通る極板。左へ進む光線なら正極（右側）
  var color = vec4f(0.0);
  color = through_plate(color, eye, dir, near, true);
  color = through_acid(color, eye, dir, jitter);
  color = through_plate(color, eye, dir, 1u - near, false);
  color = over(color, v.ground.rgb, 1.0);
  return vec4f(color.rgb, 1.0);
}

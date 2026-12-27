// 3. 濃さの左右の差から、液の回り方を決める（volume.rs の swirl）
//
//   limit_rows   段ごとに、液を動かす強さの上限を決める       → push
//   swirl_red    市松模様の片方の色の角を直す                 → spin
//   swirl_black  もう片方の色の角を直す                       → spin
//
// 式の意味は volume.rs の冒頭と swirl の説明を参照。

const MAX_FLOW = 0.25; // 1刻みで液が進むのは、このマス数まで。volume.rs と同じ値にする

// 段ごとに、いちばん速い所でも MAX_FLOW に収まる強さを決める。
// 1人が1段（x方向の1列）を受け持ち、平均と、平均からいちばん離れた差を求める
@compute @workgroup_size(8, 8)
fn limit_rows(@builtin(global_invocation_id) id: vec3u) {
  let y = id.x;
  let z = id.y;
  if (y >= p.ny || z >= p.nz) { return; }
  var sum = 0.0;
  for (var x = 0u; x < p.nx; x++) { sum += next[index(x, y, z)]; }
  let mean = sum / f32(p.nx);
  var widest = 1e-6; // 段の中が均一でも、0で割らないように
  for (var x = 0u; x < p.nx; x++) { widest = max(widest, abs(next[index(x, y, z)] - mean)); }
  push[z * p.ny + y] = min(p.sink, MAX_FLOW / widest);
}

// 市松模様に塗り分けて、赤い角だけ、次に黒い角だけを直す。となりは必ず違う色なので、
// 読んでいる値をほかの担当が同時に書きかえることがない。
//
//   赤 黒 赤 黒      ここだけは spin を読みながら spin に書く。塗り分けなければ、
//   黒 赤 黒 赤      となりの角が書きかわる前の値か後の値か、動かすたびに変わってしまう
//   赤 黒 赤 黒
//
// diffuse のように配列を2枚使う手もあるが、書いた値をすぐ次の色が使えるほうが
// 早く正しい値に近づき、メモリも少なくて済む。
//
// .wgsl の入口の関数は、呼ぶ側から引数（色）を渡せないので、色ごとに入口を分けている
@compute @workgroup_size(4, 4, 4)
fn swirl_red(@builtin(global_invocation_id) id: vec3u) { relax(id, 0u); }

@compute @workgroup_size(4, 4, 4)
fn swirl_black(@builtin(global_invocation_id) id: vec3u) { relax(id, 1u); }

// 角を1つ直す。まわり4つの角の平均に、左右の濃さの差を足した値へ置きかえる
fn relax(id: vec3u, color: u32) {
  let x = id.x;
  let y = id.y;
  let z = id.z;
  // 左の端と下の端は壁なので、いつも0のまま
  if (outside(id) || x == 0u || y == 0u || (x + y) % 2u != color) { return; }
  let around = spin_at(x - 1u, y, z) + spin_at(x + 1u, y, z)
             + spin_at(x, y - 1u, z) + spin_at(x, y + 1u, z);
  // 角にふれている4マスを、左の2つと右の2つに分けて平均する
  let left = (next[index(x - 1u, y - 1u, z)] + next[index(x - 1u, y, z)]) / 2.0;
  let right = (next[index(x, y - 1u, z)] + next[index(x, y, z)]) / 2.0;
  // 角は下の段と上の段のさかいにあるので、きびしいほうの上限に合わせる
  let strength = min(push[z * p.ny + y - 1u], push[z * p.ny + y]);
  spin[index(x, y, z)] = (around + strength * (left - right)) / 4.0;
}

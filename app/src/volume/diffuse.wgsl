// 2. となりのマスと混ざる（volume.rs の diffuse）。acid を読んで next に書く
//
// 1人が1マスを受け持つ。まわりの6マスを読み、自分の1マスだけに書く。
// 読む配列と書く配列が別なので、何万人が同時に動いても、誰かが書きかえた後の値を
// 読んでしまうことがない。
//
//   新しい値 = 自分 + Σ 混ざる割合 ×（左 + 右 − 2 × 自分）      （3つの向きで足す）

@compute @workgroup_size(4, 4, 4)
fn diffuse(@builtin(global_invocation_id) id: vec3u) {
  if (outside(id)) { return; }
  let here = acid[index(id.x, id.y, id.z)];
  // 端では自分自身をとなりとみなす（外との出入りなし）。
  // 符号なし整数の 0 − 1 は、マイナスではなく巨大な数になる。先に max で1以上にしてから引く。
  // min、max と足し算は、x、y、z の3つに同時にかかる
  let lo = max(id, vec3u(1)) - 1u;
  let hi = min(id + 1u, vec3u(p.nx, p.ny, p.nz) - 1u);
  let gap = acid[index(lo.x, id.y, id.z)] + acid[index(hi.x, id.y, id.z)] - 2.0 * here;
  let height = acid[index(id.x, lo.y, id.z)] + acid[index(id.x, hi.y, id.z)] - 2.0 * here;
  let width = acid[index(id.x, id.y, lo.z)] + acid[index(id.x, id.y, hi.z)] - 2.0 * here;
  next[index(id.x, id.y, id.z)] = here + p.kx * gap + p.ky * height + p.kz * width;
}

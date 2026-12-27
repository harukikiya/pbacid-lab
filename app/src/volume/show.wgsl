// 計算の結果を、人に見せる形へ直す

// 画面に出す数字のために、高さごとの平均・最小・最大を求める。
// CPUへ読み戻すのはこれだけで、数十万マスの中身はGPUから出さない
@compute @workgroup_size(8)
fn measure(@builtin(global_invocation_id) id: vec3u) {
  let y = id.x;
  if (y >= p.ny) { return; }
  var sum = 0.0;
  var low = 1e9;
  var high = -1e9;
  for (var z = 0u; z < p.nz; z++) {
    for (var x = 0u; x < p.nx; x++) {
      let c = acid[index(x, y, z)];
      sum += c;
      low = min(low, c);
      high = max(high, c);
    }
  }
  layers[y] = vec4f(sum / f32(p.nx * p.nz), low, high, 0.0);
}

// 立体テクスチャへ写す。テクスチャにすると、マスの間をGPUがなめらかにつないでくれる。
// 平均との差にするのは、16ビットの小数が0の近くほど細かく表せるため
@compute @workgroup_size(4, 4, 4)
fn publish(@builtin(global_invocation_id) id: vec3u) {
  if (outside(id)) { return; }
  textureStore(field, id, vec4f(acid[index(id.x, id.y, id.z)] - p.level, 0.0, 0.0, 1.0));
}

// 立体の計算の共通部分。このフォルダーの計算用 .wgsl の先頭につなげて使う。
// 計算の意味は crates/pbacid-core/src/volume.rs の同じ名前の関数を参照。

struct Params {
  nx: u32, ny: u32, nz: u32, // マス数（極板の間、高さ、幅）
  supply: f32,               // 極板1枚が1刻みで出し入れする硫酸。放電なら負
  kx: f32, ky: f32, kz: f32, // となりと混ざる割合
  sink: f32,                 // 液が動く強さ
  level: f32,                // いまの平均の「比重 − 1」。表示の基準に使う
}

struct Spot {
  reach: f32, // 電流の届きやすさ
  alive: f32, // 働き
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read_write> acid: array<f32>;  // 各マスの「比重 − 1」
@group(0) @binding(2) var<storage, read_write> next: array<f32>;  // 計算の途中の値
@group(0) @binding(3) var<storage, read_write> plate: array<Spot>; // 極板の上の場所
@group(0) @binding(4) var<storage, read_write> sums: array<f32>;  // 極板ごとの合計
@group(0) @binding(5) var<storage, read_write> spin: array<f32>;  // 角での液の回る強さ
@group(0) @binding(6) var<storage, read_write> push: array<f32>;  // 段ごとの、液を動かす強さ
@group(0) @binding(7) var<storage, read_write> layers: array<vec4f>; // 高さごとの平均・最小・最大
@group(0) @binding(8) var field: texture_storage_3d<rgba16float, write>; // 描くための写し

fn index(x: u32, y: u32, z: u32) -> u32 { return (z * p.ny + y) * p.nx + x; }
fn plate_index(side: u32, y: u32, z: u32) -> u32 { return (side * p.nz + z) * p.ny + y; }
fn outside(id: vec3u) -> bool { return id.x >= p.nx || id.y >= p.ny || id.z >= p.nz; }

// マス (x, y, z) の左下の角での、液の回る強さ。壁の上では0
fn spin_at(x: u32, y: u32, z: u32) -> f32 {
  if (x == 0u || y == 0u || x == p.nx || y == p.ny) { return 0.0; }
  return spin[index(x, y, z)];
}

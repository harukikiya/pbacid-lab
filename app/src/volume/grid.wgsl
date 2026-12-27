// 立体の計算の共通部分。このフォルダーの計算用 .wgsl の先頭につなげて使う。
// 計算の意味は crates/pbacid-core/src/volume.rs の同じ名前の関数を参照。
//
// WGSLには、ほかのファイルを読み込む #include や use がない。engine.ts が文字列として
// 「この中身 ＋ react.wgsl の中身」のようにつないでから、GPUに渡している。
// だから、エラーに出る行番号は、つないだあとの行番号になる。
//
// WGSLの基本の読み方は ../fleet/fleet.wgsl の先頭にまとめた。

// 1刻みの設定値。4バイトの値が9つで36バイト。engine.ts の advance が同じ順番で書く
struct Params {
  nx: u32, ny: u32, nz: u32, // マス数（極板の間、高さ、幅）
  supply: f32,               // 極板1枚が1刻みで出し入れする硫酸。放電なら負
  kx: f32, ky: f32, kz: f32, // となりと混ざる割合
  sink: f32,                 // 液が動く強さ
  level: f32,                // いまの平均の「比重 − 1」。表示の基準に使う
}

// volume.rs の Spot（repr(C)）と同じ並び。8バイト
struct Spot {
  reach: f32, // 電流の届きやすさ
  alive: f32, // 働き
}

// 差し込み口。storage のバッファは7本で、どの端末でも使える本数（8本）に収まっている。
//
// 配列の大きさは次のとおり（値の個数）。
//   acid、next、spin   nx × ny × nz      マスごと（spin はマスの左下の角）
//   plate             2 × ny × nz       負極の全部、正極の全部の順
//   push              ny × nz           段ごと
//   sums              2 × ny + 2        高さごとの小計が極板2枚ぶん、最後に合計が2つ
//   layers            ny                高さごと
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read_write> acid: array<f32>;  // 各マスの「比重 − 1」
@group(0) @binding(2) var<storage, read_write> next: array<f32>;  // 計算の途中の値
@group(0) @binding(3) var<storage, read_write> plate: array<Spot>; // 極板の上の場所
@group(0) @binding(4) var<storage, read_write> sums: array<f32>;  // 極板ごとの合計
@group(0) @binding(5) var<storage, read_write> spin: array<f32>;  // 角での液の回る強さ
@group(0) @binding(6) var<storage, read_write> push: array<f32>;  // 段ごとの、液を動かす強さ
@group(0) @binding(7) var<storage, read_write> layers: array<vec4f>; // 高さごとの平均・最小・最大
@group(0) @binding(8) var field: texture_storage_3d<rgba16float, write>; // 描くための写し

// 立体の場所を、1列に並んだ配列の番号に直す。volume.rs の index、plate_index と同じ式
fn index(x: u32, y: u32, z: u32) -> u32 { return (z * p.ny + y) * p.nx + x; }
fn plate_index(side: u32, y: u32, z: u32) -> u32 { return (side * p.nz + z) * p.ny + y; }
// 担当は 4×4×4 人の組で配るので、マスの数が4で割り切れないと余る人が出る。その見分け
fn outside(id: vec3u) -> bool { return id.x >= p.nx || id.y >= p.ny || id.z >= p.nz; }

// マス (x, y, z) の左下の角での、液の回る強さ。壁の上では0。
// x = nx と y = ny は配列にない場所だが、壁なので0を返す
fn spin_at(x: u32, y: u32, z: u32) -> f32 {
  if (x == 0u || y == 0u || x == p.nx || y == p.ny) { return 0.0; }
  return spin[index(x, y, z)];
}

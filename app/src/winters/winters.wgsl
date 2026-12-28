// 電池1台ごとに、何日目の朝に始動できなくなるかを、季節と劣化を入れて10年ぶん計算する。
// 計算の意味は crates/pbacid-core/src/fleet/winters.rs の同じ名前の関数を参照。
//
// ../fleet/fleet.wgsl を先に読むと早い（WGSLの読み方もそちら）。違いは3つ。
//   ・気温ごとの値（Week）が、場所だけでなく週でも変わる
//   ・状態が「残量」1つから、「充電された分」と「硬くなった分」の2つに増える
//   ・10年を一度に頼まず、1年ずつ10回に分ける。長く占めると、画面が固まったり、
//     GPUに止められたりするため。途中の状態は plates に置いて、次の年に続きから始める

struct Settings { // 小数8つと整数2つで40バイト。engine.ts が同じ並びで送る
  // ここまでが fleet.rs の Common。drive_h は行ごとに変わるので、ここの値は使わない
  ocv_empty_v: f32,
  ocv_span_v: f32,
  polarization_v: f32,
  crank_loss: f32,
  drive_h: f32,
  days_per_week: f32,
  // 地図の下端と上端の、片道の走行 (時間)
  low_drive_h: f32,
  high_drive_h: f32,
  size: u32,
  year: u32, // 今回進めるのは何年目か（0から）
}

struct Climate { // fleet.rs の Climate。小数6つ
  drop_full_v: f32,
  drop_low_v: f32,
  pass_v: f32,
  kept: f32,
  loss_per_h: f32,
  exhaustion_v: f32,
}

struct Week { // winters.rs の Week。小数8つで32バイト
  air: Climate,
  charge_per_h: f32,
  harden: f32,
}

struct Plate { // winters.rs の Plate
  charged: f32,
  hard: f32,
}

@group(0) @binding(0) var<uniform> c: Settings;
@group(0) @binding(1) var<storage, read> weeks: array<Week>;         // 週 × size + 場所
@group(0) @binding(2) var<storage, read_write> plates: array<Plate>; // 年のかわり目の状態
@group(0) @binding(3) var<storage, read_write> fail_day: array<u32>; // 結果

const WEEKS_PER_YEAR = 52u; // places.rs と同じ値にする
const DAYS_PER_YEAR = 364u;
const DAY_OUT_H = 10.0;     // fleet.rs と同じ値にする

// 残量 soc で始動したときの、いちばん低い電圧 (V)。fleet.wgsl と同じ式
fn crank_v(w: Climate, soc: f32) -> f32 {
  let s = max(soc - c.crank_loss, 0.0);
  let used = 1.0 - s;
  return c.ocv_empty_v + c.ocv_span_v * s
    - (w.drop_full_v + w.drop_low_v * used * used)
    - c.polarization_v
    - w.exhaustion_v * used / max(s, 1e-3);
}

fn park(w: Climate, s: f32, hours: f32) -> f32 {
  return max(s - w.loss_per_h * hours, 0.0);
}

// 1回走る。戻れるのは full（硬くなった分を引いた、満充電の上限）まで
fn drive(w: Climate, full: f32, s: f32) -> f32 {
  return full - (full - max(s - c.crank_loss, 0.0)) * w.kept;
}

// 朝から次の朝まで
fn next_morning(w: Week, drive_h: f32, p: Plate, day: u32) -> Plate {
  let full = 1.0 - p.hard;
  var charged = 0.0;
  if (f32(day % 7u) >= c.days_per_week) {
    charged = park(w.air, p.charged, 24.0);
  } else {
    let evening = park(w.air, drive(w.air, full, p.charged), DAY_OUT_H - drive_h);
    charged = park(w.air, drive(w.air, full, evening), 24.0 - DAY_OUT_H - drive_h);
  }
  return Plate(charged, p.hard + (full - charged) * w.harden);
}

@compute @workgroup_size(8, 8)
fn one_year(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= c.size || id.y >= c.size) { return; }
  let me = id.y * c.size + id.x;
  var day = c.year * DAYS_PER_YEAR;
  var p = Plate(1.0, 0.0); // 満充電の新品
  if (c.year > 0u) {
    // 去年までに切れた電池は、もう計算しない
    if (fail_day[me] < day) { return; }
    p = plates[me];
  }
  // 片道の走行。y = 0 が下端（winters.rs の Map::drive_h_at）
  let drive_h = c.low_drive_h + (c.high_drive_h - c.low_drive_h) * f32(id.y) / f32(c.size - 1u);

  for (var week = 0u; week < WEEKS_PER_YEAR; week++) {
    var w = weeks[week * c.size + id.x];
    w.air.kept = exp(-w.charge_per_h * drive_h); // winters.rs の Week::for_drive
    for (var i = 0u; i < 7u; i++) {
      if (crank_v(w.air, p.charged) < w.air.pass_v) {
        fail_day[me] = day;
        return;
      }
      p = next_morning(w, drive_h, p, day);
      day++;
    }
  }
  plates[me] = p;
  // この年は切れなかった。「次の年の初日」を書いておくと、次の年に続きを計算する印になり、
  // 10年目が終わったときは、そのまま「10年もった」になる
  fail_day[me] = day;
}

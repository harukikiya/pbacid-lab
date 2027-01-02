//! 図にする数字を計算する。式はここに書かず、`pbacid-core` を呼ぶだけ。

use pbacid_core::cell::{Battery, BatteryParams};
use pbacid_core::patterns::weak_cell::{CellPoint, WeakCell};
use pbacid_core::volume::{plate_supply, Rates, Shape, Volume};

/// 図1で流す電流 (A)。
pub const FLOW_A: f64 = 10.0;
/// 図1で流す時間 (分)。
pub const FLOW_MIN: f64 = 30.0;
/// 図1で、流し始めから見せ終わりまで (分)。
pub const END_MIN: f64 = 90.0;

/// 硫酸の濃さを写しとる時刻 (分)。変わり方が速い、流し始めと止めた直後を細かくする。
pub const PHOTO_MIN: [f64; 14] =
    [0.0, 3.0, 7.0, 12.0, 18.0, 24.0, 30.0, 33.0, 37.0, 42.0, 48.0, 56.0, 68.0, 90.0];

/// 電解液の断面。横が極板の間、縦が高さ。奥行きは1マスだけにする。
pub const SHAPE: Shape = Shape { nx: 32, ny: 56, nz: 1 };
/// 耳のそばに電流が偏る強さ。`app/` の画面の最初の値と同じ。
const LUG_BIAS: f32 = 0.3;

/// 図1の、ある時刻の電圧。
#[derive(Clone, Copy)]
pub struct Volt {
    pub min: f64,
    /// 端子電圧 (V)。
    pub terminal: f64,
    /// 落ち着いたときの電圧 (V)。
    pub ocv: f64,
}

/// 図1: 10Aを30分流して止め、60分休ませる。
pub struct Relax {
    pub volts: Vec<Volt>,
    /// [`PHOTO_MIN`] の時刻ごとの、各マスの比重。`[y * nx + x]`、yは下から。
    pub photos: Vec<Vec<f64>>,
}

impl Relax {
    pub fn run() -> Self { Self { volts: voltage(), photos: photos() } }

    /// 時刻 `min` の電圧。ちょうど30分では、止めた直後の値を返す。
    pub fn at(&self, min: f64) -> Volt {
        *self.volts.iter().rfind(|v| v.min <= min + 1e-9).expect("0分から始まる")
    }

    /// 時刻 `min` の、比重の差。(負極の横と真ん中, 下の端と上の端)。
    pub fn uneven(&self, min: f64) -> (f64, f64) {
        let photo = &self.photos[PHOTO_MIN.iter().position(|m| *m == min).expect("写しとった時刻")];
        let Shape { nx, ny, .. } = SHAPE;
        let row = |y: usize| photo[y * nx..][..nx].iter().sum::<f64>() / nx as f64;
        let column = |x: usize| (0..ny).map(|y| photo[y * nx + x]).sum::<f64>() / ny as f64;
        (column(nx / 2) - column(0), row(0) - row(ny - 1))
    }

    /// 流し終わる直前の電圧。
    pub fn last_flowing(&self) -> Volt {
        *self.volts.iter().find(|v| v.min >= FLOW_MIN).expect("30分の点がある")
    }

    /// 止めてから、OCVとの差が `gap_v` より小さくなるまでの時間 (分)。1秒ずつ進めて数える。
    pub fn minutes_to_settle(&self, gap_v: f64) -> f64 {
        let mut b = battery();
        b.step(FLOW_A, FLOW_MIN * 60.0);
        let mut seconds = 0;
        while b.ocv_v() - b.terminal_voltage_v(0.0) >= gap_v {
            b.step(0.0, 1.0);
            seconds += 1;
        }
        f64::from(seconds) / 60.0
    }
}

fn battery() -> Battery { Battery::new(BatteryParams::automotive_12v()) }

/// 端子電圧の移り変わり。1秒ずつ進め、図に要る点だけを残す。
fn voltage() -> Vec<Volt> {
    let mut b = battery();
    let read = |b: &Battery, min: f64, current_a: f64| {
        Volt { min, terminal: b.terminal_voltage_v(current_a), ocv: b.ocv_v() }
    };
    let mut volts = vec![read(&b, 0.0, 0.0)];
    let (flow_s, end_s) = ((FLOW_MIN * 60.0) as u32, (END_MIN * 60.0) as u32);
    for second in 0..=end_s {
        // 切りかえた直後は秒の単位で動くので細かく、あとは1分ごとに残す
        let since = if second <= flow_s { second } else { second - flow_s };
        let keep = matches!(since, 0 | 5 | 10 | 20 | 30) || second % 60 == 0;
        let min = f64::from(second) / 60.0;
        // 30分の点は2つ要る。流している値と、止めた瞬間の値
        if keep && second <= flow_s { volts.push(read(&b, min, FLOW_A)); }
        if keep && second >= flow_s { volts.push(read(&b, min, 0.0)); }
        b.step(if second < flow_s { FLOW_A } else { 0.0 }, 1.0);
    }
    volts
}

/// 電解液の断面の移り変わり。
///
/// 残量は [`Battery`] で数え、その変化のぶんだけ硫酸を出し入れする。だから、断面の比重の
/// 平均と、電圧の図のOCVが、いつも同じ残量を指す。
fn photos() -> Vec<Vec<f64>> {
    let mut b = battery();
    let mut acid = Volume::new(SHAPE, b.soc(), LUG_BIAS);
    let rates = Rates::new(SHAPE, false);
    let dt_s = f64::from(rates.dt_s);
    let mut photos = Vec::new();
    for step in 0.. {
        let now_s = f64::from(step) * dt_s;
        if now_s >= PHOTO_MIN[photos.len()] * 60.0 - dt_s / 2.0 {
            photos.push(acid.acid.iter().map(|c| 1.0 + f64::from(*c)).collect());
            if photos.len() == PHOTO_MIN.len() { return photos; }
        }
        // 1刻みの途中で止めるときは、流すぶんと休むぶんに分けて進める
        let flowing_s = (FLOW_MIN * 60.0 - now_s).clamp(0.0, dt_s);
        let before = b.soc();
        b.step(FLOW_A, flowing_s);
        b.step(0.0, dt_s - flowing_s);
        acid.step(plate_supply(SHAPE, b.soc() - before) as f32, &rates);
    }
    unreachable!("PHOTO_MINを全部写したら返る")
}

/// 図2: 6つのうち1つだけ容量が60%のとき。満充電から10Aで流し続ける。
pub struct Weak {
    /// 弱いセルが1つある電池。電圧が終わりの10.5Vを割るところまで。
    pub weak: Vec<CellPoint>,
    /// 全部が健康な電池が終わるまで。
    pub healthy: Vec<CellPoint>,
}

/// 弱いセルの容量（健康なセルを1とした割合）。
pub const WEAK_RATIO: f64 = 0.6;

impl Weak {
    pub fn run() -> Self {
        let weak = WeakCell { weak_ratio: WEAK_RATIO, current_a: 10.0 };
        let healthy = weak.run();
        let end = weak.minutes_to_cutoff();
        Self { weak: healthy.iter().copied().filter(|p| p.t_min <= end).collect(), healthy }
    }

    /// 弱いセルがある電池が終わるとき。
    pub fn end(&self) -> CellPoint { *self.weak.last().expect("空ではない") }

    /// 全部が健康な電池が終わる時刻 (分)。
    pub fn healthy_end_min(&self) -> f64 { self.healthy.last().expect("空ではない").t_min }

    /// 使える時間が短くなる割合 (%)。
    pub fn lost_percent(&self) -> f64 { (1.0 - self.end().t_min / self.healthy_end_min()) * 100.0 }

    /// 時刻 `min` の、健康な電池との端子電圧の差 (V)。
    pub fn gap_v(&self, min: f64) -> f64 {
        let p = self.weak[min as usize];
        p.healthy_v() - p.pack_v()
    }
}

/// READMEの文に書く数字を、表に出す。
#[allow(dead_code)] // テストから読み込んだときは使わない
pub fn print() {
    let (r, w) = (Relax::run(), Weak::run());
    println!("\n図1  時刻       端子電圧   OCV      比重の差（左右 / 上下）");
    let flowing = r.last_flowing();
    println!("     30分 流し  {:.3} V  {:.3} V", flowing.terminal, flowing.ocv);
    for min in PHOTO_MIN {
        let (v, (sides, heights)) = (r.at(min), r.uneven(min));
        println!("     {min:>2}分       {:.3} V  {:.3} V  {sides:.3} / {heights:.3}", v.terminal, v.ocv);
    }
    println!("     OCVとの差が5mVになるまで {:.0} 分", r.minutes_to_settle(0.005));
    let end = w.end();
    println!("\n図2  終わり {} 分、全部健康なら {} 分、{:.1}% 短い",
        end.t_min, w.healthy_end_min(), w.lost_percent());
    println!("     そのとき、弱いセルの残り {:.0}%、ほかのセルの残り {:.0}%",
        end.weak_soc * 100.0, end.good_soc * 100.0);
    println!("     30分前の、健康な電池との電圧の差 {:.3} V", w.gap_v(end.t_min - 30.0));
}

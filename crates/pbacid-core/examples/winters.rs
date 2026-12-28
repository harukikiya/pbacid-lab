//! 何年目の冬に始動できなくなるかを、7か所と走行時間ごとの表にする。
//!
//! ```sh
//! cargo run --release --example winters
//! ```

use pbacid_core::fleet::places::PLACES;
use pbacid_core::fleet::winters::{first_fail_day, year_and_month, Life, Week, DAYS, HARDEN_DAYS};
use pbacid_core::fleet::{places::WEEKS_PER_YEAR, Common, Habit};

fn main() {
    let habit = Habit { dark_a: 0.03, crank_a: 150.0, drive_min: 0.0, days_per_week: 5 };
    // 平年どおりの朝と、毎朝が平年より10℃低い場合。後の3つは、硬くなる速さの仮定を変えた場合
    for (snap_c, harden_days) in [(0.0, HARDEN_DAYS), (10.0, HARDEN_DAYS), (0.0, 60.0), (0.0, 180.0)] {
        println!("\n週5日、暗電流30mA、朝は平年より{snap_c}℃低い、硬くなる時定数{harden_days}日");
        print!("片道  ");
        for p in &PLACES { print!("{:　<4}", p.name); } // 全角の空白でそろえる
        println!();
        for drive_min in [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 45.0, 60.0] {
            print!("{drive_min:2}分 ");
            for place in 0..PLACES.len() {
                let life = Life { habit, snap_c, harden_days };
                let year: Vec<_> =
                    (0..WEEKS_PER_YEAR).map(|w| Week::new(&life, place as f64, w)).collect();
                let c = Common { drive_h: drive_min / 60.0, ..Common::new(&habit) };
                match first_fail_day(&c, &year, |_, _| {}) {
                    DAYS => print!(" 10年もつ"),
                    day => {
                        let (year, month) = year_and_month(day);
                        print!(" {year}年{month:2}月");
                    }
                }
            }
            println!();
        }
    }
}

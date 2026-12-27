//! CLIデモ: 6つのパターンを既定の条件で計算し、要点を1行ずつ出す。
//!
//! 実行: `cargo run --example patterns`
//!
//! `web/patterns.html` を開いたときの数字と見比べると、JSに写した式が
//! 合っているか確かめられる。

use pbacid_core::patterns::{
    cold_crank::ColdCrank, crank_pass_v, parked::Parked, short_trips::ShortTrips,
    stratification::Electrolyte, sulfation::Sulfation, weak_cell::WeakCell,
};

fn main() {
    let warm = ColdCrank { temperature_c: 25.0, soc: 0.9, current_a: 150.0 };
    let cold = ColdCrank { temperature_c: -10.0, ..warm };
    println!(
        "寒い朝の始動   : −10℃で最低 {:.2} V（25℃では {:.2} V、目安 {:.2} V）",
        cold.min_voltage_v(), warm.min_voltage_v(), crank_pass_v(-10.0),
    );

    let parked = Parked { dark_a: 0.05, temperature_c: 10.0, initial_soc: 0.9, crank_a: 150.0 };
    let last = parked.last_startable_day(365).unwrap();
    println!(
        "暗電流の放置   : 50mAで {last} 日目まで始動できる（残量 {:.1} %）",
        parked.run(last)[last as usize].soc * 100.0,
    );

    let trips = ShortTrips { drive_min: 10.0, days_per_week: 5, dark_a: 0.03, temperature_c: 10.0 };
    println!("ちょい乗り     : 片道10分・週5日なら残量 {:.1} % で釣り合う", trips.balance_soc() * 100.0);

    let sulfation = Sulfation { soc_left: 0.3, weeks: 8, temperature_c: 25.0, harden_days: 90.0 };
    println!("サルフェーション: 残量30%で8週間置くと容量は {:.1} %", sulfation.capacity_after() * 100.0);

    let mut e = Electrolyte::new(0.4);
    e.advance(-5.0, 6.0, false);
    println!("成層化         : 充電直後の比重は上 {:.3}、下 {:.3}、平均 {:.3}", e.top(), e.bottom(), e.mean());
    e.advance(0.0, 72.0, false);
    println!("                 3日置くと上 {:.3}、下 {:.3}", e.top(), e.bottom());

    let weak = WeakCell { weak_ratio: 0.6, current_a: 10.0 };
    let good = WeakCell { weak_ratio: 1.0, ..weak };
    println!(
        "弱いセル       : 終止電圧まで {:.0} 分（全部健康なら {:.0} 分）",
        weak.minutes_to_cutoff(), good.minutes_to_cutoff(),
    );
}

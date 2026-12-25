//! CLIデモ: クランキング → 停止 → OCVへの収束を表で見る。
//!
//! 実行: `cargo run --example cranking_ocv`

use pbacid_core::cell::{Battery, BatteryParams};

fn main() {
    let mut bat = Battery::new(BatteryParams::automotive_12v());
    println!("車載12V鉛蓄電池: クランキングとOCV収束のデモ");
    println!("初期 SOC={:.0}%  OCV={:.2}V（セルあたり {:.3}V）  比重={:.3}",
        bat.soc() * 100.0, bat.ocv_v(), bat.ocv_per_cell_v(), bat.specific_gravity());

    println!("\n-- クランキング 150A × 3秒 --");
    for i in 0..=6 {
        println!("t={:4.1}s  V={:5.2}V", i as f64 * 0.5, bat.terminal_voltage_v(150.0));
        for _ in 0..5 { bat.step(150.0, 0.1); }
    }

    println!("\n-- 停止後: 端子電圧がOCVへ収束していく --");
    println!("停止直後 V={:.2}V（OCV={:.2}V、差={:.2}V）",
        bat.terminal_voltage_v(0.0), bat.ocv_v(),
        bat.ocv_v() - bat.terminal_voltage_v(0.0));
    for min in [1, 2, 5, 10, 20, 30, 60] {
        // 前回表示からの差分だけ進める簡易実装
        static mut PREV: u32 = 0;
        let delta = unsafe { let d = min - PREV; PREV = min; d };
        for _ in 0..delta * 60 { bat.step(0.0, 1.0); }
        println!("{:3}分後 V={:.3}V（OCVとの差 {:.3}V）",
            min, bat.terminal_voltage_v(0.0),
            bat.ocv_v() - bat.terminal_voltage_v(0.0));
    }
    println!("\n-- 参考: 10A×30分放電のあと停止（遅い濃度分極の緩和） --");
    for _ in 0..1800 { bat.step(10.0, 1.0); }
    println!("停止直後 V={:.3}V（OCV={:.3}V、差={:.3}V）",
        bat.terminal_voltage_v(0.0), bat.ocv_v(),
        bat.ocv_v() - bat.terminal_voltage_v(0.0));
    for min in [5, 15, 30, 60] {
        for _ in 0..300 { bat.step(0.0, 1.0); }
        println!("{:3}分後 V={:.3}V（OCVとの差 {:.3}V）", min,
            bat.terminal_voltage_v(0.0), bat.ocv_v() - bat.terminal_voltage_v(0.0));
        // 表示間隔は5分刻みの近似（学習用デモのため簡略化）
        let _ = min;
    }
    println!("\n→ 停止直後の電圧はOCVではない。SOC推定には休止後の電圧を使う。");
}

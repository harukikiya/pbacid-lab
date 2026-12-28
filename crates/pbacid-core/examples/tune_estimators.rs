//! 推定器の調整: 同じ96台で3つの推定を走らせ、外れがいちばん小さくなる値を探す。
//!
//! 実行: `cargo run --release --example tune_estimators`（数秒）
//!
//! `estimate::Tuning::chosen` の値は、この表を見て決めた。数字は、2日目からの
//! 「その日いちばんの外れ」の平均（ポイント）で、小さいほどよい。
//! 後ろの3つの数字は、使い方ごと（通勤、配達、置きっぱなし）の内訳。

use pbacid_core::estimate::{usage::{Diary, Usage}, Case, Racer, Rules, Tuning, METHODS, RANGES};

/// 試す電池の数。
const CASES: usize = 96;

/// 7つのずれを、範囲の中ででたらめに選ぶ。毎回同じ並びになる。
fn cases() -> Vec<Case> {
    let mut seed = 88_172_645_463_325_252u64;
    let mut random = || { // xorshift: ずらして混ぜるだけの、短い乱数
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    (0..CASES).map(|_| Case::from_array(RANGES.map(|r| r.low + (r.high - r.low) * random()))).collect()
}

/// 使い方ごとの、推定ごとの、外れの平均。
fn score(diaries: &[Diary], cases: &[Case], tuning: Tuning) -> Vec<[f32; METHODS]> {
    let rules = Rules::new(tuning);
    diaries.iter().map(|d| {
        let mut sum = [0.0; METHODS];
        for case in cases {
            let mut racer = Racer::new(&rules, case);
            for (day, w) in d.days.windows(2).enumerate() {
                let worst = racer.day(&rules, case, &d.moments[w[0] as usize..w[1] as usize]);
                if day == 0 { continue; } // 最初の日は、思い込みを直している途中なので数えない
                for (s, miss) in sum.iter_mut().zip(worst) { *s += miss.abs() * 100.0; }
            }
        }
        sum.map(|s| s / (cases.len() * (d.days.len() - 2)) as f32)
    }).collect()
}

fn main() {
    let diaries: Vec<_> = Usage::ALL.iter().map(|u| u.diary()).collect();
    let cases = cases();
    let base = Tuning::chosen();
    let show = |method: usize, label: String, tuning: Tuning| {
        let parts: Vec<_> = score(&diaries, &cases, tuning).iter().map(|s| s[method]).collect();
        let mean = parts.iter().sum::<f32>() / parts.len() as f32;
        println!("  {label:<34} {mean:5.2}   {:5.2} {:5.2} {:5.2}", parts[0], parts[1], parts[2]);
    };

    println!("電流の積算（調整する所がない）");
    show(0, "そのまま".into(), base);
    println!("休んだ電圧で直す: 1区間の長さ");
    for minutes in [10.0, 20.0, 30.0, 60.0, 90.0, 120.0] {
        show(1, format!("{minutes}分 × 3"), Tuning { rest_span_s: minutes * 60.0, ..base });
    }
    println!("オブザーバ: 差が3分の1に縮むまでの時間と、I項");
    for hours in [1.0, 2.0, 4.0, 8.0, 16.0] {
        show(2, format!("{hours}時間、I項なし"), Tuning { observer_p: 1.0 / (hours * 3600.0), ..base });
    }
    for i in [1e-10, 1e-9, 1e-8] {
        show(2, format!("8時間、I項 {i:e}"), Tuning { observer_i: i, ..base });
    }
    println!("EKF: 残量のあやしさの増えかたと、分極の外れの見込み");
    for drift in [1e-5, 3e-5, 1e-4] {
        for slow_v in [0.01, 0.04, 0.08] {
            let label = format!("{drift:e}/√秒、{:.0}mV", slow_v * 1000.0);
            show(3, label, Tuning { kalman_drift: drift, kalman_slow_v: slow_v, ..base });
        }
    }
}

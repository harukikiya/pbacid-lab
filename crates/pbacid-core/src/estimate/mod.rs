//! 残量の推定くらべ: 正解を知っているシミュレーターで、4つの推定を競わせる。
//!
//! 実際の車では、ほんとうの残量は測れない。シミュレーターなら答えを知っているので、
//! 推定がどれだけ外れたかを1刻みごとに確かめられる。

pub mod belief;
pub mod coulomb;
pub mod kalman;
pub mod observer;
pub mod rest_ocv;
pub mod truth;
pub mod usage;

use crate::cell::BatteryParams;
use usage::NOISE_V;

/// ほんとうの、最初の残量（0〜1）。
pub const START_SOC: f32 = 0.70;

// ===== ずれの条件 =====

/// 1台ぶんのずれ。推定器はこの7つを知らない。
///
/// `repr(C)` で7つの小数が並ぶので、番号でも選べる（[`Case::to_array`]）。
/// 画面の「横軸」「縦軸」は、この番号で指定する。
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Case {
    /// 0: 電流計のずれ (A)。いつもこれだけ多く出る。
    pub current_offset_a: f32,
    /// 1: 電圧計とOCV表のずれ (V)。いつもこれだけ高く出る。
    pub voltage_offset_v: f32,
    /// 2: 最初の思い込みのずれ（残量、0〜1の割合）。
    pub start_error: f32,
    /// 3: 実際の容量。新品を1とする。
    pub health: f32,
    /// 4: 実際の内部抵抗。設計値を1とする。
    pub resistance: f32,
    /// 5: 充電を続けたときにたまる表面電荷 (V)。
    pub surface_v: f32,
    /// 6: 充電で入る割合（0〜1）。設計値は0.90。
    pub charge_in: f32,
}

/// ずれの範囲と、ふつうの大きさ。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Range {
    /// 地図の左端・下端の値。
    pub low: f32,
    /// 地図の右端・上端の値。
    pub high: f32,
    /// 地図の軸に選ばないときの値。
    pub usual: f32,
}

/// 7つのずれの範囲。[`Case`] と同じ順番。
///
/// どれも、違いが見えるように置いた仮定。センサーの2つは、公開されている車載用の
/// 測定IC（NXP MM912_637）のデータシートで大きさの見当をつけた。ICだけなら、電流は
/// 0.5µVまで（100µΩの抵抗で測ると5mA）、電圧は0.15%まで（12.6Vで約19mV）ずれる。
/// 実際には、測る抵抗や配線、OCV表の誤差も加わるので、範囲はそれより広く取った。
pub const RANGES: [Range; 7] = [
    Range { low: -0.05, high: 0.05, usual: 0.005 },
    Range { low: -0.03, high: 0.03, usual: 0.01 },
    Range { low: -0.30, high: 0.30, usual: 0.0 },
    Range { low: 0.50, high: 1.10, usual: 0.85 },
    Range { low: 1.0, high: 3.0, usual: 1.3 },
    Range { low: 0.0, high: 0.15, usual: 0.05 },
    Range { low: 0.80, high: 1.00, usual: 0.85 },
];

impl Case {
    /// 設計値のとおりの新品で、センサーにもずれがない。
    pub fn design() -> Self {
        Self {
            current_offset_a: 0.0,
            voltage_offset_v: 0.0,
            start_error: 0.0,
            health: 1.0,
            resistance: 1.0,
            surface_v: 0.0,
            charge_in: BatteryParams::automotive_12v().charge_efficiency as f32,
        }
    }

    /// どれも少しずつずれた、ふつうの電池（[`RANGES`] の `usual`）。
    pub fn usual() -> Self { Self::from_array(RANGES.map(|r| r.usual)) }

    /// 番号で選べる配列にする。
    pub fn to_array(self) -> [f32; 7] {
        [
            self.current_offset_a, self.voltage_offset_v, self.start_error, self.health,
            self.resistance, self.surface_v, self.charge_in,
        ]
    }

    /// 配列から戻す。
    pub fn from_array(a: [f32; 7]) -> Self {
        let [current_offset_a, voltage_offset_v, start_error, health, resistance, surface_v, charge_in] = a;
        Self { current_offset_a, voltage_offset_v, start_error, health, resistance, surface_v, charge_in }
    }
}

// ===== 調整の値 =====

/// 推定器の調整。直す強さと、電圧を使ってよいかの線引き。
///
/// `race.wgsl` の `Tuning` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Tuning {
    /// 休んだ電圧で直す: 電圧を平均する1区間の長さ (秒)。3区間そろうと直せる。
    pub rest_span_s: f32,
    /// 休んだ電圧で直す: これより電流が小さければ休みとみなす (A)。
    pub rest_a: f32,
    /// 休んだ電圧で直す: 3点の差がこれより小さければ、落ち着いたとみなす (V)。
    pub settled_v: f32,
    /// 休んだ電圧で直す: 差が縮む割合の上限。1に近いほど、ノイズに弱い先読みも許す。
    pub shrink_max: f32,
    /// 休んだ電圧で直す: 先読みしてよい電圧の幅 (V)。
    pub ahead_max_v: f32,
    /// オブザーバ: 差1Vにつき、1秒で残量をいくつ戻すか (1/(V·秒))。
    pub observer_p: f32,
    /// オブザーバ: 差の合計1V·秒につき、1秒で残量をいくつ戻すか (1/(V·秒²))。
    pub observer_i: f32,
    /// EKF: 最初の残量のあやしさ（標準偏差、0〜1の割合）。
    pub kalman_start: f32,
    /// EKF: 数えているだけで増える、残量のあやしさ（1秒あたりの標準偏差、1/√秒）。
    pub kalman_drift: f32,
    /// EKF: 分極の予想がどれくらい外れると見ておくか（標準偏差、V）。
    pub kalman_slow_v: f32,
    /// EKF: 電圧計のノイズ（標準偏差、V）。
    pub kalman_noise_v: f32,
}

impl Tuning {
    /// 選んだ値。
    pub fn chosen() -> Self {
        Self {
            rest_span_s: 3600.0,
            rest_a: 0.5,
            settled_v: 0.008,
            shrink_max: 0.8,
            ahead_max_v: 0.04,
            observer_p: 1.0 / (8.0 * 3600.0), // 差が約3分の1に縮むまで8時間
            observer_i: 0.0,
            kalman_start: 0.15,
            kalman_drift: 3e-5, // 1時間で約0.2ポイント、1日で約0.9ポイント
            kalman_slow_v: 0.04,
            kalman_noise_v: NOISE_V as f32,
        }
    }
}

//! # pbacid-core — 車載鉛蓄電池の教育用モデル
//!
//! 車載用12V鉛蓄電池（6セル直列のスターターバッテリー）を題材に、
//! 充放電・開回路電圧（OCV: Open Circuit Voltage）への収束（緩和）・
//! 電解液中の硫酸の拡散と成層化を、学習目的で単純化してモデル化したクレート。
//!
//! ## 化学反応（全体）
//!
//! 放電方向に書くと:
//!
//! ```text
//! Pb + PbO2 + 2H2SO4  →  2PbSO4 + 2H2O
//! （負極） （正極）  （電解液）     （両極）   （水）
//! ```
//!
//! 放電では硫酸が消費されて水が生成するため、電解液の比重は下がる。
//! 充電では逆反応が進み比重は上がる。この「比重 ⇔ 充電状態（SOC）」の
//! 対応が、鉛蓄電池でSOC推定にOCV（や比重）を使える理由である。
//!
//! ## このクレートの構成
//!
//! - [`cell`]: バッテリー本体のモデル。SOC、OCV曲線、内部抵抗、
//!   Peukert効果、温度依存、そして**分極の緩和によるOCVへの収束**。
//! - [`diffusion`]: 電極間の硫酸濃度分布の2D拡散グリッド（CPU参照実装）。
//!   Web側（WebGPUコンピュート）はこの参照実装と同じ式をGPUで計算する。
//! - [`patterns`] は、見たい現象を1つに絞った6つの計算。
//! - [`volume`]: 電解液を立体のマスに分けて解く（WebGPU版の参照実装）。
//! - [`fleet`]: 条件を少しずつ変えた電池の大群を、1年ぶん計算する（WebGPU版の参照実装）。
//!
//! ## 前提と省略（重要）
//!
//! - **教育用モデル**であり、実電池の設計・診断・安全判断には使えない。
//! - [`cell`] と [`diffusion`] では、セル間ばらつき、ガス発生（過充電時の水分解）、
//!   自己放電の詳細、サルフェーションの進行、極板劣化・容量低下はモデル化していない
//!   （原理ドキュメント `docs/principles.md` に解説のみ）。一部は [`patterns`] で、
//!   1つの現象だけを取り出して扱う。
//! - 係数（内部抵抗、Peukert指数、緩和時定数など）は典型値のオーダーで
//!   置いたもので、特定製品の実測値ではない。
//!
//! ## 例: クランキング後にOCVへ収束する様子
//!
//! ```
//! use pbacid_core::cell::{Battery, BatteryParams};
//!
//! let mut bat = Battery::new(BatteryParams::automotive_12v());
//! // クランキング: 150Aを3秒放電
//! for _ in 0..30 { bat.step(150.0, 0.1); }
//! let v_crank_end = bat.terminal_voltage_v(150.0);
//! // 停止して30分放置（電流ゼロ）→ 分極が緩和しOCVへ漸近する
//! for _ in 0..1800 { bat.step(0.0, 1.0); }
//! let v_rest = bat.terminal_voltage_v(0.0);
//! assert!(v_rest > v_crank_end);
//! assert!((v_rest - bat.ocv_v()).abs() < 0.05); // ほぼOCVに収束
//! ```

pub mod cell;
pub mod diffusion;
pub mod estimate;
pub mod fleet;
pub mod patterns;
pub mod volume;

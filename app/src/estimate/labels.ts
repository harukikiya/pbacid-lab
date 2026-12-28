// ずれと推定の名前、数字の書きかた。値の範囲はRust（estimate/mod.rs の RANGES）にある。

/** 画面用に、符号を必ず付け、ハイフンをマイナス記号へ変える。0は±0とする。 */
export const signed = (v: number, digits = 0) => {
  const text = Math.abs(v).toFixed(digits);
  if (Number(text) === 0) return `±${text}`;
  return (v > 0 ? "+" : "−") + text;
};

/** 7つのずれ。Rustの `Case` と同じ順番で、この番号を地図の軸の指定に使う。 */
export const ERRORS: { name: string; show: (v: number) => string }[] = [
  { name: "電流計のずれ", show: (v) => `${signed(v * 1000)}mA` },
  { name: "電圧計とOCV表のずれ", show: (v) => `${signed(v * 1000)}mV` },
  { name: "最初の思い込みのずれ", show: (v) => `${signed(v * 100)}ポイント` },
  { name: "実際の容量", show: (v) => `新品の${Math.round(v * 100)}%` },
  { name: "実際の内部抵抗", show: (v) => `設計値の${v.toFixed(1)}倍` },
  { name: "表面電荷", show: (v) => `${Math.round(v * 1000)}mV` },
  { name: "充電で入る割合", show: (v) => `${Math.round(v * 100)}%` },
];

/** 4つの推定。計算結果の並びと同じ順番。 */
export const METHOD_NAMES = ["電流の積算", "休んだ電圧で直す", "オブザーバ", "EKF"];

/** 外れを「+3.2」のようなポイントの文字にする。 */
export const points = (miss: number) => signed(miss * 100, 1);

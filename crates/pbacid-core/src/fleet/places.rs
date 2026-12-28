//! 日本の7か所の、季節の気温。
//!
//! 使うのは気象庁の「平年値」。1991〜2020年の30年を月ごとに平均した値で、**その場所の
//! ふつうの年**を表す。ある年のいちばん寒い朝は、これよりずっと冷える。
//!
//! 出典: 気象庁ホームページ「過去の気象データ検索 > 平年値（年・月ごとの値）」。
//! 2026年12月27日と28日に見た。下の表は数を書き写したもので、週ごとの値と、場所と場所の
//! あいだの値は、このファイルで直線でつないで作った（気象庁の値ではない）。
//!
//! ```text
//! https://www.data.jma.go.jp/stats/etrn/view/nml_sfc_ym.php?prec_no=44&block_no=47662
//!                                                            ↑ 場所ごとに変わる（表のコメント）
//! ```
//!
//! ## なぜ「場所」を軸にするか
//!
//! 冬がどれだけ寒いかと、夏がどれだけ暑いかは、別々に動かせる数ではない。軸を「1月の気温」に
//! すると夏の気温を勝手に決めることになるので、実際にある組み合わせを、寒い順に並べた。

/// 1年を何週とするか。7日 × 52週 = 364日で、暦より1日短い。
///
/// 週で数えるのは、乗る日が週単位で決まるため。1日の差は、10年で10日にしかならない。
pub const WEEKS_PER_YEAR: u32 = 52;

/// 計算を始める月（0が1月）。3は4月。新しい電池を春に載せた、とする仮定。
pub const FIRST_MONTH: u32 = 3;

/// 場所の気温の平年値 (℃)。どちらの表も1月から12月まで。
#[derive(Debug, Clone, Copy)]
pub struct Place {
    /// 地名。
    pub name: &'static str,
    /// 1日の平均気温。
    pub mean_c: [f64; 12],
    /// 1日のいちばん低い気温（日最低気温）。
    pub low_c: [f64; 12],
}

/// 地図の横に、左から並べる場所。1年の平均も、冬の各月も、右へ行くほど暖かい（テストあり）。
/// 夏は逆になる所がある（8月の大阪は29.0℃、鹿児島は28.8℃）。
pub const PLACES: [Place; 7] = [
    Place { // prec_no=12, block_no=47407
        name: "旭川",
        mean_c: [-7.0, -6.0, -1.4, 5.6, 12.3, 17.0, 20.7, 21.2, 16.4, 9.4, 2.3, -4.2],
        low_c: [-11.7, -11.8, -6.1, 0.2, 6.1, 12.0, 16.4, 16.9, 11.7, 4.4, -1.5, -8.0],
    },
    Place { // 14, 47412
        name: "札幌",
        mean_c: [-3.2, -2.7, 1.1, 7.3, 13.0, 17.0, 21.1, 22.3, 18.6, 12.1, 5.2, -0.9],
        low_c: [-6.4, -6.2, -2.4, 3.4, 9.0, 13.4, 17.9, 19.1, 14.8, 8.0, 1.6, -4.0],
    },
    Place { // 34, 47590
        name: "仙台",
        mean_c: [2.0, 2.4, 5.5, 10.7, 15.6, 19.2, 22.9, 24.4, 21.2, 15.7, 9.8, 4.5],
        low_c: [-1.3, -1.1, 1.4, 6.3, 11.7, 16.1, 20.2, 21.6, 18.0, 11.9, 5.6, 0.9],
    },
    Place { // 44, 47662
        name: "東京",
        mean_c: [5.4, 6.1, 9.4, 14.3, 18.8, 21.9, 25.7, 26.9, 23.3, 18.0, 12.5, 7.7],
        low_c: [1.2, 2.1, 5.0, 9.8, 14.6, 18.5, 22.4, 23.5, 20.3, 14.8, 8.8, 3.8],
    },
    Place { // 62, 47772
        name: "大阪",
        mean_c: [6.2, 6.6, 9.9, 15.2, 20.1, 23.6, 27.7, 29.0, 25.2, 19.5, 13.8, 8.7],
        low_c: [3.0, 3.2, 6.0, 10.9, 16.0, 20.3, 24.6, 25.8, 21.9, 16.0, 10.2, 5.3],
    },
    Place { // 88, 47827
        name: "鹿児島",
        mean_c: [8.7, 9.9, 12.8, 17.1, 21.0, 24.0, 28.1, 28.8, 26.3, 21.6, 16.2, 10.9],
        low_c: [4.9, 5.8, 8.7, 12.9, 17.3, 21.3, 25.3, 26.0, 23.2, 18.0, 12.2, 6.9],
    },
    Place { // 91, 47936
        name: "那覇",
        mean_c: [17.3, 17.5, 19.1, 21.5, 24.2, 27.2, 29.1, 29.0, 27.9, 25.5, 22.5, 19.0],
        low_c: [14.9, 15.1, 16.7, 19.1, 22.1, 25.2, 27.0, 26.8, 25.8, 23.5, 20.4, 16.8],
    },
];

/// ある週の気温 (℃)。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weather {
    /// 1日の平均。充電、自己放電、結晶の育ち方に使う。
    pub mean_c: f64,
    /// 1日のいちばん低い気温。朝の始動に使う。
    pub low_c: f64,
}

/// 場所 `place` の、`week` 週目（0が4月の初め）の気温。
///
/// `place` は [`PLACES`] の番号。2.5なら仙台と東京のちょうど中間とする。
pub fn weather(place: f64, week: u32) -> Weather {
    // 左どなりの場所の番号と、そこから右へどれだけ進んだか（0〜1）
    let left = (place as usize).min(PLACES.len() - 2);
    let step = place - left as f64;
    let at = |months: fn(&Place) -> &[f64; 12]| {
        let [a, b] = [left, left + 1].map(|i| in_week(months(&PLACES[i]), week));
        a + (b - a) * step
    };
    Weather { mean_c: at(|p| &p.mean_c), low_c: at(|p| &p.low_c) }
}

/// 月ごとの値から、`week` 週目の値を読む。
///
/// 月の平均は「月のまん中の値」とみなし、まん中とまん中を直線でつなぐ。階段のままだと、
/// 月が変わった日に気温が跳んで、始動できなくなる日が月の初めに集まってしまう。
fn in_week(months: &[f64; 12], week: u32) -> f64 {
    // 週のまん中が、1月の初めから何か月目か。0.5を引くと、月のまん中がちょうど整数になる
    let month = FIRST_MONTH as f64 + (week as f64 + 0.5) * 12.0 / WEEKS_PER_YEAR as f64 - 0.5;
    let before = month as usize; // 小数を切り捨てて、手前の月にする
    let (a, b) = (months[before % 12], months[(before + 1) % 12]); // 12月の次は1月
    a + (b - a) * (month - before as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_get_warmer_to_the_right() {
        for pair in PLACES.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            assert!(a.mean_c.iter().sum::<f64>() < b.mean_c.iter().sum::<f64>(), "{}", a.name);
            for m in [10, 11, 0, 1, 2] { // 11月から3月（0が1月）
                assert!(a.mean_c[m] < b.mean_c[m] && a.low_c[m] < b.low_c[m], "{} {}月", a.name, m + 1);
            }
        }
    }

    #[test]
    fn weeks_follow_the_months() {
        let year = |place| (0..WEEKS_PER_YEAR).map(move |w| weather(place, w));
        // 1月のまん中は、4月から数えて9か月半。41週目にあたる
        assert!((weather(3.0, 41).low_c - 1.2).abs() < 0.1, "東京の1月の朝は1.2℃");
        assert!((weather(0.0, 41).mean_c - -7.0).abs() < 0.1, "旭川の1月の平均は−7.0℃");
        // 1年の平均は、月の平均の平均とほぼ同じ
        let mean = year(3.0).map(|w| w.mean_c).sum::<f64>() / WEEKS_PER_YEAR as f64;
        assert!((mean - PLACES[3].mean_c.iter().sum::<f64>() / 12.0).abs() < 0.05);
        // となりの週との差は小さい（月の変わり目で跳ばない）
        for w in 0..WEEKS_PER_YEAR {
            let next = weather(3.0, (w + 1) % WEEKS_PER_YEAR);
            assert!((next.mean_c - weather(3.0, w).mean_c).abs() < 1.5);
        }
    }

    #[test]
    fn between_two_places_is_halfway() {
        let [a, b, mid] = [2.0, 3.0, 2.5].map(|p| weather(p, 40));
        assert!((mid.mean_c - (a.mean_c + b.mean_c) / 2.0).abs() < 1e-12);
        assert_eq!(weather(6.0, 0).mean_c, in_week(&PLACES[6].mean_c, 0), "右端は那覇そのもの");
    }
}

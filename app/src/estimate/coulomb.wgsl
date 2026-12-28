// 推定1: 電流の積算。意味は crates/pbacid-core/src/estimate/coulomb.rs を参照。

fn coulomb_step(b: Belief, soc: f32, seen: Seen) -> f32 { return count(b, soc, seen); }

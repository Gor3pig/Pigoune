const HIGHEST_KNOT: u32 = 0xfff;

fn mixed(seed: u32, salt: u32, index: u32) -> u64 {
    let mut value = ((u64::from(seed) << 32) ^ (u64::from(salt) << 12) ^ u64::from(index))
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "only the 24 high bits of the draw are kept"
)]
pub(super) fn signed(seed: u32, salt: u32, index: u32) -> f32 {
    let unit = (mixed(seed, salt, index) >> 40) as f32 / 16_777_216.0;
    unit.mul_add(2.0, -1.0)
}

pub(super) fn side(seed: u32, salt: u32, index: u32) -> f32 {
    if signed(seed, salt, index) > 0.0 {
        1.0
    } else {
        -1.0
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float cast saturates, and a count is never negative"
)]
pub(super) fn whole(value: f32) -> u32 {
    value as u32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the counts of a drawing stay far below 24 bits"
)]
pub(super) fn real(value: u32) -> f32 {
    value as f32
}

pub(super) struct Drift {
    pub seed: u32,
    pub salt: u32,
}

impl Drift {
    pub fn at(&self, position: f32) -> f32 {
        let floor = position.floor();
        let share = position - floor;
        let eased = share * share * share * (share * (share * 6.0 - 15.0) + 10.0);
        let knot = whole(floor);
        let from = signed(self.seed, self.salt, knot & HIGHEST_KNOT);
        let to = signed(self.seed, self.salt, knot.wrapping_add(1) & HIGHEST_KNOT);
        from + (to - from) * eased
    }
}

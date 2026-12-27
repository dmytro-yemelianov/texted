//! Chance that is the same for the same seed on every machine.
#[derive(Clone, Debug)]
pub struct Random(u64);
impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    /// The chance of one thing among many, whatever the order they are made in.
    pub fn of(seed: u64, one: u64) -> Self {
        Self(Self(seed ^ one.wrapping_mul(0xd6e8_feb8_6659_fd93)).next())
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// From 0 up to 1.
    pub fn share(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn within(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.share()
    }
    /// About a normal spread around 0 by 1.
    pub fn normal(&mut self) -> f32 {
        // Four shares are near enough, and take no logarithm.
        let sum: f32 = (0..4).map(|_| self.share()).sum();
        (sum - 2.) * 3f32.sqrt()
    }
}
/// Smooth hills from -1 to 1, one to a unit of length.
pub fn hills(seed: u32, x: f32, y: f32) -> f32 {
    let at = |i: f32, j: f32| {
        let own = (i as i32 as u32).wrapping_mul(0x9e37_79b1)
            ^ (j as i32 as u32).wrapping_mul(0x85eb_ca77)
            ^ seed;
        Random::new(own.into()).share() * 2. - 1.
    };
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (ease(x - i), ease(y - j));
    let row = |j: f32| at(i, j) + (at(i + 1., j) - at(i, j)) * u;
    row(j) + (row(j + 1.) - row(j)) * v
}

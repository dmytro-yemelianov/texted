//! Points and directions in space: `x` to the right, `y` down the page, `z` up from it.
pub type V = [f32; 3];

pub const UP: V = [0., 0., 1.];
pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn by(a: V, k: f32) -> V {
    a.map(|v| v * k)
}
pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn long(a: V) -> f32 {
    dot(a, a).sqrt()
}
pub fn unit(a: V) -> V {
    by(a, 1. / long(a).max(1e-6))
}
/// The part of `a` that is square to the unit vector `to`, as long as one.
pub fn square(a: V, to: V) -> V {
    unit(sub(a, by(to, dot(a, to))))
}
/// Three directions square to each other.
#[derive(Clone, Copy, Debug)]
pub struct Frame3(pub [V; 3]);
impl Frame3 {
    /// A place given along the three directions.
    pub fn out(&self, p: V) -> V {
        let [a, b, c] = self.0;
        add(add(by(a, p[0]), by(b, p[1])), by(c, p[2]))
    }
    /// The same place seen from within.
    pub fn within(&self, p: V) -> V {
        self.0.map(|d| dot(d, p))
    }
}
/// The direction to the left of one that lies on the page, seen from above.
pub fn left(of: V) -> V {
    unit([of[1], -of[0], 0.])
}

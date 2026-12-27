//! What lies under the sheet: a hard table keeps the paper flat, a pile of sheets gives way.
use crate::{
    plane::{rows, Plane},
    random::hills,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backing {
    /// How far it gives way under a pen: 0 is a rock, 1 a few sheets of the same paper.
    pub give: f32,
    /// How broad the dent around a line is, in millimetres.
    pub broad: f32,
    /// How plainly its own surface comes through the sheet, from 0 to 1.
    pub grain: f32,
    pub surface: Surface,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Even,
    /// Long veins across the page.
    Wood,
    Woven,
}
impl Backing {
    /// More pages of a notebook.
    pub const SHEETS: Self = Self {
        give: 1.,
        broad: 0.13,
        grain: 0.,
        surface: Surface::Even,
    };
    /// A thick pad, as in an office.
    pub const PAD: Self = Self {
        give: 1.45,
        broad: 0.2,
        ..Self::SHEETS
    };
    /// A single sheet on a wooden table.
    pub const TABLE: Self = Self {
        give: 0.4,
        broad: 0.07,
        grain: 0.6,
        surface: Surface::Wood,
    };
    pub const GLASS: Self = Self {
        give: 0.12,
        broad: 0.04,
        ..Self::SHEETS
    };
    /// A knee, a tablecloth.
    pub const CLOTH: Self = Self {
        give: 1.7,
        broad: 0.32,
        grain: 0.8,
        surface: Surface::Woven,
    };
    pub const ALL: [(&'static str, Self); 5] = [
        ("sheets", Self::SHEETS),
        ("pad", Self::PAD),
        ("table", Self::TABLE),
        ("glass", Self::GLASS),
        ("cloth", Self::CLOTH),
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|b| b.1)
    }
    /// The hills of its surface as the sheet passes them on, around 0. None if it is even.
    pub(crate) fn hills(&self, size: [usize; 2], scale: f32, seed: u32) -> Option<Plane> {
        if self.grain <= 0. || self.surface == Surface::Even {
            return None;
        }
        let mut all = Plane::new(size[0], size[1]);
        let wave = |salt: u32, x: f32, y: f32| 0.5 * hills(seed ^ salt, x, y);
        rows(&mut all.at, size[0], |j, row| {
            let y = j as f32 / scale;
            for (i, v) in row.iter_mut().enumerate() {
                let x = i as f32 / scale;
                *v = self.grain
                    * match self.surface {
                        Surface::Even => 0.,
                        Surface::Wood => {
                            // Veins wind a little, and pores are cut deep between them.
                            let y = y + 1.2 * wave(0x61, x / 31., y / 9.);
                            let vein = wave(0x62, x / 40., y / 0.55);
                            let pore = (wave(0x63, x / 3.5, y / 0.16) - 0.22).max(0.);
                            0.6 * vein - 1.6 * pore
                        }
                        Surface::Woven => {
                            const THREAD: f32 = 0.42;
                            let x = x + 0.12 * wave(0x64, x / 2., y / 5.);
                            let y = y + 0.12 * wave(0x65, x / 5., y / 2.);
                            let [a, b] = [x, y].map(|v| v / THREAD);
                            // A thread goes over the next one and under the one after it.
                            let over = (a.floor() + b.floor()).rem_euclid(2.) < 1.;
                            let [a, b] = [a, b].map(|v| (v.fract() * 2. - 1.).powi(2));
                            0.34 * (0.6 - if over { a + 0.3 * b } else { b + 0.3 * a })
                        }
                    };
            }
        });
        Some(all)
    }
}

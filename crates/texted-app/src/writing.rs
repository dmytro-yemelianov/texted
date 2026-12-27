//! Who writes a saved letter, and on what: how `suviy_live::Real` is asked for it.
use serde::{Deserialize, Serialize};

/// A choice that has a name in the settings and another in the ink engine.
macro_rules! named {
    ($(#[$doc:meta])* $kind:ident: $($(#[$first:meta])? $value:ident $key:literal $name:literal,)+) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $kind {
            $($(#[$first])? #[serde(rename = $key)] $value,)+
        }
        impl $kind {
            pub const ALL: &'static [Self] = &[$(Self::$value),+];
            pub fn name(self) -> &'static str {
                match self { $(Self::$value => $name),+ }
            }
            pub fn key(self) -> &'static str {
                match self { $(Self::$value => $key),+ }
            }
        }
    };
}
named! {
    /// Which hand writes and where it lies.
    Hand:
    #[default] Right "right" "Права",
    Left "left" "Ліва, під рядком",
    LeftSide "left_side" "Ліва, за пером",
    LeftHook "left_hook" "Ліва, згори",
}
named! {
    Stock:
    #[default] Notebook "notebook" "Зошит",
    Office "office" "Офісний",
    Glossy "glossy" "Глянцевий",
    Drawing "drawing" "Для малюнка",
    Newsprint "newsprint" "Газетний",
    Kraft "kraft" "Крафт",
}
named! {
    /// What the sheet lies on.
    Under:
    #[default] Sheets "sheets" "Інші аркуші",
    Pad "pad" "Блокнот",
    Table "table" "Стіл",
    Glass "glass" "Скло",
    Cloth "cloth" "Скатертина",
}
named! {
    /// How a wrong word is put right.
    Mend:
    #[default] Any "any" "По-різному",
    Strike "strike" "Закреслити",
    Scribble "scribble" "Вичеркати",
    Above "above" "Надписати",
    Erase "erase" "Стерти (олівець)",
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Writing {
    pub hand: Hand,
    /// How hard the hand presses, in percent of an ordinary one.
    pub press: u8,
    /// How much its pressure wavers, in percent.
    pub uneven: u8,
    pub stock: Stock,
    pub under: Under,
    /// Whether finished rows are shown in this ink on the screen, not only in a saved letter.
    pub screen: bool,
    /// In a hundred words: slips of the pen, misspelt ones, and those begun twice, repeated or
    /// put in later. Only a saved letter has them, never the document.
    pub typos: u8,
    pub mistakes: u8,
    pub doubts: u8,
    /// How many of a hundred wrong words are put right.
    pub mended: u8,
    pub mend: Mend,
}
impl Default for Writing {
    fn default() -> Self {
        Self {
            hand: Hand::default(),
            press: 100,
            uneven: 50,
            stock: Stock::default(),
            under: Under::default(),
            screen: true,
            typos: 0,
            mistakes: 0,
            doubts: 0,
            mended: 80,
            mend: Mend::default(),
        }
    }
}
impl Writing {
    pub const PRESS: std::ops::RangeInclusive<u8> = 50..=200;
    /// More slips of a kind in a hundred words would leave nothing to read.
    pub const SLIPS: u8 = 50;
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// The same for the ink engine.
    pub fn real(&self) -> suviy_live::Real {
        suviy_live::Real {
            hand: self.hand.key().into(),
            press: f32::from(self.press) / 100.,
            uneven: f32::from(self.uneven) / 100.,
            stock: self.stock.key().into(),
            under: self.under.key().into(),
            ..Default::default()
        }
    }
    /// The same as the engine takes it.
    pub fn mend(&self) -> suviy_live::Mend {
        match self.mend {
            Mend::Any => suviy_live::Mend::Any,
            Mend::Strike => suviy_live::Mend::Strike,
            Mend::Scribble => suviy_live::Mend::Scribble,
            Mend::Above => suviy_live::Mend::Above,
            Mend::Erase => suviy_live::Mend::Erase,
        }
    }
    pub fn normalize(&mut self) {
        self.press = self.press.clamp(*Self::PRESS.start(), *Self::PRESS.end());
        self.uneven = self.uneven.min(100);
        for share in [&mut self.typos, &mut self.mistakes, &mut self.doubts] {
            *share = (*share).min(Self::SLIPS);
        }
        self.mended = self.mended.min(100);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_engine_knows_every_choice() {
        let mut live = suviy_live::Live::default();
        live.set_text("а");
        let mut knows = |real| {
            let real = suviy_live::Real { dpi: 200., ..real };
            live.on_paper(&real).map(|_| ()).unwrap();
        };
        let plain = suviy_live::Real::default;
        for v in Hand::ALL {
            knows(suviy_live::Real {
                hand: v.key().into(),
                ..plain()
            });
        }
        for v in Stock::ALL {
            knows(suviy_live::Real {
                stock: v.key().into(),
                ..plain()
            });
        }
        for v in Under::ALL {
            knows(suviy_live::Real {
                under: v.key().into(),
                ..plain()
            });
        }
    }
    #[test]
    fn a_file_with_numbers_out_of_range_is_put_right() {
        let mut w: Writing =
            serde_json::from_str(r#"{"hand":"left_side","press":250,"uneven":200}"#).unwrap();
        w.normalize();
        assert_eq!((w.hand, w.press, w.uneven), (Hand::LeftSide, 200, 100));
    }
}

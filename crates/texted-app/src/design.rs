//! Small, deliberate typography/palette/ornament combinations. No redundant preset
//! identifier is persisted: the ordinary appearance settings remain the source of truth.
use crate::{
    appearance::{Appearance, FontFamily, Theme, Typography},
    lace::archive,
    visuals::{LaceColour, LaceSettings, LaceStyle, LaceStyles},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Design {
    Herbarium,
    Willow,
    Rootwork,
    RedStitch,
}
impl Design {
    pub const ALL: [Self; 4] = [
        Self::Herbarium,
        Self::Willow,
        Self::Rootwork,
        Self::RedStitch,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Herbarium => "Гербарій",
            Self::Willow => "Верба",
            Self::Rootwork => "Коріння",
            Self::RedStitch => "Червоний стібок",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Herbarium => "Spleen / світло / листя",
            Self::Willow => "Spleen / темно / лоза",
            Self::Rootwork => "VGA / умбра / коріння",
            Self::RedStitch => "Spleen 6x12 / світло / УПА",
        }
    }
    fn theme(self) -> Theme {
        match self {
            Self::Herbarium | Self::RedStitch => Theme::ModernLight,
            Self::Willow => Theme::ModernDark,
            Self::Rootwork => Theme::ModernDark,
        }
    }
    fn typography(self) -> Typography {
        let family = match self {
            Self::Herbarium | Self::Willow => FontFamily::Spleen,
            Self::Rootwork => FontFamily::Vga,
            Self::RedStitch => FontFamily::SpleenSmall,
        };
        Typography {
            family,
            size_px: family.cell().1,
            line_spacing: 150,
            zoom_percent: 100,
        }
    }
    fn lace(self) -> LaceSettings {
        let style = match self {
            Self::Herbarium => LaceStyle::Leaves,
            Self::Willow => LaceStyle::Vine,
            Self::Rootwork => LaceStyle::Roots,
            Self::RedStitch => LaceStyle::Stitch,
        };
        let mut styles = LaceStyles {
            dividers: true,
            flourishes: self != Self::RedStitch,
            ..Default::default()
        };
        for candidate in LaceStyle::ALL {
            styles.get_mut(candidate).on = candidate == style;
        }
        if self == Self::Rootwork {
            styles.roots.colour = LaceColour::Gold;
        }
        if self == Self::RedStitch {
            styles.archive = archive::Settings {
                enabled: true,
                pattern: archive::patterns()[0].number,
                colours: archive::Colours::Classic,
                arrangement: archive::Arrangement::Balanced,
                strength: 0.8,
                ..Default::default()
            };
        }
        // Quiet paragraph decoration; inter-letter connections remain opt-in on Lace.
        LaceSettings {
            enabled: true,
            density: 0.0,
            strength: 0.75,
            styles,
            ..Default::default()
        }
        .normalized()
    }
    fn colours(self) -> std::collections::BTreeMap<String, String> {
        if self == Self::Rootwork {
            [
                ("bg".into(), "#1C1710".into()),
                ("text".into(), "#E7D3AF".into()),
            ]
            .into()
        } else {
            Default::default()
        }
    }
    pub fn apply(self, settings: &mut Appearance) {
        let scale = settings.editor_typography().scale_percent();
        settings.theme = self.theme();
        *settings.editor_typography_mut() = Typography {
            zoom_percent: scale,
            ..self.typography()
        };
        settings.colors = self.colours();
        let mut visuals = settings.visuals();
        visuals.lace = self.lace();
        settings.visuals = Some(visuals);
    }
    pub fn matches(self, settings: &Appearance) -> bool {
        let t = settings.editor_typography();
        t.family == self.typography().family
            && t.line_spacing == self.typography().line_spacing
            && settings.theme == self.theme()
            && settings.colors == self.colours()
            && settings.visuals().lace == self.lace()
    }
    pub fn sample(self) -> Appearance {
        let mut settings = Appearance::default();
        self.apply(&mut settings);
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_round_trip_and_preserve_display_controls_and_zoom() {
        for design in Design::ALL {
            let mut settings = Appearance::default();
            settings.typography.zoom_percent = 230;
            let screen = settings.framebuffer;
            let effects = settings.visuals().effects;
            design.apply(&mut settings);
            assert!(design.matches(&settings));
            assert_eq!(settings.typography.scale_percent(), 230);
            assert_eq!(settings.framebuffer, screen);
            assert_eq!(settings.visuals().effects, effects);
            let saved = serde_json::to_string(&settings).unwrap();
            let restored: Appearance = serde_json::from_str(&saved).unwrap();
            assert!(design.matches(&restored));
            assert_eq!(
                Design::ALL.iter().filter(|d| d.matches(&restored)).count(),
                1
            );
        }
    }
}

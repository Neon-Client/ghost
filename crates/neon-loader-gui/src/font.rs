use std::sync::OnceLock;

use neon_ui::{Face, FontError, FontSet, SvgLayer, Weight, parse_svg};

const MEDIUM: &[u8] = include_bytes!("../../neon/assets/fonts/google_sans_flex_medium.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../../neon/assets/fonts/google_sans_flex_semibold.ttf");
const ICONS: &[u8] = include_bytes!("../../neon/assets/fonts/lucide_icons.ttf");
const LOGO: &str = include_str!("../../neon/assets/images/logo.svg");

pub const ICON_CHECK: &str = "\u{e06c}";
pub const ICON_X: &str = "\u{e1b2}";
pub const ICON_POWER: &str = "\u{e140}";
pub const ICON_REFRESH: &str = "\u{e145}";

static FACES: OnceLock<Faces> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFace {
    Medium,
    Semibold,
    Icons,
}

struct Faces {
    icons: Face,
    logo: Vec<SvgLayer>,
}

impl FontFace {
    pub fn weight(self) -> Weight {
        let Some(faces) = FACES.get() else {
            return Weight::Regular;
        };

        match self {
            Self::Medium => Weight::Regular,
            Self::Semibold => Weight::Semibold,
            Self::Icons => Weight::Face(faces.icons),
        }
    }
}

pub fn load() -> Result<FontSet, FontError> {
    let mut fonts = FontSet::new(MEDIUM, SEMIBOLD)?;

    let faces = Faces {
        icons: fonts.add_face(ICONS)?,
        logo: parse_svg(LOGO, 200.0, &mut fonts),
    };
    let _ = FACES.set(faces);

    Ok(fonts)
}

pub fn logo() -> &'static [SvgLayer] {
    FACES.get().map_or(&[], |faces| faces.logo.as_slice())
}

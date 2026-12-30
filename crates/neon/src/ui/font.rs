use std::sync::OnceLock;

use neon_ui::{Face, FontError, FontSet, SvgLayer, Weight, parse_svg};

static FACES: OnceLock<Faces> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFace {
    Regular,
    Medium,
    Semibold,
    Icons,
    JetBrains,
}

struct Faces {
    medium: Face,
    icons: Face,
    jetbrains: Face,
    logo: Vec<SvgLayer>,
}

impl FontFace {
    pub fn weight(self) -> Weight {
        let Some(faces) = FACES.get() else {
            return Weight::Regular;
        };

        match self {
            Self::Regular => Weight::Regular,
            Self::Semibold => Weight::Semibold,
            Self::Medium => Weight::Face(faces.medium),
            Self::Icons => Weight::Face(faces.icons),
            Self::JetBrains => Weight::Face(faces.jetbrains),
        }
    }
}

pub fn load() -> Result<FontSet, FontError> {
    let mut fonts = FontSet::new(
        include_bytes!("../../assets/fonts/google_sans_flex_regular.ttf"),
        include_bytes!("../../assets/fonts/google_sans_flex_semibold.ttf"),
    )?;

    let faces = Faces {
        medium: fonts.add_face(include_bytes!(
            "../../assets/fonts/google_sans_flex_medium.ttf"
        ))?,
        icons: fonts.add_face(include_bytes!("../../assets/fonts/lucide_icons.ttf"))?,
        jetbrains: fonts.add_face(include_bytes!("../../assets/fonts/jetbrains_mono.ttf"))?,
        logo: parse_svg(
            include_str!("../../assets/images/logo.svg"),
            200.0,
            &mut fonts,
        ),
    };
    let _ = FACES.set(faces);

    Ok(fonts)
}

pub fn logo() -> &'static [SvgLayer] {
    FACES.get().map_or(&[], |faces| faces.logo.as_slice())
}

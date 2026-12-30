#[macro_export]
macro_rules! options {
    ($visibility:vis enum $name:ident { $($variant:ident = $label:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $visibility enum $name {
            $($variant),+
        }

        impl $crate::feature::Options for $name {
            const ALL: &'static [Self] = &[$(Self::$variant),+];

            fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant)),+
                }
            }

            fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label),+
                }
            }
        }
    };
}

pub trait Options: Copy + PartialEq + Send + Sync + 'static {
    const ALL: &'static [Self];

    fn id(self) -> &'static str;

    fn label(self) -> &'static str;

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|option| option.id() == id)
    }
}

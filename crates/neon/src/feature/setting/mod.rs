mod choice;
mod color_picker;
mod item_selector;
mod multi_choice;
mod number;
mod number_range;
mod options;
mod text;
mod toggle;

pub use choice::Choice;
pub use color_picker::ColorPicker;
pub use item_selector::ItemSelector;
pub use multi_choice::MultiChoice;
pub use number::{Number, Scalar, Unit, format_number};
pub use number_range::NumberRange;
pub use options::Options;
use serde_json::Value;
pub use text::Text;
pub use toggle::Toggle;

#[macro_export]
macro_rules! settings {
    ($($setting:expr $(=> $visible:expr)? $(; $group:literal)?),* $(,)?) => {
        vec![$($crate::feature::Listed {
            setting: &$setting,
            visible: true $(&& $visible)?,
            group: None $(.or(Some($group)))?,
        }),*]
    };
}

pub struct Listed<'a> {
    pub setting: &'a dyn Setting,
    pub visible: bool,
    pub group: Option<&'static str>,
}

pub enum Widget<'a> {
    Toggle(&'a Toggle),
    Number(&'a dyn NumberControl),
    Range(&'a dyn RangeControl),
    Choice(&'a dyn Select),
    Multi(&'a dyn Select),
    Color(&'a ColorPicker),
    Text(&'a Text),
    Items(&'a ItemSelector),
}

pub trait NumberControl: Sync {
    fn name(&self) -> &'static str;

    fn get(&self) -> f64;

    fn set(&self, value: f64);

    fn bounds(&self) -> (f64, f64);

    fn step_size(&self) -> f64;

    fn is_whole(&self) -> bool;

    fn unit(&self) -> Unit;
}

pub trait RangeControl: Sync {
    fn name(&self) -> &'static str;

    fn ends(&self) -> [f64; 2];

    fn set_ends(&self, ends: [f64; 2]);

    fn bounds(&self) -> (f64, f64);

    fn step_size(&self) -> f64;

    fn is_whole(&self) -> bool;

    fn unit(&self) -> Unit;
}

pub trait Select: Sync {
    fn labels(&self) -> Vec<&'static str>;

    fn is_selected(&self, index: usize) -> bool;

    fn select(&self, index: usize);

    fn display(&self) -> String;
}

pub trait Setting: Sync {
    fn id(&self) -> &'static str;

    fn name(&self) -> &'static str;

    fn description(&self) -> Option<&'static str> {
        None
    }

    fn widget(&self) -> Widget<'_>;

    fn save(&self) -> Value;

    fn load(&self, saved: &Value) -> bool;
}

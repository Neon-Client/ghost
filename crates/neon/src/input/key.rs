use sdl3_sys::keycode::{
    SDL_Keycode, SDLK_0, SDLK_1, SDLK_2, SDLK_3, SDLK_4, SDLK_5, SDLK_6, SDLK_7, SDLK_8, SDLK_9,
    SDLK_A, SDLK_APOSTROPHE, SDLK_B, SDLK_BACKSLASH, SDLK_C, SDLK_COMMA, SDLK_D, SDLK_DELETE,
    SDLK_DOWN, SDLK_E, SDLK_END, SDLK_EQUALS, SDLK_F, SDLK_F1, SDLK_F2, SDLK_F3, SDLK_F4, SDLK_F5,
    SDLK_F6, SDLK_F7, SDLK_F8, SDLK_F9, SDLK_F10, SDLK_F11, SDLK_F12, SDLK_G, SDLK_GRAVE, SDLK_H,
    SDLK_HOME, SDLK_I, SDLK_INSERT, SDLK_J, SDLK_K, SDLK_L, SDLK_LALT, SDLK_LCTRL, SDLK_LEFT,
    SDLK_LEFTBRACKET, SDLK_LSHIFT, SDLK_M, SDLK_MINUS, SDLK_N, SDLK_O, SDLK_P, SDLK_PAGEDOWN,
    SDLK_PAGEUP, SDLK_PERIOD, SDLK_Q, SDLK_R, SDLK_RALT, SDLK_RCTRL, SDLK_RETURN, SDLK_RIGHT,
    SDLK_RIGHTBRACKET, SDLK_RSHIFT, SDLK_S, SDLK_SEMICOLON, SDLK_SLASH, SDLK_SPACE, SDLK_T,
    SDLK_TAB, SDLK_U, SDLK_UP, SDLK_V, SDLK_W, SDLK_X, SDLK_Y, SDLK_Z,
};

macro_rules! keys {
    ($($variant:ident = $label:literal, $sdl:ident, $lwjgl:literal, $glfw:literal;)+) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Key {
            $($variant),+
        }

        impl Key {
            const ALL: &'static [(Self, &'static str, SDL_Keycode, i32, i32)] =
                &[$((Self::$variant, $label, $sdl, $lwjgl, $glfw)),+];

            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant)),+
                }
            }
        }
    };
}

keys! {
    RightShift = "Right Shift", SDLK_RSHIFT, 54, 344;
    LeftShift = "Left Shift", SDLK_LSHIFT, 42, 340;
    RightControl = "Right Ctrl", SDLK_RCTRL, 157, 345;
    LeftControl = "Left Ctrl", SDLK_LCTRL, 29, 341;
    RightAlt = "Right Alt", SDLK_RALT, 184, 346;
    LeftAlt = "Left Alt", SDLK_LALT, 56, 342;
    Insert = "Insert", SDLK_INSERT, 210, 260;
    Delete = "Delete", SDLK_DELETE, 211, 261;
    Home = "Home", SDLK_HOME, 199, 268;
    End = "End", SDLK_END, 207, 269;
    PageUp = "Page Up", SDLK_PAGEUP, 201, 266;
    PageDown = "Page Down", SDLK_PAGEDOWN, 209, 267;
    Up = "Up", SDLK_UP, 200, 265;
    Down = "Down", SDLK_DOWN, 208, 264;
    Left = "Left", SDLK_LEFT, 203, 263;
    Right = "Right", SDLK_RIGHT, 205, 262;
    Tab = "Tab", SDLK_TAB, 15, 258;
    Space = "Space", SDLK_SPACE, 57, 32;
    Enter = "Enter", SDLK_RETURN, 28, 257;
    Grave = "`", SDLK_GRAVE, 41, 96;
    Minus = "-", SDLK_MINUS, 12, 45;
    Equals = "=", SDLK_EQUALS, 13, 61;
    LeftBracket = "[", SDLK_LEFTBRACKET, 26, 91;
    RightBracket = "]", SDLK_RIGHTBRACKET, 27, 93;
    Semicolon = ";", SDLK_SEMICOLON, 39, 59;
    Apostrophe = "'", SDLK_APOSTROPHE, 40, 39;
    Backslash = "\\", SDLK_BACKSLASH, 43, 92;
    Comma = ",", SDLK_COMMA, 51, 44;
    Period = ".", SDLK_PERIOD, 52, 46;
    Slash = "/", SDLK_SLASH, 53, 47;
    F1 = "F1", SDLK_F1, 59, 290;
    F2 = "F2", SDLK_F2, 60, 291;
    F3 = "F3", SDLK_F3, 61, 292;
    F4 = "F4", SDLK_F4, 62, 293;
    F5 = "F5", SDLK_F5, 63, 294;
    F6 = "F6", SDLK_F6, 64, 295;
    F7 = "F7", SDLK_F7, 65, 296;
    F8 = "F8", SDLK_F8, 66, 297;
    F9 = "F9", SDLK_F9, 67, 298;
    F10 = "F10", SDLK_F10, 68, 299;
    F11 = "F11", SDLK_F11, 87, 300;
    F12 = "F12", SDLK_F12, 88, 301;
    Digit0 = "0", SDLK_0, 11, 48;
    Digit1 = "1", SDLK_1, 2, 49;
    Digit2 = "2", SDLK_2, 3, 50;
    Digit3 = "3", SDLK_3, 4, 51;
    Digit4 = "4", SDLK_4, 5, 52;
    Digit5 = "5", SDLK_5, 6, 53;
    Digit6 = "6", SDLK_6, 7, 54;
    Digit7 = "7", SDLK_7, 8, 55;
    Digit8 = "8", SDLK_8, 9, 56;
    Digit9 = "9", SDLK_9, 10, 57;
    A = "A", SDLK_A, 30, 65;
    B = "B", SDLK_B, 48, 66;
    C = "C", SDLK_C, 46, 67;
    D = "D", SDLK_D, 32, 68;
    E = "E", SDLK_E, 18, 69;
    F = "F", SDLK_F, 33, 70;
    G = "G", SDLK_G, 34, 71;
    H = "H", SDLK_H, 35, 72;
    I = "I", SDLK_I, 23, 73;
    J = "J", SDLK_J, 36, 74;
    K = "K", SDLK_K, 37, 75;
    L = "L", SDLK_L, 38, 76;
    M = "M", SDLK_M, 50, 77;
    N = "N", SDLK_N, 49, 78;
    O = "O", SDLK_O, 24, 79;
    P = "P", SDLK_P, 25, 80;
    Q = "Q", SDLK_Q, 16, 81;
    R = "R", SDLK_R, 19, 82;
    S = "S", SDLK_S, 31, 83;
    T = "T", SDLK_T, 20, 84;
    U = "U", SDLK_U, 22, 85;
    V = "V", SDLK_V, 47, 86;
    W = "W", SDLK_W, 17, 87;
    X = "X", SDLK_X, 45, 88;
    Y = "Y", SDLK_Y, 21, 89;
    Z = "Z", SDLK_Z, 44, 90;
}

impl Key {
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(key, ..)| key.id() == id)
            .map(|(key, ..)| *key)
    }

    pub fn from_sdl(code: SDL_Keycode) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, _, sdl, ..)| *sdl == code)
            .map(|(key, ..)| *key)
    }

    pub fn from_lwjgl(code: i32) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(.., lwjgl, _)| *lwjgl == code)
            .map(|(key, ..)| *key)
    }

    pub fn from_glfw(code: i32) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(.., glfw)| *glfw == code)
            .map(|(key, ..)| *key)
    }

    pub fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(key, ..)| *key == self)
            .map_or("", |(_, label, ..)| label)
    }

    pub fn lwjgl(self) -> i32 {
        Self::ALL
            .iter()
            .find(|(key, ..)| *key == self)
            .map_or(0, |(.., lwjgl, _)| *lwjgl)
    }
}

//! Port of `src/renderer/helpers/gamepadInput.js`.
//!
//! The JavaScript exports one shared Vue `ref`, initially `false`, so
//! input hints can read whether the last input came from a gamepad without
//! loading gamepad navigation before it is needed. Reactivity stays with
//! the caller, which owns one shared instance the way the module owns the
//! `ref`; this module keeps the flag and its initial value. There is no
//! JS unit test for this module; the tests below come from the source
//! branches.

/// The value before any input has been seen: not a gamepad.
pub const DEFAULT_GAMEPAD_INPUT_LAST: bool = false;

/// Whether the last input came from a gamepad, shared between gamepad
/// navigation (which sets it) and the input hints (which read it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamepadInputLast {
    value: bool,
}

impl Default for GamepadInputLast {
    fn default() -> Self {
        Self {
            value: DEFAULT_GAMEPAD_INPUT_LAST,
        }
    }
}

impl GamepadInputLast {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self) -> bool {
        self.value
    }

    pub fn set(&mut self, gamepad: bool) {
        self.value = gamepad;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_as_not_a_gamepad() {
        assert!(!GamepadInputLast::new().get());
        assert!(!std::hint::black_box(DEFAULT_GAMEPAD_INPUT_LAST));
    }

    #[test]
    fn follows_the_last_input_kind() {
        let mut last = GamepadInputLast::new();
        last.set(true);
        assert!(last.get());
        last.set(false);
        assert!(!last.get());
    }
}

//! winit's keys, buttons and wheel as `wavey_sim::Input` (the counterpart of
//! the editor's `play_input.rs`, written for winit).

use winit::event::MouseScrollDelta;
use winit::keyboard::KeyCode;

/// The `Enum.KeyCode` name of a physical key, `None` for keys games never
/// see.
pub fn key_name(key: KeyCode) -> Option<&'static str> {
    use KeyCode::*;
    Some(match key {
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        KeyM => "M",
        KeyN => "N",
        KeyO => "O",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyU => "U",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyY => "Y",
        KeyZ => "Z",
        Digit0 => "Zero",
        Digit1 => "One",
        Digit2 => "Two",
        Digit3 => "Three",
        Digit4 => "Four",
        Digit5 => "Five",
        Digit6 => "Six",
        Digit7 => "Seven",
        Digit8 => "Eight",
        Digit9 => "Nine",
        Space => "Space",
        Enter => "Return",
        Tab => "Tab",
        Backspace => "Backspace",
        Escape => "Escape",
        ShiftLeft => "LeftShift",
        ShiftRight => "RightShift",
        ControlLeft => "LeftControl",
        ControlRight => "RightControl",
        AltLeft => "LeftAlt",
        AltRight => "RightAlt",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        Minus => "Minus",
        Equal => "Equals",
        Comma => "Comma",
        Period => "Period",
        Slash => "Slash",
        Backslash => "BackSlash",
        Semicolon => "Semicolon",
        Quote => "Quote",
        BracketLeft => "LeftBracket",
        BracketRight => "RightBracket",
        Backquote => "Backquote",
        Delete => "Delete",
        Insert => "Insert",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        CapsLock => "CapsLock",
        _ => return None,
    })
}

/// A mouse button as `Input::Button`'s number: 1 left, 2 right, 3 middle.
pub fn button_number(button: winit::event::MouseButton) -> Option<u8> {
    match button {
        winit::event::MouseButton::Left => Some(1),
        winit::event::MouseButton::Right => Some(2),
        winit::event::MouseButton::Middle => Some(3),
        _ => None,
    }
}

/// Wheel notches, positive away from the user.
pub fn notches(delta: MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(position) => (position.y / 120.0) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_use_roblox_keycode_names() {
        assert_eq!(key_name(KeyCode::KeyW), Some("W"));
        assert_eq!(key_name(KeyCode::Space), Some("Space"));
        assert_eq!(key_name(KeyCode::ShiftLeft), Some("LeftShift"));
        assert_eq!(key_name(KeyCode::Digit1), Some("One"));
        assert_eq!(key_name(KeyCode::Enter), Some("Return"));
        assert_eq!(key_name(KeyCode::MediaPlayPause), None);
    }
}

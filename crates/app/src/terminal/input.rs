//! Keystrokes to the bytes an xterm-compatible terminal sends.

use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

/// The xterm modifier parameter: 1 + shift + 2·alt + 4·control.
fn modifier_code(keystroke: &Keystroke) -> u8 {
    let modifiers = &keystroke.modifiers;
    1 + u8::from(modifiers.shift) + 2 * u8::from(modifiers.alt) + 4 * u8::from(modifiers.control)
}

fn cursor_key(letter: char, keystroke: &Keystroke, mode: TermMode) -> Vec<u8> {
    let code = modifier_code(keystroke);
    if code > 1 {
        return format!("\x1b[1;{code}{letter}").into_bytes();
    }
    if mode.contains(TermMode::APP_CURSOR) {
        format!("\x1bO{letter}").into_bytes()
    } else {
        format!("\x1b[{letter}").into_bytes()
    }
}

fn tilde_key(number: u8, keystroke: &Keystroke) -> Vec<u8> {
    let code = modifier_code(keystroke);
    if code > 1 {
        format!("\x1b[{number};{code}~").into_bytes()
    } else {
        format!("\x1b[{number}~").into_bytes()
    }
}

pub fn keystroke_to_bytes(keystroke: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
    let modifiers = &keystroke.modifiers;
    let key = keystroke.key.as_str();

    let special = match key {
        "enter" => Some(if modifiers.alt {
            b"\x1b\r".to_vec()
        } else {
            b"\r".to_vec()
        }),
        "escape" => Some(b"\x1b".to_vec()),
        "backspace" => Some(if modifiers.alt {
            b"\x1b\x7f".to_vec()
        } else if modifiers.control {
            b"\x08".to_vec()
        } else {
            b"\x7f".to_vec()
        }),
        "tab" => Some(if modifiers.shift {
            b"\x1b[Z".to_vec()
        } else {
            b"\t".to_vec()
        }),
        "up" => Some(cursor_key('A', keystroke, mode)),
        "down" => Some(cursor_key('B', keystroke, mode)),
        "right" => Some(if modifiers.alt && !modifiers.shift {
            // Option-arrows move by word, as in Terminal.app.
            b"\x1bf".to_vec()
        } else {
            cursor_key('C', keystroke, mode)
        }),
        "left" => Some(if modifiers.alt && !modifiers.shift {
            b"\x1bb".to_vec()
        } else {
            cursor_key('D', keystroke, mode)
        }),
        "home" => Some(cursor_key('H', keystroke, mode)),
        "end" => Some(cursor_key('F', keystroke, mode)),
        "pageup" => Some(tilde_key(5, keystroke)),
        "pagedown" => Some(tilde_key(6, keystroke)),
        "insert" => Some(tilde_key(2, keystroke)),
        "delete" => Some(tilde_key(3, keystroke)),
        "f1" => Some(b"\x1bOP".to_vec()),
        "f2" => Some(b"\x1bOQ".to_vec()),
        "f3" => Some(b"\x1bOR".to_vec()),
        "f4" => Some(b"\x1bOS".to_vec()),
        "f5" => Some(tilde_key(15, keystroke)),
        "f6" => Some(tilde_key(17, keystroke)),
        "f7" => Some(tilde_key(18, keystroke)),
        "f8" => Some(tilde_key(19, keystroke)),
        "f9" => Some(tilde_key(20, keystroke)),
        "f10" => Some(tilde_key(21, keystroke)),
        "f11" => Some(tilde_key(23, keystroke)),
        "f12" => Some(tilde_key(24, keystroke)),
        _ => None,
    };
    if special.is_some() {
        return special;
    }

    if modifiers.control {
        let key = if key == "space" { " " } else { key };
        let mut chars = key.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            let byte = match ch.to_ascii_lowercase() {
                ' ' | '@' | '2' => Some(0x00),
                letter @ 'a'..='z' => Some(letter as u8 - b'a' + 1),
                '[' | '3' => Some(0x1b),
                '\\' | '4' => Some(0x1c),
                ']' | '5' => Some(0x1d),
                '^' | '6' => Some(0x1e),
                '_' | '-' | '7' => Some(0x1f),
                '?' | '8' => Some(0x7f),
                _ => None,
            };
            if let Some(byte) = byte {
                return Some(if modifiers.alt {
                    vec![0x1b, byte]
                } else {
                    vec![byte]
                });
            }
        }
        return None;
    }

    if key == "space" {
        return Some(if modifiers.alt {
            b"\x1b ".to_vec()
        } else {
            b" ".to_vec()
        });
    }

    // Option sends Meta (ESC prefix) for ASCII keys, as Terminal's
    // "Use Option as Meta key" does; other characters are typed as is.
    if modifiers.alt && key.len() == 1 && key.is_ascii() {
        let ch = if modifiers.shift {
            key.to_ascii_uppercase()
        } else {
            key.to_string()
        };
        let mut bytes = vec![0x1b];
        bytes.extend(ch.as_bytes());
        return Some(bytes);
    }

    if let Some(text) = &keystroke.key_char {
        return Some(text.as_bytes().to_vec());
    }

    (key.chars().count() == 1).then(|| key.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(source: &'static str) -> Keystroke {
        Keystroke::parse(source).expect("valid keystroke")
    }

    #[test]
    fn arrows_follow_cursor_key_mode() {
        assert_eq!(
            keystroke_to_bytes(&press("up"), TermMode::empty()),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            keystroke_to_bytes(&press("up"), TermMode::APP_CURSOR),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            keystroke_to_bytes(&press("shift-up"), TermMode::empty()),
            Some(b"\x1b[1;2A".to_vec())
        );
    }

    #[test]
    fn control_letters_become_control_codes() {
        assert_eq!(
            keystroke_to_bytes(&press("ctrl-c"), TermMode::empty()),
            Some(vec![3])
        );
        assert_eq!(
            keystroke_to_bytes(&press("ctrl-a"), TermMode::empty()),
            Some(vec![1])
        );
        assert_eq!(
            keystroke_to_bytes(&press("ctrl-["), TermMode::empty()),
            Some(vec![0x1b])
        );
    }

    #[test]
    fn option_is_meta_for_ascii() {
        assert_eq!(
            keystroke_to_bytes(&press("alt-b"), TermMode::empty()),
            Some(b"\x1bb".to_vec())
        );
        assert_eq!(
            keystroke_to_bytes(&press("alt-left"), TermMode::empty()),
            Some(b"\x1bb".to_vec())
        );
    }
}

use std::{fmt, str::FromStr};

/// A key with Win, Ctrl or Alt, that starts a command from the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub win: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// The virtual key of a letter, a digit or F1 to F24.
    key: u16,
}

const F1: u16 = 0x70;

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            win: true,
            control: true,
            alt: true,
            shift: false,
            key: u16::from(b'M'),
        }
    }
}

impl Shortcut {
    pub fn new(win: bool, control: bool, alt: bool, shift: bool, key: u16) -> Option<Self> {
        let named = matches!(key, 0x30..=0x39 | 0x41..=0x5a | F1..=0x87);
        (named && (win || control || alt)).then_some(Self {
            win,
            control,
            alt,
            shift,
            key,
        })
    }

    pub fn key(self) -> u16 {
        self.key
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.win, "Win+"),
            (self.control, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if held {
                text.write_str(name)?;
            }
        }
        if self.key >= F1 {
            write!(text, "F{}", self.key - F1 + 1)
        } else {
            write!(text, "{}", char::from(self.key as u8))
        }
    }
}

impl FromStr for Shortcut {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (held, name) = text.rsplit_once('+').ok_or(())?;
        let holds = |key| held.split('+').any(|part| part == key);
        let key = match (name.as_bytes(), name.strip_prefix('F')) {
            ([key], _) => u16::from(*key),
            (_, Some(number)) => match number.parse::<u16>() {
                Ok(number @ 1..=24) => F1 + number - 1,
                _ => return Err(()),
            },
            _ => return Err(()),
        };
        Self::new(
            holds("Win"),
            holds("Ctrl"),
            holds("Alt"),
            holds("Shift"),
            key,
        )
        .filter(|shortcut| shortcut.to_string() == text)
        .ok_or(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_key_is_read_back_and_other_text_is_refused() {
        for text in ["Win+Ctrl+Alt+M", "Ctrl+Shift+7", "Alt+F12", "Win+F"] {
            assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), text);
        }
        for text in [
            "M",
            "Shift+M",
            "Ctrl+",
            "Ctrl+m",
            "Ctrl+F25",
            "Alt+Ctrl+M",
            "",
        ] {
            assert!(text.parse::<Shortcut>().is_err(), "{text}");
        }
    }
}

//! Hotkeys: parsing strings such as `"option+space"`, building them from a
//! recorded key press, and formatting them for the config file and the UI.

/// Carbon modifier masks (from `Events.h`).
const CARBON_CMD: u32 = 1 << 8;
const CARBON_SHIFT: u32 = 1 << 9;
const CARBON_OPTION: u32 = 1 << 11;
const CARBON_CONTROL: u32 = 1 << 12;

/// Key names and ANSI-layout virtual key codes (`HIToolbox/Events.h`).
/// When a code has several names, the first one is canonical.
#[rustfmt::skip]
const KEYS: [(&str, u32); 66] = [
    ("a", 0), ("b", 11), ("c", 8), ("d", 2), ("e", 14), ("f", 3), ("g", 5), ("h", 4),
    ("i", 34), ("j", 38), ("k", 40), ("l", 37), ("m", 46), ("n", 45), ("o", 31), ("p", 35),
    ("q", 12), ("r", 15), ("s", 1), ("t", 17), ("u", 32), ("v", 9), ("w", 13), ("x", 7),
    ("y", 16), ("z", 6),
    ("0", 29), ("1", 18), ("2", 19), ("3", 20), ("4", 21), ("5", 23), ("6", 22), ("7", 26),
    ("8", 28), ("9", 25), ("-", 27), ("=", 24), ("[", 33), ("]", 30), (";", 41), ("'", 39),
    (",", 43), (".", 47), ("/", 44), ("\\", 42), ("`", 50),
    ("space", 49), ("return", 36), ("enter", 36), ("tab", 48), ("escape", 53), ("esc", 53),
    ("delete", 51),
    ("f1", 122), ("f2", 120), ("f3", 99), ("f4", 118), ("f5", 96), ("f6", 97), ("f7", 98),
    ("f8", 100), ("f9", 101), ("f10", 109), ("f11", 103), ("f12", 111),
];
const FUNCTION_KEY_CODES: [u32; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub command: bool,
    pub shift: bool,
    pub option: bool,
    pub control: bool,
}

impl Modifiers {
    fn any(self) -> bool {
        self.command || self.shift || self.option || self.control
    }

    pub fn carbon_mask(self) -> u32 {
        [
            (self.command, CARBON_CMD),
            (self.shift, CARBON_SHIFT),
            (self.option, CARBON_OPTION),
            (self.control, CARBON_CONTROL),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |mask, (_, bit)| mask | bit)
    }

    /// In Apple's display order: control, option, shift, command.
    fn in_display_order(self) -> [(bool, &'static str, &'static str); 4] {
        [
            (self.control, "ctrl", "⌃"),
            (self.option, "option", "⌥"),
            (self.shift, "shift", "⇧"),
            (self.command, "cmd", "⌘"),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeySpec {
    /// macOS virtual key code (`kVK_*`).
    pub key_code: u32,
    pub modifiers: Modifiers,
}

impl HotkeySpec {
    /// Builds a hotkey from a recorded key press, applying the same rules as
    /// `parse` (known key; a modifier unless it is a function key).
    pub fn from_key_press(key_code: u32, modifiers: Modifiers) -> Result<Self, String> {
        if key_name(key_code).is_none() {
            return Err("このキーはショートカットに使えません".into());
        }
        if !modifiers.any() && !FUNCTION_KEY_CODES.contains(&key_code) {
            return Err("修飾キー (⌘ ⌥ ⌃ ⇧) と組み合わせてください".into());
        }
        Ok(Self { key_code, modifiers })
    }

    /// The config-file form, e.g. `cmd+option+c`.
    pub fn to_config_string(self) -> String {
        let key = key_name(self.key_code).unwrap_or("?");
        self.modifiers
            .in_display_order()
            .iter()
            .filter(|(on, _, _)| *on)
            .map(|(_, name, _)| *name)
            .chain(std::iter::once(key))
            .collect::<Vec<_>>()
            .join("+")
    }

    /// The UI form, e.g. `⌘⌥ C` or `⌥ Space`.
    pub fn display(self) -> String {
        let symbols: String = self
            .modifiers
            .in_display_order()
            .iter()
            .filter(|(on, _, _)| *on)
            .map(|(_, _, symbol)| *symbol)
            .collect();
        let key = display_key(key_name(self.key_code).unwrap_or("?"));
        if symbols.is_empty() { key } else { format!("{symbols} {key}") }
    }
}

/// Parses `spec`; modifiers and key are joined with `+`, case-insensitive.
/// A modifier is required unless the key is a function key.
pub fn parse(spec: &str) -> Result<HotkeySpec, String> {
    let parts: Vec<String> = spec.split('+').map(|p| p.trim().to_lowercase()).collect();
    let (key, modifier_names) = parts
        .split_last()
        .filter(|(key, _)| !key.is_empty())
        .ok_or_else(|| format!("ホットキーが空です: \"{spec}\""))?;

    let modifiers = modifier_names
        .iter()
        .try_fold(Modifiers::default(), |acc, name| apply_modifier(acc, name))
        .map_err(|name| format!("不明な修飾キー \"{name}\" (\"{spec}\")"))?;
    let key_code = key_code_for(key).ok_or_else(|| format!("不明なキー \"{key}\" (\"{spec}\")"))?;
    HotkeySpec::from_key_press(key_code, modifiers).map_err(|e| format!("{e} (\"{spec}\")"))
}

fn apply_modifier(acc: Modifiers, name: &str) -> Result<Modifiers, String> {
    match name {
        "cmd" | "command" | "⌘" => Ok(Modifiers { command: true, ..acc }),
        "shift" | "⇧" => Ok(Modifiers { shift: true, ..acc }),
        "opt" | "option" | "alt" | "⌥" => Ok(Modifiers { option: true, ..acc }),
        "ctrl" | "control" | "⌃" => Ok(Modifiers { control: true, ..acc }),
        other => Err(other.to_string()),
    }
}

fn key_code_for(key: &str) -> Option<u32> {
    KEYS.iter().find(|(name, _)| *name == key).map(|(_, code)| *code)
}

fn key_name(key_code: u32) -> Option<&'static str> {
    KEYS.iter().find(|(_, code)| *code == key_code).map(|(name, _)| *name)
}

fn display_key(name: &str) -> String {
    match name {
        "space" => "Space".into(),
        "return" => "↩".into(),
        "tab" => "⇥".into(),
        "escape" => "⎋".into(),
        "delete" => "⌫".into(),
        other => other.to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_option_space() {
        let spec = parse("option+space").unwrap();
        assert_eq!(spec.key_code, 49);
        assert_eq!(spec.modifiers, Modifiers { option: true, ..Default::default() });
        assert_eq!(spec.modifiers.carbon_mask(), CARBON_OPTION);
    }

    #[test]
    fn parses_multiple_modifiers_case_insensitively_with_spaces() {
        let spec = parse(" Cmd + Shift + V ").unwrap();
        assert_eq!(spec.key_code, 9);
        assert_eq!(spec.modifiers.carbon_mask(), CARBON_CMD | CARBON_SHIFT);
    }

    #[test]
    fn accepts_aliases_and_symbols() {
        assert_eq!(parse("alt+c").unwrap(), parse("⌥+c").unwrap());
        assert_eq!(parse("ctrl+space").unwrap(), parse("control+space").unwrap());
        assert_eq!(parse("command+1").unwrap().key_code, 18);
        assert_eq!(parse("cmd+enter").unwrap(), parse("cmd+return").unwrap());
    }

    #[test]
    fn allows_function_key_without_modifier() {
        assert_eq!(parse("f5").unwrap().key_code, 96);
    }

    #[test]
    fn rejects_plain_key_without_modifier() {
        assert!(parse("space").is_err());
        assert!(parse("f").is_err());
    }

    #[test]
    fn rejects_unknown_parts() {
        assert!(parse("hyper+space").is_err());
        assert!(parse("cmd+banana").is_err());
        assert!(parse("").is_err());
        assert!(parse("cmd+").is_err());
    }

    #[test]
    fn config_string_round_trips_in_canonical_order() {
        let spec = parse("cmd+shift+option+ctrl+space").unwrap();
        assert_eq!(spec.to_config_string(), "ctrl+option+shift+cmd+space");
        assert_eq!(parse(&spec.to_config_string()).unwrap(), spec);
        assert_eq!(parse("cmd+enter").unwrap().to_config_string(), "cmd+return");
    }

    #[test]
    fn display_uses_apple_symbols() {
        assert_eq!(parse("option+space").unwrap().display(), "⌥ Space");
        assert_eq!(parse("cmd+option+c").unwrap().display(), "⌥⌘ C");
        assert_eq!(parse("f5").unwrap().display(), "F5");
    }

    #[test]
    fn from_key_press_validates_like_parse() {
        let option = Modifiers { option: true, ..Default::default() };
        assert!(HotkeySpec::from_key_press(49, option).is_ok());
        assert!(HotkeySpec::from_key_press(49, Modifiers::default()).is_err());
        assert!(HotkeySpec::from_key_press(96, Modifiers::default()).is_ok());
        assert!(HotkeySpec::from_key_press(999, option).is_err());
    }
}

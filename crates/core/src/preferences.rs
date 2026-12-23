use std::{fs, io::Write, path::Path};

use crate::{domain::AppPreferences, error::CoreError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ShortcutModifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

impl ShortcutModifier {
    fn parse(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Some(Self::Ctrl),
            "alt" => Some(Self::Alt),
            "shift" => Some(Self::Shift),
            "super" | "meta" | "win" | "cmd" | "command" => Some(Self::Super),
            _ => None,
        }
    }

    fn canonical_name(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            Self::Super => "Super",
        }
    }

    fn gtk_accel(self) -> &'static str {
        match self {
            Self::Ctrl => "<Control>",
            Self::Alt => "<Alt>",
            Self::Shift => "<Shift>",
            Self::Super => "<Super>",
        }
    }
}

fn normalize_primary_key(token: &str) -> Result<(&'static str, &'static str, bool), CoreError> {
    let trimmed = token.trim();
    if trimmed.len() == 1 {
        let ch = trimmed.chars().next().unwrap_or_default();
        if ch.is_ascii_alphabetic() {
            let upper = ch.to_ascii_uppercase();
            let canonical = match upper {
                'A' => ("A", "a"),
                'B' => ("B", "b"),
                'C' => ("C", "c"),
                'D' => ("D", "d"),
                'E' => ("E", "e"),
                'F' => ("F", "f"),
                'G' => ("G", "g"),
                'H' => ("H", "h"),
                'I' => ("I", "i"),
                'J' => ("J", "j"),
                'K' => ("K", "k"),
                'L' => ("L", "l"),
                'M' => ("M", "m"),
                'N' => ("N", "n"),
                'O' => ("O", "o"),
                'P' => ("P", "p"),
                'Q' => ("Q", "q"),
                'R' => ("R", "r"),
                'S' => ("S", "s"),
                'T' => ("T", "t"),
                'U' => ("U", "u"),
                'V' => ("V", "v"),
                'W' => ("W", "w"),
                'X' => ("X", "x"),
                'Y' => ("Y", "y"),
                'Z' => ("Z", "z"),
                _ => unreachable!(),
            };
            return Ok((canonical.0, canonical.1, false));
        }
        if ch.is_ascii_digit() {
            let digit = match ch {
                '0' => "0",
                '1' => "1",
                '2' => "2",
                '3' => "3",
                '4' => "4",
                '5' => "5",
                '6' => "6",
                '7' => "7",
                '8' => "8",
                '9' => "9",
                _ => unreachable!(),
            };
            return Ok((digit, digit, false));
        }
    }

    match trimmed.to_ascii_lowercase().as_str() {
        "f1" => Ok(("F1", "F1", true)),
        "f2" => Ok(("F2", "F2", true)),
        "f3" => Ok(("F3", "F3", true)),
        "f4" => Ok(("F4", "F4", true)),
        "f5" => Ok(("F5", "F5", true)),
        "f6" => Ok(("F6", "F6", true)),
        "f7" => Ok(("F7", "F7", true)),
        "f8" => Ok(("F8", "F8", true)),
        "f9" => Ok(("F9", "F9", true)),
        "f10" => Ok(("F10", "F10", true)),
        "f11" => Ok(("F11", "F11", true)),
        "f12" => Ok(("F12", "F12", true)),
        "space" => Ok(("Space", "space", false)),
        "tab" => Ok(("Tab", "Tab", false)),
        "up" | "arrowup" => Ok(("Up", "Up", false)),
        "down" | "arrowdown" => Ok(("Down", "Down", false)),
        "left" | "arrowleft" => Ok(("Left", "Left", false)),
        "right" | "arrowright" => Ok(("Right", "Right", false)),
        "home" => Ok(("Home", "Home", false)),
        "end" => Ok(("End", "End", false)),
        "pageup" | "page_up" => Ok(("PageUp", "Page_Up", false)),
        "pagedown" | "page_down" => Ok(("PageDown", "Page_Down", false)),
        "insert" => Ok(("Insert", "Insert", false)),
        "delete" => Ok(("Delete", "Delete", false)),
        "minus" | "-" => Ok(("Minus", "minus", false)),
        "equal" | "=" => Ok(("Equal", "equal", false)),
        "bracketleft" | "[" => Ok(("BracketLeft", "bracketleft", false)),
        "bracketright" | "]" => Ok(("BracketRight", "bracketright", false)),
        "backslash" | "\\" => Ok(("Backslash", "backslash", false)),
        "semicolon" | ";" => Ok(("Semicolon", "semicolon", false)),
        "quote" | "'" => Ok(("Quote", "apostrophe", false)),
        "comma" | "," => Ok(("Comma", "comma", false)),
        "period" | "." => Ok(("Period", "period", false)),
        "slash" | "/" => Ok(("Slash", "slash", false)),
        "backquote" | "`" => Ok(("Backquote", "grave", false)),
        _ => Err(CoreError::SyntaxError {
            message: format!("unsupported shortcut key: {trimmed}"),
        }),
    }
}

fn parse_shortcut_parts(
    raw: &str,
) -> Result<(Vec<ShortcutModifier>, &'static str, &'static str), CoreError> {
    let mut modifiers = Vec::new();
    let mut key: Option<(&'static str, &'static str, bool)> = None;

    for part in raw.split('+') {
        let token = part.trim();
        if token.is_empty() {
            return Err(CoreError::SyntaxError {
                message: "shortcut contains an empty key segment".to_owned(),
            });
        }
        if let Some(modifier) = ShortcutModifier::parse(token) {
            if modifiers.contains(&modifier) {
                return Err(CoreError::SyntaxError {
                    message: format!(
                        "duplicate modifier in shortcut: {}",
                        modifier.canonical_name()
                    ),
                });
            }
            modifiers.push(modifier);
        } else {
            if key.is_some() {
                return Err(CoreError::SyntaxError {
                    message: "shortcut can only have one primary key".to_owned(),
                });
            }
            key = Some(normalize_primary_key(token)?);
        }
    }

    let Some((canonical_key, gtk_key, is_function_key)) = key else {
        return Err(CoreError::SyntaxError {
            message: "shortcut must include a non-modifier key".to_owned(),
        });
    };

    // Tab combos steal keyboard navigation and F5/F12 collide with reload /
    // devtools defaults; neither is safe as a global tray shortcut.
    if canonical_key == "Tab" || canonical_key == "F5" || canonical_key == "F12" {
        return Err(CoreError::SyntaxError {
            message: format!("shortcut key is reserved: {canonical_key}"),
        });
    }

    if modifiers.is_empty() && !is_function_key {
        return Err(CoreError::SyntaxError {
            message: "shortcut must include at least one modifier key".to_owned(),
        });
    }

    modifiers.sort();
    Ok((modifiers, canonical_key, gtk_key))
}

/// Validates and normalizes an optional tray shortcut string into canonical form (e.g. `Ctrl+Shift+A`).
pub fn normalize_tray_shortcut(shortcut: Option<&str>) -> Result<Option<String>, CoreError> {
    let Some(raw) = shortcut.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let (modifiers, canonical_key, _) = parse_shortcut_parts(raw)?;
    let mut parts: Vec<&'static str> = modifiers
        .into_iter()
        .map(ShortcutModifier::canonical_name)
        .collect();
    parts.push(canonical_key);
    Ok(Some(parts.join("+")))
}

/// Converts a shortcut string into a GTK/GNOME accelerator string (e.g. `<Control><Shift>a`).
pub fn to_gtk_accelerator(shortcut: &str) -> Result<String, CoreError> {
    let (modifiers, _, gtk_key) = parse_shortcut_parts(shortcut.trim())?;
    let mut accel = String::new();
    for modifier in modifiers {
        accel.push_str(modifier.gtk_accel());
    }
    accel.push_str(gtk_key);
    Ok(accel)
}

/// Loads persisted desktop preferences from `path`, returning defaults when absent.
pub fn load_preferences(path: &Path) -> Result<AppPreferences, CoreError> {
    match fs::read(path) {
        Ok(bytes) => {
            let mut prefs: AppPreferences = serde_json::from_slice(&bytes)?;
            if let Ok(normalized) = normalize_tray_shortcut(prefs.tray_shortcut.as_deref()) {
                prefs.tray_shortcut = normalized;
            } else {
                prefs.tray_shortcut = None;
            }
            prefs.normalize_quota_refresh_interval();
            Ok(prefs)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(AppPreferences::default()),
        Err(err) => Err(err.into()),
    }
}

/// Atomically persists desktop `preferences` to `path`.
pub fn save_preferences(
    path: &Path,
    mut preferences: AppPreferences,
) -> Result<AppPreferences, CoreError> {
    preferences.tray_shortcut = normalize_tray_shortcut(preferences.tray_shortcut.as_deref())?;
    preferences.normalize_quota_refresh_interval();
    write_atomic(path, &serde_json::to_vec_pretty(&preferences)?)?;
    Ok(preferences)
}

/// Replaces the preferences file with `bytes` through a same-directory temp
/// file and a rename, so a crash or failure never leaves a partial file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    let parent = path.parent().ok_or_else(|| CoreError::InvalidPath {
        path: path.display().to_string(),
    })?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)
        .map_err(|err| CoreError::from(err.error))?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn write_atomic_replaces_contents_and_leaves_no_temp_file() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        fs::write(&path, b"old").unwrap();

        write_atomic(&path, b"{\"restored\":true}").unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"{\"restored\":true}");
        let entries: Vec<_> = fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1, "{entries:?}");
    }

    #[test]
    fn missing_preferences_file_returns_default_enabled() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("preferences.json");

        let prefs = load_preferences(&path).unwrap();
        assert_eq!(
            prefs,
            AppPreferences {
                minimize_to_tray: true,
                tray_shortcut: None,
                launch_on_startup: true,
                quota_refresh_interval_mins: Some(3),
            }
        );
    }

    #[test]
    fn empty_json_object_deserializes_with_default_enabled() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        fs::write(&path, "{}").unwrap();

        let prefs = load_preferences(&path).unwrap();
        assert_eq!(
            prefs,
            AppPreferences {
                minimize_to_tray: true,
                tray_shortcut: None,
                launch_on_startup: true,
                quota_refresh_interval_mins: Some(3),
            }
        );
    }

    #[test]
    fn legacy_json_without_tray_shortcut_deserializes_cleanly() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        fs::write(&path, r#"{"minimizeToTray":false}"#).unwrap();

        let prefs = load_preferences(&path).unwrap();
        assert_eq!(
            prefs,
            AppPreferences {
                minimize_to_tray: false,
                tray_shortcut: None,
                launch_on_startup: true,
                quota_refresh_interval_mins: Some(3),
            }
        );
    }

    #[test]
    fn save_preferences_round_trips_boolean_and_shortcut_values() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("nested/preferences.json");

        let saved_false = save_preferences(
            &path,
            AppPreferences {
                minimize_to_tray: false,
                tray_shortcut: Some("shift+ctrl+a".to_owned()),
                launch_on_startup: false,
                quota_refresh_interval_mins: Some(5),
            },
        )
        .unwrap();
        assert_eq!(
            saved_false,
            AppPreferences {
                minimize_to_tray: false,
                tray_shortcut: Some("Ctrl+Shift+A".to_owned()),
                launch_on_startup: false,
                quota_refresh_interval_mins: Some(5),
            }
        );
        assert_eq!(
            load_preferences(&path).unwrap(),
            AppPreferences {
                minimize_to_tray: false,
                tray_shortcut: Some("Ctrl+Shift+A".to_owned()),
                launch_on_startup: false,
                quota_refresh_interval_mins: Some(5),
            }
        );

        let saved_true = save_preferences(
            &path,
            AppPreferences {
                minimize_to_tray: true,
                tray_shortcut: Some("   ".to_owned()),
                launch_on_startup: true,
                quota_refresh_interval_mins: None,
            },
        )
        .unwrap();
        // `None` (disabled) serializes as an explicit `null`, so it round-trips
        // instead of being omitted and re-read as the legacy default interval.
        assert_eq!(
            saved_true,
            AppPreferences {
                minimize_to_tray: true,
                tray_shortcut: None,
                launch_on_startup: true,
                quota_refresh_interval_mins: None,
            }
        );
        let raw = fs::read_to_string(&path).unwrap();
        assert!(
            raw.contains("\"quotaRefreshIntervalMins\": null"),
            "disabled interval must serialize as explicit null, got: {raw}"
        );
        assert_eq!(
            load_preferences(&path).unwrap(),
            AppPreferences {
                minimize_to_tray: true,
                tray_shortcut: None,
                launch_on_startup: true,
                quota_refresh_interval_mins: None,
            }
        );

        // An explicit `null` in a hand-written/legacy file also means disabled,
        // while a file without the key entirely gets the default interval.
        fs::write(&path, r#"{"quotaRefreshIntervalMins":null}"#).unwrap();
        assert_eq!(
            load_preferences(&path).unwrap().quota_refresh_interval_mins,
            None
        );
        fs::write(&path, "{}").unwrap();
        assert_eq!(
            load_preferences(&path).unwrap().quota_refresh_interval_mins,
            Some(3)
        );
    }

    #[test]
    fn quota_refresh_interval_is_clamped_into_range() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        fs::write(&path, r#"{"quotaRefreshIntervalMins":999}"#).unwrap();
        assert_eq!(
            load_preferences(&path).unwrap().quota_refresh_interval_mins,
            Some(120)
        );

        fs::write(&path, r#"{"quotaRefreshIntervalMins":0}"#).unwrap();
        assert_eq!(
            load_preferences(&path).unwrap().quota_refresh_interval_mins,
            Some(1)
        );

        let saved = save_preferences(
            &path,
            AppPreferences {
                quota_refresh_interval_mins: Some(999),
                ..AppPreferences::default()
            },
        )
        .unwrap();
        assert_eq!(saved.quota_refresh_interval_mins, Some(120));
    }

    #[test]
    fn normalize_and_gtk_accelerator_handle_valid_and_invalid_shortcuts() {
        assert_eq!(
            normalize_tray_shortcut(Some("super+alt+space")).unwrap(),
            Some("Alt+Super+Space".to_owned())
        );
        assert_eq!(
            normalize_tray_shortcut(Some("f9")).unwrap(),
            Some("F9".to_owned())
        );
        assert_eq!(
            to_gtk_accelerator("Ctrl+Shift+A").unwrap(),
            "<Control><Shift>a"
        );
        assert_eq!(
            to_gtk_accelerator("Alt+Super+Space").unwrap(),
            "<Alt><Super>space"
        );
        assert_eq!(to_gtk_accelerator("F9").unwrap(), "F9");

        assert!(normalize_tray_shortcut(Some("A")).is_err());
        assert!(normalize_tray_shortcut(Some("F5")).is_err());
        assert!(normalize_tray_shortcut(Some("F12")).is_err());
        assert!(normalize_tray_shortcut(Some("Ctrl+Tab")).is_err());
        assert!(normalize_tray_shortcut(Some("Ctrl")).is_err());
        assert!(normalize_tray_shortcut(Some("Ctrl+Ctrl+A")).is_err());
        assert!(normalize_tray_shortcut(Some("Ctrl+Escape")).is_err());
        assert!(normalize_tray_shortcut(Some("Ctrl++A")).is_err());
    }
}

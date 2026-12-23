//! Language of the texts the operating system draws for us: tray tooltips, the tray menu and
//! the desktop shortcut name. The interface reports the language it renders; it is saved here
//! so those texts are already right at the next startup, before any window has loaded.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU8, AtomicU32, Ordering},
};

const LANGUAGE_FILE: &str = "language";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Language {
    En,
    PtBr,
}

impl Language {
    pub(crate) const fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::PtBr => "pt-BR",
        }
    }

    /// Same rule as the interface: Brazilian Portuguese only for a pt-BR tag, English
    /// otherwise. Accepts POSIX forms such as `pt_BR.UTF-8`.
    fn from_tag(tag: &str) -> Self {
        let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
        let tag = tag.split(['.', '@']).next().unwrap_or_default();
        if tag == "pt-br" || tag.starts_with("pt-br-") {
            Self::PtBr
        } else {
            Self::En
        }
    }
}

// Only Linux has a tray menu, sensor icons and a desktop shortcut to name.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Text {
    OpenApp,
    SwitchingTooltip,
    LoadingTooltip,
    ShortcutName,
    CodexAccount,
    PlatonAccount,
    MetaAccount,
    Quota,
    Limit,
    Budget,
    Named,
    Network,
    Storage,
    Power,
    SystemMonitor,
    Unavailable,
}

impl Text {
    pub(crate) const fn in_language(self, language: Language) -> &'static str {
        let (en, pt_br) = match self {
            Self::OpenApp => ("Open Agents Manager", "Abrir o Agents Manager"),
            Self::SwitchingTooltip => (
                "Agents Manager — Switching account…",
                "Agents Manager — Trocando de conta…",
            ),
            Self::LoadingTooltip => ("Agents Manager — Loading…", "Agents Manager — Carregando…"),
            Self::ShortcutName => (
                "Agents Manager - Open tray menu",
                "Agents Manager - Abrir o menu da bandeja",
            ),
            Self::CodexAccount => ("Codex account", "Conta Codex"),
            Self::PlatonAccount => ("Platon account", "Conta Platon"),
            Self::MetaAccount => ("Meta account", "Conta Meta"),
            Self::Quota => ("Quota", "Cota"),
            Self::Limit => ("Limit", "Limite"),
            Self::Budget => ("Budget", "Orçamento"),
            Self::Named => ("Named", "Nomeados"),
            Self::Network => ("Network", "Rede"),
            Self::Storage => ("Storage", "Armazenamento"),
            Self::Power => ("Power", "Energia"),
            Self::SystemMonitor => ("System monitor", "Monitor do sistema"),
            Self::Unavailable => ("Unavailable", "Indisponível"),
        };
        match language {
            Language::En => en,
            Language::PtBr => pt_br,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Language::En as u8);
static REVISION: AtomicU32 = AtomicU32::new(1);

pub(crate) fn current() -> Language {
    if CURRENT.load(Ordering::Relaxed) == Language::PtBr as u8 {
        Language::PtBr
    } else {
        Language::En
    }
}

/// `text` in the current language.
pub(crate) fn text(text: Text) -> &'static str {
    text.in_language(current())
}

/// Grows with every language change; the tray menu uses it as its layout revision.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn revision() -> u32 {
    REVISION.load(Ordering::Relaxed)
}

fn language_path() -> Option<PathBuf> {
    crate::commands::data_dir()
        .ok()
        .map(|dir| dir.join(LANGUAGE_FILE))
}

/// The saved language, or the one of the system locale when nothing usable was saved.
fn load_from(path: Option<&Path>, env: impl Fn(&str) -> Option<String>) -> Language {
    let saved = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| match raw.trim() {
            "en" => Some(Language::En),
            "pt-BR" => Some(Language::PtBr),
            _ => None,
        });
    saved.unwrap_or_else(|| {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| env(name).filter(|value| !value.is_empty()))
            .map_or(Language::En, |tag| Language::from_tag(&tag))
    })
}

fn save_to(path: &Path, language: Language) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, language.tag())
}

/// Loads the language before anything native is created.
pub(crate) fn init() {
    let language = load_from(language_path().as_deref(), |name| std::env::var(name).ok());
    CURRENT.store(language as u8, Ordering::Relaxed);
}

/// Adopts and saves the language reported by the interface. Returns whether it changed.
pub(crate) fn set(tag: &str) -> std::io::Result<bool> {
    let language = Language::from_tag(tag);
    if let Some(path) = language_path() {
        save_to(&path, language)?;
    }
    let previous = CURRENT.swap(language as u8, Ordering::Relaxed);
    let changed = previous != language as u8;
    if changed {
        REVISION.fetch_add(1, Ordering::Relaxed);
    }
    Ok(changed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn env(lang: &'static str) -> impl Fn(&str) -> Option<String> {
        move |name| (name == "LANG").then(|| lang.to_owned())
    }

    #[test]
    fn without_a_saved_choice_the_system_locale_decides() {
        assert_eq!(load_from(None, env("pt_BR.UTF-8")), Language::PtBr);
        assert_eq!(load_from(None, env("pt_PT.UTF-8")), Language::En);
        assert_eq!(load_from(None, |_| None), Language::En);
        let lc_all = |name: &str| {
            Some(match name {
                "LC_ALL" => "C".to_owned(),
                _ => "pt_BR.UTF-8".to_owned(),
            })
        };
        assert_eq!(load_from(None, lc_all), Language::En);
    }

    #[test]
    fn the_saved_choice_wins_over_the_system_and_garbage_does_not() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("nested").join(LANGUAGE_FILE);
        save_to(&path, Language::PtBr).unwrap();
        assert_eq!(load_from(Some(&path), env("en_US.UTF-8")), Language::PtBr);
        save_to(&path, Language::En).unwrap();
        assert_eq!(load_from(Some(&path), env("pt_BR.UTF-8")), Language::En);
        std::fs::write(&path, "xx").unwrap();
        assert_eq!(load_from(Some(&path), env("pt_BR.UTF-8")), Language::PtBr);
    }

    #[test]
    fn texts_exist_in_both_languages() {
        assert_eq!(
            Text::OpenApp.in_language(Language::En),
            "Open Agents Manager"
        );
        assert_eq!(
            Text::OpenApp.in_language(Language::PtBr),
            "Abrir o Agents Manager"
        );
    }
}

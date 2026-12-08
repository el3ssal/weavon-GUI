//! Global-hotkey shortcut parsing and validation (pure, platform-neutral).
//!
//! The Tauri layer registers the normalized shortcut with
//! `tauri-plugin-global-shortcut`; this module only decides whether a
//! user-supplied combination is acceptable and canonicalizes its spelling
//! (e.g. `control + alt + w` → `Ctrl+Alt+W`) so settings storage, the UI,
//! and registration all agree on one string.
//!
//! Rules (deliberately stricter than the plugin's own parser):
//! - Exactly one main key, and modifiers must come before it.
//! - At least one of Ctrl / Alt is required, so a plain key (or
//!   Shift+key, which is just typing) can never be captured globally.
//! - The Windows/Super/Command key is rejected: Windows reserves most
//!   Win+key combinations for the OS, so they either fail to register or
//!   fight the shell. Ctrl/Alt/Shift combinations are the supported set.
//! - A small blocklist rejects combinations Windows itself owns
//!   (Ctrl+Alt+Delete, Alt+Tab, Alt+F4, Alt+Space, Ctrl+Shift+Esc, …)
//!   with a clear message instead of a cryptic OS registration failure.

/// Default show/hide shortcut. `Ctrl+Alt+W`: W for weavon, not reserved
/// by Windows, and not a common editor/browser/OS combination (unlike
/// Ctrl+Shift+W = close window, Alt+Space = system menu, or Win+key).
pub const DEFAULT_GLOBAL_HOTKEY: &str = "Ctrl+Alt+W";

/// Validate `input` and return its canonical spelling
/// (`Ctrl`/`Alt`/`Shift` in that order, then the key), or an error
/// message suitable for showing to the user.
pub fn normalize_shortcut(input: &str) -> Result<String, String> {
    let tokens: Vec<&str> = input.split('+').map(str::trim).collect();
    if tokens.iter().any(|t| t.is_empty()) {
        return Err(format!(
            "invalid shortcut {input:?}: empty part — write it like \"{DEFAULT_GLOBAL_HOTKEY}\""
        ));
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut key: Option<String> = None;

    for token in &tokens {
        let upper = token.to_ascii_uppercase();
        match upper.as_str() {
            "CTRL" | "CONTROL" => {
                if ctrl {
                    return Err(format!("invalid shortcut {input:?}: Ctrl given twice"));
                }
                ctrl = true;
            }
            "ALT" | "OPTION" => {
                if alt {
                    return Err(format!("invalid shortcut {input:?}: Alt given twice"));
                }
                alt = true;
            }
            "SHIFT" => {
                if shift {
                    return Err(format!("invalid shortcut {input:?}: Shift given twice"));
                }
                shift = true;
            }
            "WIN" | "WINDOWS" | "SUPER" | "META" | "CMD" | "COMMAND" | "COMMANDORCONTROL"
            | "COMMANDORCTRL" | "CMDORCTRL" | "CMDORCONTROL" => {
                return Err(format!(
                    "invalid shortcut {input:?}: the Windows/Command key is not supported \
                     (Windows reserves those combinations) — use Ctrl, Alt and/or Shift"
                ));
            }
            _ => {
                if key.is_some() {
                    return Err(format!(
                        "invalid shortcut {input:?}: only one main key is allowed, \
                         with modifiers first — write it like \"{DEFAULT_GLOBAL_HOTKEY}\""
                    ));
                }
                key = Some(normalize_key(token).ok_or_else(|| {
                    format!(
                        "invalid shortcut {input:?}: {token:?} is not a supported key \
                         (use A–Z, 0–9, F1–F24, Space, Enter, arrows, Home/End, \
                         PageUp/PageDown, Insert/Delete, or punctuation like Minus/Comma)"
                    )
                })?);
            }
        }
    }

    let key = key.ok_or_else(|| {
        format!(
            "invalid shortcut {input:?}: a main key is missing — \
             write it like \"{DEFAULT_GLOBAL_HOTKEY}\""
        )
    })?;

    if !ctrl && !alt {
        return Err(format!(
            "invalid shortcut {input:?}: include Ctrl or Alt so normal typing \
             is never captured — write it like \"{DEFAULT_GLOBAL_HOTKEY}\""
        ));
    }

    if is_reserved(ctrl, alt, shift, &key) {
        return Err(format!(
            "invalid shortcut {input:?}: that combination is reserved by Windows itself"
        ));
    }

    let mut parts: Vec<&str> = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    parts.push(&key);
    Ok(parts.join("+"))
}

/// Combinations Windows owns; registering them either fails at the OS
/// level or would fight the shell, so reject them up front.
fn is_reserved(ctrl: bool, alt: bool, shift: bool, key: &str) -> bool {
    matches!(
        (ctrl, alt, shift, key),
        // Secure attention / Task Manager.
        (true, true, false, "Delete")
            | (true, false, true, "Escape")
            // Window switching / closing / system menu.
            | (false, true, false, "Tab")
            | (false, true, true, "Tab")
            | (true, true, false, "Tab")
            | (false, true, false, "F4")
            | (false, true, false, "Space")
            | (false, true, false, "Escape")
            | (true, true, false, "Escape")
    )
}

/// Canonical spelling of one main key, or `None` if unsupported. The
/// accepted set mirrors what `global-hotkey` can parse on Windows, minus
/// keys that make no sense as a global hotkey (CapsLock, NumLock,
/// PrintScreen, media keys, …).
fn normalize_key(token: &str) -> Option<String> {
    let upper = token.to_ascii_uppercase();
    // Single letter / digit, optionally in plugin spelling (KeyW, Digit5).
    if upper.len() == 1 {
        let c = upper.chars().next()?;
        if c.is_ascii_alphanumeric() {
            return Some(upper);
        }
    }
    if let Some(rest) = upper.strip_prefix("KEY") {
        if rest.len() == 1 && rest.chars().next()?.is_ascii_alphabetic() {
            return Some(rest.to_string());
        }
        return None;
    }
    if let Some(rest) = upper.strip_prefix("DIGIT") {
        if rest.len() == 1 && rest.chars().next()?.is_ascii_digit() {
            return Some(rest.to_string());
        }
        return None;
    }
    // Function keys F1–F24.
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>()
            && (1..=24).contains(&n)
            && rest == n.to_string()
        {
            return Some(format!("F{n}"));
        }
        return None;
    }
    let canonical = match upper.as_str() {
        "SPACE" => "Space",
        "ENTER" | "RETURN" => "Enter",
        "TAB" => "Tab",
        "ESCAPE" | "ESC" => "Escape",
        "BACKSPACE" => "Backspace",
        "DELETE" | "DEL" => "Delete",
        "INSERT" | "INS" => "Insert",
        "HOME" => "Home",
        "END" => "End",
        "PAGEUP" | "PGUP" => "PageUp",
        "PAGEDOWN" | "PGDN" => "PageDown",
        "ARROWUP" | "UP" => "ArrowUp",
        "ARROWDOWN" | "DOWN" => "ArrowDown",
        "ARROWLEFT" | "LEFT" => "ArrowLeft",
        "ARROWRIGHT" | "RIGHT" => "ArrowRight",
        "MINUS" | "-" => "Minus",
        "EQUAL" | "=" => "Equal",
        "COMMA" | "," => "Comma",
        "PERIOD" | "." => "Period",
        "SLASH" | "/" => "Slash",
        "BACKSLASH" | "\\" => "Backslash",
        "SEMICOLON" | ";" => "Semicolon",
        "QUOTE" | "'" => "Quote",
        "BACKQUOTE" | "`" => "Backquote",
        "BRACKETLEFT" | "[" => "BracketLeft",
        "BRACKETRIGHT" | "]" => "BracketRight",
        _ => return None,
    };
    Some(canonical.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcut_is_valid_and_canonical() {
        assert_eq!(
            normalize_shortcut(DEFAULT_GLOBAL_HOTKEY).unwrap(),
            DEFAULT_GLOBAL_HOTKEY
        );
    }

    #[test]
    fn normalizes_case_spacing_and_aliases() {
        assert_eq!(
            normalize_shortcut("control + alt + w").unwrap(),
            "Ctrl+Alt+W"
        );
        assert_eq!(
            normalize_shortcut("SHIFT+ctrl+KeyK").unwrap(),
            "Ctrl+Shift+K"
        );
        assert_eq!(normalize_shortcut("alt+Digit5").unwrap(), "Alt+5");
        assert_eq!(
            normalize_shortcut("ctrl+alt+space").unwrap(),
            "Ctrl+Alt+Space"
        );
        assert_eq!(normalize_shortcut("Ctrl+Alt+F9").unwrap(), "Ctrl+Alt+F9");
        assert_eq!(
            normalize_shortcut("ctrl+shift+up").unwrap(),
            "Ctrl+Shift+ArrowUp"
        );
        assert_eq!(normalize_shortcut("alt+comma").unwrap(), "Alt+Comma");
    }

    #[test]
    fn rejects_missing_or_plain_keys() {
        for bad in [
            "", "Ctrl", "Ctrl+Alt", "W", "Shift+W", "F9", "Ctrl++W", "Ctrl+",
        ] {
            assert!(
                normalize_shortcut(bad).is_err(),
                "expected rejection: {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_two_main_keys_and_duplicates() {
        for bad in ["Ctrl+A+B", "Ctrl+Ctrl+W", "Alt+Alt+W", "Ctrl+Shift+Shift+W"] {
            assert!(
                normalize_shortcut(bad).is_err(),
                "expected rejection: {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_windows_key_and_unknown_keys() {
        for bad in [
            "Win+W",
            "Super+W",
            "CommandOrControl+W",
            "Ctrl+Alt+Banana",
            "Ctrl+Alt+F25",
            "Ctrl+Alt+F0",
            "Ctrl+Alt+CapsLock",
        ] {
            assert!(
                normalize_shortcut(bad).is_err(),
                "expected rejection: {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_windows_reserved_combinations() {
        for bad in [
            "Ctrl+Alt+Delete",
            "Ctrl+Shift+Escape",
            "Alt+Tab",
            "Alt+F4",
            "Alt+Space",
            "Alt+Escape",
        ] {
            let err = normalize_shortcut(bad).unwrap_err();
            assert!(err.contains("reserved"), "{bad}: {err}");
        }
        // Near-misses that are fine.
        assert!(normalize_shortcut("Ctrl+Alt+Space").is_ok());
        assert!(normalize_shortcut("Ctrl+Shift+W").is_ok());
    }
}

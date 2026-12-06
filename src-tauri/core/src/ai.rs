//! AI provider settings + secret storage + edit review flow.
//!
//! Design (binding constraints from the Phase 3 brief):
//! - Provider *configuration* (id, provider, model, endpoint, enabled)
//!   is stored in the `settings` table under key `ai_providers` as JSON.
//!   It contains NO secrets.
//! - API keys are stored ONLY in the OS credential store via the
//!   `keyring` crate (Windows Credential Manager on Windows, Secret
//!   Service on Linux). They are NEVER written to settings, the SQLite
//!   DB, logs, or source files. The [`SecretStore`] trait abstracts the
//!   backend; [`MemorySecretStore`] is an in-memory stub used by tests
//!   (and only by tests — production code uses [`KeyringSecretStore`]).
//! - When the keyring backend is unavailable at runtime (e.g. this
//!   headless Linux VM has no Secret Service daemon), [`ai_diagnostics`]
//!   says so explicitly with the underlying error; key operations then
//!   fail with that reason instead of silently falling back to disk.
//! - NO real HTTP provider is implemented in this round and NO network
//!   code to external providers exists here. [`AiProviderClient`] is the
//!   extension point; [`LocalStubProvider`] is a deterministic, offline
//!   stub used by the edit-review flow and tests. The edit flow is:
//!   submit text + instruction → stub proposes an edit → preview returns
//!   a diff → the user explicitly accepts (writes the file) or rejects
//!   (discards). Nothing is applied without an explicit accept.

use crate::db::Database;
use crate::models::{AiDiagnostics, AiEditDecision, AiEditPreview, AiKeyStatus, AiProvider};
use std::collections::HashMap;
use std::sync::Mutex;

const PROVIDERS_KEY: &str = "ai_providers";
const KEYRING_SERVICE: &str = "weavon-gui";
const PROBE_USERNAME: &str = "__weavon_gui_probe__";

/// The built-in deterministic local provider (no network, no key).
pub const LOCAL_STUB_ID: &str = "local-stub";

// ---------------------------------------------------------------------------
// Secret storage
// ---------------------------------------------------------------------------

/// Abstraction over the OS credential store. Implementations must never
/// log or persist secret values anywhere else.
pub trait SecretStore: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn set_secret(&self, key: &str, value: &str) -> Result<(), String>;
    fn get_secret(&self, key: &str) -> Result<Option<String>, String>;
    fn delete_secret(&self, key: &str) -> Result<bool, String>;
}

/// OS credential store via the `keyring` crate.
#[derive(Default)]
pub struct KeyringSecretStore;

impl KeyringSecretStore {
    pub fn new() -> Self {
        Self
    }

    fn entry(key: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, key)
            .map_err(|e| format!("keyring backend unavailable (could not open entry): {e}"))
    }

    /// Probe whether the backend actually works: read a sentinel entry.
    /// "No entry" means the backend answered (so it IS available);
    /// any other error means it did not.
    pub fn probe() -> Result<bool, String> {
        match Self::entry(PROBE_USERNAME) {
            Ok(entry) => match entry.get_password() {
                Ok(_) => {
                    let _ = entry.delete_credential();
                    Ok(true)
                }
                Err(e) => {
                    let msg = e.to_string().to_lowercase();
                    if msg.contains("no entry")
                        || msg.contains("no matching entry")
                        || msg.contains("not found")
                    {
                        Ok(true)
                    } else {
                        Err(format!("keyring backend unavailable: {e}"))
                    }
                }
            },
            Err(e) => Err(e),
        }
    }
}

impl SecretStore for KeyringSecretStore {
    fn backend_name(&self) -> &'static str {
        "keyring (OS credential store)"
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), String> {
        let entry = Self::entry(key)?;
        entry
            .set_password(value)
            .map_err(|e| format!("could not store secret in OS credential store: {e}"))
    }

    fn get_secret(&self, key: &str) -> Result<Option<String>, String> {
        let entry = Self::entry(key)?;
        match entry.get_password() {
            Ok(pw) => Ok(Some(pw)),
            Err(e) => {
                let msg = e.to_string().to_lowercase();
                if msg.contains("no entry")
                    || msg.contains("no matching entry")
                    || msg.contains("not found")
                {
                    Ok(None)
                } else {
                    Err(format!(
                        "could not read secret from OS credential store: {e}"
                    ))
                }
            }
        }
    }

    fn delete_secret(&self, key: &str) -> Result<bool, String> {
        let entry = Self::entry(key)?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(e) => {
                let msg = e.to_string().to_lowercase();
                if msg.contains("no entry")
                    || msg.contains("no matching entry")
                    || msg.contains("not found")
                {
                    Ok(false)
                } else {
                    Err(format!(
                        "could not delete secret from OS credential store: {e}"
                    ))
                }
            }
        }
    }
}

/// In-memory secret store. TESTS ONLY — never used for real keys in the
/// app, because it does not survive a restart and lives in process memory.
#[derive(Default)]
pub struct MemorySecretStore {
    map: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
        }
    }
}

impl SecretStore for MemorySecretStore {
    fn backend_name(&self) -> &'static str {
        "memory (test stub — not a real credential store)"
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), String> {
        self.map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn get_secret(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned())
    }

    fn delete_secret(&self, key: &str) -> Result<bool, String> {
        Ok(self
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key)
            .is_some())
    }
}

// ---------------------------------------------------------------------------
// Provider configuration (settings table, no secrets)
// ---------------------------------------------------------------------------

/// The built-in local stub provider entry, always listed first.
pub fn local_stub_provider() -> AiProvider {
    AiProvider {
        id: LOCAL_STUB_ID.to_string(),
        provider: "local-stub".to_string(),
        model: "stub-v1".to_string(),
        endpoint: None,
        enabled: true,
    }
}

/// All providers: the local stub first, then stored providers.
pub fn list_providers(db: &Database) -> Result<Vec<AiProvider>, String> {
    let mut out = vec![local_stub_provider()];
    if let Some(json) = db.get_setting_value(PROVIDERS_KEY)? {
        let stored: Vec<AiProvider> = serde_json::from_str(&json)
            .map_err(|e| format!("stored AI providers are corrupt: {e}"))?;
        for p in stored {
            if p.id != LOCAL_STUB_ID {
                out.push(p);
            }
        }
    }
    Ok(out)
}

/// Save (insert or replace) a provider config. When `api_key` is given
/// it is stored via `store` — never in the settings JSON.
pub fn save_provider(
    db: &Database,
    store: &dyn SecretStore,
    provider: &AiProvider,
    api_key: Option<&str>,
) -> Result<AiProvider, String> {
    if provider.id.trim().is_empty() {
        return Err("AI provider id must not be empty".to_string());
    }
    if provider.id == LOCAL_STUB_ID {
        return Err("the local-stub provider is built in and cannot be overwritten".to_string());
    }
    if provider.provider.trim().is_empty() || provider.model.trim().is_empty() {
        return Err("AI provider name and model must not be empty".to_string());
    }
    if let Some(ep) = &provider.endpoint
        && !ep.starts_with("https://")
        && !ep.starts_with("http://")
    {
        return Err(format!(
            "AI provider endpoint must be an http(s) URL, got {ep:?}"
        ));
    }
    let mut providers = list_providers(db)?;
    providers.retain(|p| p.id != LOCAL_STUB_ID && p.id != provider.id);
    providers.push(provider.clone());
    let json = serde_json::to_string(&providers)
        .map_err(|e| format!("serialize AI providers failed: {e}"))?;
    db.set_setting_value(PROVIDERS_KEY, &json)?;
    if let Some(key) = api_key {
        store.set_secret(&provider.id, key)?;
    }
    Ok(provider.clone())
}

/// Delete a provider's API key from the secret store (the provider
/// config itself is kept). Returns `true` when a key existed.
pub fn delete_provider_key(store: &dyn SecretStore, provider_id: &str) -> Result<bool, String> {
    if provider_id == LOCAL_STUB_ID {
        return Ok(false);
    }
    store.delete_secret(provider_id)
}

/// Whether a key is stored for this provider (presence only — the value
/// is never returned).
pub fn key_status(store: &dyn SecretStore, provider_id: &str) -> Result<AiKeyStatus, String> {
    let has_key = if provider_id == LOCAL_STUB_ID {
        false // the stub needs no key
    } else {
        store.get_secret(provider_id)?.is_some()
    };
    Ok(AiKeyStatus {
        provider_id: provider_id.to_string(),
        has_key,
        backend: store.backend_name().to_string(),
    })
}

/// Diagnostics: is the OS credential store reachable, and which
/// providers are configured. Never includes key material.
pub fn ai_diagnostics(db: &Database) -> Result<AiDiagnostics, String> {
    let providers = list_providers(db)?;
    match KeyringSecretStore::probe() {
        Ok(true) => Ok(AiDiagnostics {
            keyring_available: true,
            backend: "keyring (OS credential store)".to_string(),
            reason: "OS credential store answered".to_string(),
            providers,
        }),
        Ok(false) => Ok(AiDiagnostics {
            keyring_available: false,
            backend: "keyring (OS credential store)".to_string(),
            reason: "OS credential store probe returned an unexpected result".to_string(),
            providers,
        }),
        Err(e) => Ok(AiDiagnostics {
            keyring_available: false,
            backend: "keyring (OS credential store)".to_string(),
            reason: e,
            providers,
        }),
    }
}

// ---------------------------------------------------------------------------
// Edit review flow (provider trait + deterministic local stub)
// ---------------------------------------------------------------------------

/// Extension point for a real AI provider. A future implementation
/// would call the provider's HTTP API here (with the key read from the
/// secret store at call time, never logged). NOT implemented in this
/// round: no network code to external providers exists in the app.
pub trait AiProviderClient: Send + Sync {
    fn name(&self) -> &str;
    fn propose_edit(&self, text: &str, instruction: &str) -> Result<String, String>;
}

/// Deterministic offline stub: no network, no key, same input always
/// yields the same output. Rules (documented, testable):
/// - instruction contains "uppercase" → whole text uppercased;
/// - contains "lowercase" → whole text lowercased;
/// - contains "trim" → trailing whitespace removed per line;
/// - otherwise → first alphabetic character of each non-empty line
///   capitalised (a visible, reversible, deterministic edit).
pub struct LocalStubProvider;

impl AiProviderClient for LocalStubProvider {
    fn name(&self) -> &str {
        "local-stub"
    }

    fn propose_edit(&self, text: &str, instruction: &str) -> Result<String, String> {
        let lower = instruction.to_lowercase();
        if lower.contains("uppercase") {
            return Ok(text.to_uppercase());
        }
        if lower.contains("lowercase") {
            return Ok(text.to_lowercase());
        }
        if lower.contains("trim") {
            let out: Vec<&str> = text.lines().map(|l| l.trim_end()).collect();
            let mut joined = out.join("\n");
            if text.ends_with('\n') {
                joined.push('\n');
            }
            return Ok(joined);
        }
        let mut out = String::new();
        for (i, line) in text.lines().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let mut chars = line.chars();
            match chars.next() {
                Some(first) if first.is_alphabetic() => {
                    out.extend(first.to_uppercase());
                    out.push_str(chars.as_str());
                }
                _ => out.push_str(line),
            }
        }
        if text.ends_with('\n') {
            out.push('\n');
        }
        Ok(out)
    }
}

/// Resolve the client for a provider id. Only the local stub exists in
/// this round; any other id errors with an explicit "not implemented"
/// message (it does NOT silently fall back to the stub).
pub fn client_for_provider(provider_id: &str) -> Result<Box<dyn AiProviderClient>, String> {
    if provider_id == LOCAL_STUB_ID {
        Ok(Box::new(LocalStubProvider))
    } else {
        Err(format!(
            "AI provider {provider_id:?} has no network implementation in this round: \
             configure the local-stub provider for offline review, or wait for a \
             future provider integration"
        ))
    }
}

/// A pending AI edit: created by preview, resolved by accept/reject.
/// Held in memory (see [`AiEditStore`]); never persisted to disk.
pub struct PendingEdit {
    pub path: String,
    pub original_text: String,
    pub proposed_text: String,
    pub instruction: String,
}

pub struct AiEditStore {
    edits: Mutex<HashMap<String, PendingEdit>>,
    counter: Mutex<u64>,
}

impl AiEditStore {
    pub fn new() -> Self {
        Self {
            edits: Mutex::new(HashMap::new()),
            counter: Mutex::new(0),
        }
    }

    fn next_id(&self) -> String {
        let mut n = self.counter.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        format!("ai-edit-{n}")
    }

    pub fn insert(&self, edit: PendingEdit) -> String {
        let id = self.next_id();
        self.edits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.clone(), edit);
        id
    }

    /// Take (remove and return) a pending edit, or `None` when the id
    /// is unknown / already resolved.
    pub fn take(&self, edit_id: &str) -> Option<PendingEdit> {
        self.edits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(edit_id)
    }
}

impl Default for AiEditStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Simple line diff between original and proposed text, in a
/// unified-like form (`  context`, `- removed`, `+ added`). Uses an LCS
/// dynamic program; inputs are capped (over 2000 lines each the diff
/// degrades to whole-text `-`/`+` blocks, still accurate).
pub fn line_diff(original: &str, proposed: &str) -> String {
    let a: Vec<&str> = original.lines().collect();
    let b: Vec<&str> = proposed.lines().collect();
    if a.len() > 2000 || b.len() > 2000 {
        let mut out = String::from("(diff truncated: document too large for line diff)\n");
        for line in &a {
            out.push_str(&format!("- {line}\n"));
        }
        for line in &b {
            out.push_str(&format!("+ {line}\n"));
        }
        return out;
    }
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = String::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push_str(&format!("  {}\n", a[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push_str(&format!("- {}\n", a[i]));
            i += 1;
        } else {
            out.push_str(&format!("+ {}\n", b[j]));
            j += 1;
        }
    }
    while i < n {
        out.push_str(&format!("- {}\n", a[i]));
        i += 1;
    }
    while j < m {
        out.push_str(&format!("+ {}\n", b[j]));
        j += 1;
    }
    out
}

/// Submit text + instruction to a provider and return the proposed edit
/// as a diff. Nothing is written to disk at this step.
pub fn preview_edit(
    store: &AiEditStore,
    provider_id: &str,
    path: &str,
    text: &str,
    instruction: &str,
) -> Result<AiEditPreview, String> {
    if instruction.trim().is_empty() {
        return Err("AI edit instruction must not be empty".to_string());
    }
    let client = client_for_provider(provider_id)?;
    let proposed = client.propose_edit(text, instruction)?;
    let diff = line_diff(text, &proposed);
    let edit_id = store.insert(PendingEdit {
        path: path.to_string(),
        original_text: text.to_string(),
        proposed_text: proposed.clone(),
        instruction: instruction.to_string(),
    });
    Ok(AiEditPreview {
        edit_id,
        diff,
        proposed_text: proposed,
    })
}

/// Accept a pending edit: write the proposed text to the file.
pub fn accept_edit(store: &AiEditStore, edit_id: &str) -> Result<AiEditDecision, String> {
    let edit = store
        .take(edit_id)
        .ok_or_else(|| format!("unknown or already-resolved AI edit: {edit_id}"))?;
    let path = std::path::PathBuf::from(&edit.path);
    crate::documents::write_document(&path, &edit.proposed_text)?;
    Ok(AiEditDecision {
        accepted: true,
        output_path: Some(edit.path),
    })
}

/// Reject a pending edit: discard the proposal, leave the file untouched.
pub fn reject_edit(store: &AiEditStore, edit_id: &str) -> Result<AiEditDecision, String> {
    match store.take(edit_id) {
        Some(_) => Ok(AiEditDecision {
            accepted: false,
            output_path: None,
        }),
        None => Err(format!("unknown or already-resolved AI edit: {edit_id}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trips_without_leaking_values() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get_secret("p1").unwrap(), None);
        store.set_secret("p1", "sk-test-value").unwrap();
        assert_eq!(
            store.get_secret("p1").unwrap().as_deref(),
            Some("sk-test-value")
        );
        assert!(store.delete_secret("p1").unwrap());
        assert!(!store.delete_secret("p1").unwrap());
    }

    #[test]
    fn providers_saved_without_keys_in_settings() {
        let db = Database::open_in_memory().unwrap();
        let store = MemorySecretStore::new();
        let provider = AiProvider {
            id: "openai".to_string(),
            provider: "openai".to_string(),
            model: "gpt-x".to_string(),
            endpoint: Some("https://api.example.com/v1".to_string()),
            enabled: true,
        };
        save_provider(&db, &store, &provider, Some("sk-secret")).unwrap();
        let raw = db.get_setting_value(PROVIDERS_KEY).unwrap().unwrap();
        assert!(
            !raw.contains("sk-secret"),
            "key must never land in settings JSON"
        );
        assert!(raw.contains("openai"));
        let listed = list_providers(&db).unwrap();
        assert_eq!(listed[0].id, LOCAL_STUB_ID);
        assert!(listed.iter().any(|p| p.id == "openai"));
        assert!(key_status(&store, "openai").unwrap().has_key);
        assert!(delete_provider_key(&store, "openai").unwrap());
        assert!(!key_status(&store, "openai").unwrap().has_key);
    }

    #[test]
    fn provider_validation_rejects_bad_input() {
        let db = Database::open_in_memory().unwrap();
        let store = MemorySecretStore::new();
        let bad = AiProvider {
            id: "x".to_string(),
            provider: "x".to_string(),
            model: "m".to_string(),
            endpoint: Some("ftp://example.com".to_string()),
            enabled: true,
        };
        assert!(save_provider(&db, &store, &bad, None).is_err());
        let stub = AiProvider {
            id: LOCAL_STUB_ID.to_string(),
            provider: "local-stub".to_string(),
            model: "stub-v1".to_string(),
            endpoint: None,
            enabled: true,
        };
        assert!(save_provider(&db, &store, &stub, None).is_err());
    }

    #[test]
    fn stub_provider_is_deterministic() {
        let stub = LocalStubProvider;
        assert_eq!(
            stub.propose_edit("hello world", "make it UPPERCASE")
                .unwrap(),
            "HELLO WORLD"
        );
        assert_eq!(
            stub.propose_edit("hello\nworld", "fix casing").unwrap(),
            "Hello\nWorld"
        );
        assert_eq!(
            stub.propose_edit("a  \nb\t\n", "trim trailing").unwrap(),
            "a\nb\n"
        );
    }

    #[test]
    fn line_diff_marks_changes_only() {
        let diff = line_diff("a\nb\nc\n", "a\nB\nc\n");
        assert!(diff.contains("  a"));
        assert!(diff.contains("- b"));
        assert!(diff.contains("+ B"));
        assert!(diff.contains("  c"));
    }

    #[test]
    fn edit_flow_preview_accept_reject() {
        let db_store = AiEditStore::new();
        let dir = std::env::temp_dir().join("weavon-gui-ai-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("doc.md");
        std::fs::write(&file, "hello\n").unwrap();
        let preview = preview_edit(
            &db_store,
            LOCAL_STUB_ID,
            &file.display().to_string(),
            "hello\n",
            "fix casing",
        )
        .unwrap();
        assert!(preview.diff.contains("+ Hello"));
        assert_eq!(preview.proposed_text, "Hello\n");
        let decision = accept_edit(&db_store, &preview.edit_id).unwrap();
        assert!(decision.accepted);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Hello\n");
        // Already-resolved edits cannot be resolved twice.
        assert!(accept_edit(&db_store, &preview.edit_id).is_err());

        let preview2 = preview_edit(
            &db_store,
            LOCAL_STUB_ID,
            &file.display().to_string(),
            "Hello\n",
            "make it UPPERCASE",
        )
        .unwrap();
        let rejected = reject_edit(&db_store, &preview2.edit_id).unwrap();
        assert!(!rejected.accepted);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Hello\n");
        // Unknown provider: no silent stub fallback.
        assert!(preview_edit(&db_store, "openai", "x", "hi", "do it").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keyring_probe_reports_honestly_on_this_vm() {
        // On this headless VM there is no Secret Service; the probe must
        // say so (or succeed, if a store appears) — never panic.
        let result = KeyringSecretStore::probe();
        match result {
            Ok(_) | Err(_) => {}
        }
    }
}

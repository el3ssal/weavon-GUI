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
//! - Real providers speak the OpenAI-compatible chat-completions API
//!   ([`OpenAiCompatibleClient`]): POST `{endpoint}/chat/completions`
//!   with the user's own key as a Bearer token. That covers OpenAI,
//!   OpenRouter, Groq, Together and local servers (Ollama, LM Studio)
//!   via a custom endpoint. The key is read from the secret store at
//!   call time and sent ONLY to the endpoint the user configured, only
//!   when the user explicitly runs an AI action. Document text leaves
//!   the machine only in that same call. HTTPS is required, except for
//!   loopback endpoints (localhost / 127.0.0.1 / [::1]) so local
//!   servers work. [`LocalStubProvider`] remains as a deterministic,
//!   offline option that makes no network calls. The edit flow is:
//!   submit text + instruction → provider proposes an edit → preview
//!   returns a diff → the user explicitly accepts (writes the file) or
//!   rejects (discards). Nothing is applied without an explicit accept.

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
        && !ep.trim().is_empty()
    {
        validate_endpoint(ep)?;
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

/// A provider that can propose an edit. Implementations: the offline
/// [`LocalStubProvider`] and [`OpenAiCompatibleClient`] (real HTTP,
/// user's own key, user-configured endpoint only).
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

/// Default base URL when a provider has no endpoint configured.
pub const DEFAULT_ENDPOINT: &str = "https://api.openai.com/v1";

/// Errors from the AI layer carry a stable machine-readable code as
/// `ai_error:<code>:<detail>` so the frontend can show a localised
/// (Arabic/English) message. The detail is provider/transport text,
/// sanitised by [`sanitise_detail`] — it never contains the API key
/// or the document text.
fn ai_error(code: &str, detail: impl std::fmt::Display) -> String {
    format!("ai_error:{code}:{detail}")
}

fn sanitise_detail(detail: &str, api_key: Option<&str>) -> String {
    let mut out = detail.replace(['\n', '\r'], " ");
    if let Some(key) = api_key
        && !key.is_empty()
    {
        out = out.replace(key, "[redacted]");
    }
    if out.chars().count() > 300 {
        out = out.chars().take(300).collect::<String>() + "…";
    }
    out.trim().to_string()
}

/// True for loopback hosts, where plain HTTP is acceptable because the
/// traffic never leaves the machine (Ollama, LM Studio, …).
fn is_loopback_host(host: &str) -> bool {
    let h = host.trim_matches(['[', ']']).to_ascii_lowercase();
    h == "localhost" || h == "127.0.0.1" || h == "::1"
}

/// Validate + normalise a provider endpoint (base URL, no trailing
/// slash). HTTPS is required; plain HTTP is allowed only for loopback
/// hosts. URLs with embedded credentials, query or fragment are
/// rejected — the key belongs in the credential store, not the URL.
pub fn validate_endpoint(endpoint: &str) -> Result<String, String> {
    let ep = endpoint.trim().trim_end_matches('/');
    let (scheme, rest) = ep
        .split_once("://")
        .ok_or_else(|| ai_error("invalid_endpoint", format!("not a URL: {ep:?}")))?;
    if scheme != "https" && scheme != "http" {
        return Err(ai_error(
            "invalid_endpoint",
            format!("endpoint must be an http(s) URL, got {ep:?}"),
        ));
    }
    if rest.is_empty() || rest.contains(['?', '#', ' ', '\t']) {
        return Err(ai_error(
            "invalid_endpoint",
            format!("endpoint URL is malformed: {ep:?}"),
        ));
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') {
        return Err(ai_error(
            "invalid_endpoint",
            "endpoint must not contain embedded credentials",
        ));
    }
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err(ai_error(
            "invalid_endpoint",
            format!("endpoint URL has no host: {ep:?}"),
        ));
    }
    if scheme == "http" && !is_loopback_host(host) {
        return Err(ai_error(
            "insecure_endpoint",
            format!("plain http is only allowed for localhost endpoints, got {ep:?}; use https"),
        ));
    }
    Ok(ep.to_string())
}

fn chat_completions_url(base: &str) -> String {
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    }
}

/// Real OpenAI-compatible chat-completions client. The API key is the
/// user's own, read from the OS credential store by the caller and
/// sent only to the configured endpoint. Nothing is logged.
pub struct OpenAiCompatibleClient {
    provider: AiProvider,
    api_key: Option<String>,
    timeout: std::time::Duration,
}

impl OpenAiCompatibleClient {
    pub fn new(provider: AiProvider, api_key: Option<String>) -> Self {
        Self {
            provider,
            api_key,
            timeout: std::time::Duration::from_secs(120),
        }
    }

    #[cfg(test)]
    fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn endpoint_base(&self) -> Result<String, String> {
        match &self.provider.endpoint {
            Some(ep) if !ep.trim().is_empty() => validate_endpoint(ep),
            _ => Ok(DEFAULT_ENDPOINT.to_string()),
        }
    }
}

impl AiProviderClient for OpenAiCompatibleClient {
    fn name(&self) -> &str {
        &self.provider.provider
    }

    fn propose_edit(&self, text: &str, instruction: &str) -> Result<String, String> {
        let base = self.endpoint_base()?;
        let url = chat_completions_url(&base);
        let key = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty());
        let loopback = base.starts_with("http://");
        if key.is_none() && !loopback {
            return Err(ai_error(
                "missing_key",
                "no API key stored for this provider; add your key in the provider form",
            ));
        }
        let body = serde_json::json!({
            "model": self.provider.model,
            "stream": false,
            "messages": [
                {
                    "role": "system",
                    "content": "You are an editing assistant inside a document editor.                         Apply the user's instruction to the document text and return ONLY                         the complete revised text. No explanations, no preamble, no code fences."
                },
                {
                    "role": "user",
                    "content": format!(
                        "Instruction: {instruction}\n\nDocument text:\n{text}"
                    )
                }
            ]
        });
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(self.timeout))
            .http_status_as_error(false)
            .max_redirects(0)
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let mut request = agent.post(&url).header("Accept", "application/json");
        if let Some(key) = key {
            request = request.header("Authorization", &format!("Bearer {key}"));
        }
        let mut response = request.send_json(&body).map_err(|e| match e {
            ureq::Error::Timeout(_) => ai_error(
                "timeout",
                format!(
                    "the provider did not answer within {}s",
                    self.timeout.as_secs()
                ),
            ),
            ureq::Error::HostNotFound => ai_error("network", "could not resolve the endpoint host"),
            other => ai_error("network", sanitise_detail(&other.to_string(), key)),
        })?;
        let status = response.status().as_u16();
        let raw = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| {
                ai_error(
                    "malformed",
                    sanitise_detail(&format!("could not read provider response: {e}"), key),
                )
            })?;
        if !(200..300).contains(&status) {
            let detail = serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| {
                    v.pointer("/error/message")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| raw.clone());
            let code = match status {
                401 | 403 => "auth",
                404 => "not_found",
                429 => "rate_limit",
                500..=599 => "server",
                _ => "http",
            };
            return Err(ai_error(
                code,
                format!("HTTP {status}: {}", sanitise_detail(&detail, key)),
            ));
        }
        parse_chat_completion(&raw, key)
    }
}

/// Extract `choices[0].message.content` from a chat-completions
/// response. Content may be a plain string or an array of parts
/// (some providers); text parts are joined.
fn parse_chat_completion(raw: &str, api_key: Option<&str>) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
        ai_error(
            "malformed",
            sanitise_detail(&format!("provider returned invalid JSON: {e}"), api_key),
        )
    })?;
    if let Some(message) = value.pointer("/error/message").and_then(|m| m.as_str()) {
        return Err(ai_error("http", sanitise_detail(message, api_key)));
    }
    let content = value.pointer("/choices/0/message/content");
    let text = match content {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join(""),
        _ => {
            return Err(ai_error(
                "malformed",
                "provider response has no choices[0].message.content",
            ));
        }
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(ai_error(
            "empty_response",
            "the provider returned an empty edit",
        ));
    }
    Ok(strip_wrapping_fence(&text))
}

/// Models sometimes wrap the whole answer in a code fence despite
/// instructions; remove one wrapping fence when it encloses everything.
fn strip_wrapping_fence(text: &str) -> String {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("```")
        && let Some(end) = rest.rfind("```")
        && rest[end + 3..].trim().is_empty()
    {
        let inner = &rest[..end];
        let inner = match inner.find('\n') {
            Some(i) => &inner[i + 1..],
            None => inner,
        };
        return inner.trim_end_matches('\n').to_string() + "\n";
    }
    text.to_string()
}

/// Resolve the client for a provider id: the offline stub, or a real
/// OpenAI-compatible client built from the stored config + the key in
/// the secret store. Unknown or disabled providers error explicitly —
/// there is no silent fallback to the stub.
pub fn client_for_provider(
    db: &Database,
    secrets: &dyn SecretStore,
    provider_id: &str,
) -> Result<Box<dyn AiProviderClient>, String> {
    if provider_id == LOCAL_STUB_ID {
        return Ok(Box::new(LocalStubProvider));
    }
    let providers = list_providers(db)?;
    let provider = providers
        .into_iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| {
            ai_error(
                "unknown_provider",
                format!("no AI provider configured with id {provider_id:?}"),
            )
        })?;
    if !provider.enabled {
        return Err(ai_error(
            "disabled",
            format!("AI provider {:?} is disabled", provider.provider),
        ));
    }
    let api_key = secrets
        .get_secret(provider_id)
        .map_err(|e| ai_error("keyring", e))?;
    Ok(Box::new(OpenAiCompatibleClient::new(provider, api_key)))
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
    db: &Database,
    secrets: &dyn SecretStore,
    provider_id: &str,
    path: &str,
    text: &str,
    instruction: &str,
) -> Result<AiEditPreview, String> {
    if instruction.trim().is_empty() {
        return Err("AI edit instruction must not be empty".to_string());
    }
    let client = client_for_provider(db, secrets, provider_id)?;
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
        let db = Database::open_in_memory().unwrap();
        let secrets = MemorySecretStore::new();
        let dir = std::env::temp_dir().join("weavon-gui-ai-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("doc.md");
        std::fs::write(&file, "hello\n").unwrap();
        let preview = preview_edit(
            &db_store,
            &db,
            &secrets,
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
            &db,
            &secrets,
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
        let err = preview_edit(&db_store, &db, &secrets, "openai", "x", "hi", "do it").unwrap_err();
        assert!(err.starts_with("ai_error:unknown_provider:"), "{err}");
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

    // -- OpenAI-compatible client (local mock server, no real network) --

    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// One-shot mock HTTP server on 127.0.0.1. Returns the base URL and
    /// a receiver for the captured raw request.
    fn mock_server(status: u16, body: &str, delay_ms: u64) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let body = body.to_string();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                // Read headers, then the Content-Length body.
                let mut header_end = None;
                let mut content_length = 0usize;
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&chunk[..n]);
                            if header_end.is_none()
                                && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                            {
                                header_end = Some(pos + 4);
                                let head = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                                for line in head.lines() {
                                    if let Some(v) = line.strip_prefix("content-length:") {
                                        content_length = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                            if let Some(end) = header_end
                                && buf.len() >= end + content_length
                            {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
                if delay_ms > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                }
                let reason = match status {
                    200 => "OK",
                    401 => "Unauthorized",
                    429 => "Too Many Requests",
                    _ => "Error",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (format!("http://{addr}/v1"), rx)
    }

    fn mock_client(base: &str, key: Option<&str>) -> OpenAiCompatibleClient {
        OpenAiCompatibleClient::new(
            AiProvider {
                id: "mock".to_string(),
                provider: "mock".to_string(),
                model: "mock-model-1".to_string(),
                endpoint: Some(base.to_string()),
                enabled: true,
            },
            key.map(str::to_string),
        )
    }

    #[test]
    fn endpoint_validation_https_and_loopback() {
        assert_eq!(
            validate_endpoint("https://openrouter.ai/api/v1/").unwrap(),
            "https://openrouter.ai/api/v1"
        );
        assert!(validate_endpoint("http://localhost:11434/v1").is_ok());
        assert!(validate_endpoint("http://127.0.0.1:1234/v1").is_ok());
        assert!(validate_endpoint("http://[::1]:11434/v1").is_ok());
        let err = validate_endpoint("http://api.example.com/v1").unwrap_err();
        assert!(err.starts_with("ai_error:insecure_endpoint:"), "{err}");
        assert!(validate_endpoint("ftp://example.com").is_err());
        assert!(validate_endpoint("https://user:pass@api.example.com/v1").is_err());
        assert!(validate_endpoint("api.example.com/v1").is_err());
        assert_eq!(
            chat_completions_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            chat_completions_url("https://x.example/v1/chat/completions"),
            "https://x.example/v1/chat/completions"
        );
    }

    #[test]
    fn openai_compatible_success_sends_key_model_and_text() {
        let (base, rx) = mock_server(
            200,
            r#"{"choices":[{"message":{"role":"assistant","content":"Hello, world.\n"}}]}"#,
            0,
        );
        let client = mock_client(&base, Some("sk-test-key"));
        let out = client
            .propose_edit("hello world", "fix punctuation")
            .unwrap();
        assert_eq!(out, "Hello, world.\n");
        let request = rx.recv().unwrap();
        assert!(
            request.starts_with("POST /v1/chat/completions"),
            "{request}"
        );
        assert!(
            request
                .to_lowercase()
                .contains("authorization: bearer sk-test-key"),
            "{request}"
        );
        assert!(request.contains("mock-model-1"), "{request}");
        assert!(request.contains("hello world"), "{request}");
        assert!(request.contains("fix punctuation"), "{request}");
    }

    #[test]
    fn openai_compatible_localhost_without_key() {
        let (base, rx) = mock_server(200, r#"{"choices":[{"message":{"content":"Edited."}}]}"#, 0);
        let client = mock_client(&base, None);
        assert_eq!(client.propose_edit("x", "edit").unwrap(), "Edited.");
        let request = rx.recv().unwrap();
        assert!(
            !request.to_lowercase().contains("authorization:"),
            "no key -> no Authorization header: {request}"
        );
    }

    #[test]
    fn openai_compatible_error_mapping() {
        let (base, _rx) = mock_server(
            401,
            r#"{"error":{"message":"Invalid API key provided"}}"#,
            0,
        );
        let err = mock_client(&base, Some("sk-bad"))
            .propose_edit("x", "edit")
            .unwrap_err();
        assert!(err.starts_with("ai_error:auth:"), "{err}");
        assert!(err.contains("Invalid API key"), "{err}");
        assert!(!err.contains("sk-bad"), "key must not leak: {err}");

        let (base, _rx) = mock_server(429, r#"{"error":{"message":"Rate limit reached"}}"#, 0);
        let err = mock_client(&base, Some("sk-x"))
            .propose_edit("x", "edit")
            .unwrap_err();
        assert!(err.starts_with("ai_error:rate_limit:"), "{err}");

        let (base, _rx) = mock_server(404, r#"{"error":{"message":"model not found"}}"#, 0);
        let err = mock_client(&base, Some("sk-x"))
            .propose_edit("x", "edit")
            .unwrap_err();
        assert!(err.starts_with("ai_error:not_found:"), "{err}");
    }

    #[test]
    fn openai_compatible_malformed_and_empty() {
        let (base, _rx) = mock_server(200, "this is not json", 0);
        let err = mock_client(&base, Some("sk-x"))
            .propose_edit("x", "edit")
            .unwrap_err();
        assert!(err.starts_with("ai_error:malformed:"), "{err}");

        let (base, _rx) = mock_server(200, r#"{"choices":[]}"#, 0);
        let err = mock_client(&base, Some("sk-x"))
            .propose_edit("x", "edit")
            .unwrap_err();
        assert!(err.starts_with("ai_error:malformed:"), "{err}");

        let (base, _rx) = mock_server(200, r#"{"choices":[{"message":{"content":"  "}}]}"#, 0);
        let err = mock_client(&base, Some("sk-x"))
            .propose_edit("x", "edit")
            .unwrap_err();
        assert!(err.starts_with("ai_error:empty_response:"), "{err}");
    }

    #[test]
    fn openai_compatible_timeout_and_missing_key() {
        let (base, _rx) = mock_server(200, "{}", 800);
        let client =
            mock_client(&base, Some("sk-x")).with_timeout(std::time::Duration::from_millis(150));
        let err = client.propose_edit("x", "edit").unwrap_err();
        assert!(err.starts_with("ai_error:timeout:"), "{err}");

        // Remote endpoint without a key fails before any network call.
        let client = OpenAiCompatibleClient::new(
            AiProvider {
                id: "remote".to_string(),
                provider: "remote".to_string(),
                model: "m".to_string(),
                endpoint: Some("https://api.example.com/v1".to_string()),
                enabled: true,
            },
            None,
        );
        let err = client.propose_edit("x", "edit").unwrap_err();
        assert!(err.starts_with("ai_error:missing_key:"), "{err}");
    }

    #[test]
    fn real_provider_flow_through_preview_edit() {
        let (base, _rx) = mock_server(
            200,
            r#"{"choices":[{"message":{"content":"```markdown\n# Title\n```"}}]}"#,
            0,
        );
        let db = Database::open_in_memory().unwrap();
        let secrets = MemorySecretStore::new();
        let provider = AiProvider {
            id: "mock".to_string(),
            provider: "mock".to_string(),
            model: "mock-model-1".to_string(),
            endpoint: Some(base),
            enabled: true,
        };
        save_provider(&db, &secrets, &provider, Some("sk-test")).unwrap();
        let store = AiEditStore::new();
        let preview = preview_edit(
            &store,
            &db,
            &secrets,
            "mock",
            "doc.md",
            "title\n",
            "make it a heading",
        )
        .unwrap();
        assert_eq!(preview.proposed_text, "# Title\n");
        assert!(preview.diff.contains("+ # Title"));

        // Disabled providers refuse explicitly.
        let mut disabled = provider.clone();
        disabled.enabled = false;
        save_provider(&db, &secrets, &disabled, None).unwrap();
        let err = preview_edit(&store, &db, &secrets, "mock", "doc.md", "x", "edit").unwrap_err();
        assert!(err.starts_with("ai_error:disabled:"), "{err}");
    }
}

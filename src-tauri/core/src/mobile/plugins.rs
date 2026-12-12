//! Plugin system — permission model FIRST, prototype host second.
//!
//! A plugin is untrusted third-party code. The model in this module
//! exists so that no plugin can ever do anything the user did not
//! explicitly grant, and so the *default* is denial:
//!
//! - Every capability a plugin may use is a [`Permission`].
//! - A plugin declares what it wants in its [`PluginManifest`]; the
//!   manifest is parsed and validated (id, version, entry point,
//!   permission names) before anything else happens.
//! - Grants live in a [`PolicyStore`]: an explicit per-plugin,
//!   per-permission allow/deny table. Evaluation is
//!   explicit-deny-wins, then explicit-allow, then **deny by default**
//!   (an unlisted permission is denied, never granted).
//! - [`PluginHost`] loads manifests and enforces the policy on every
//!   host call: [`PluginHost::call`] refuses any call whose permission
//!   is not granted.
//!
//! EXPLICIT BOUNDARY: this round performs NO dynamic loading or
//! execution of plugin code. `PluginHost::call` is a dispatch stub
//! that proves the permission check; it runs no plugin code at all.
//! Real execution (sandboxed JS/WASM, capability-scoped host APIs)
//! is a later phase and must be designed against the threat model in
//! `documentation/PLUGIN_SECURITY.md` before it is attempted.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Capabilities a plugin may request. The set is closed: an unknown
/// permission string in a manifest is a parse error, never a new
/// capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    ReadDocuments,
    WriteDocuments,
    RunConversion,
    Network,
    ReadLibrary,
    RunOcr,
}

impl Permission {
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::ReadDocuments => "read-documents",
            Permission::WriteDocuments => "write-documents",
            Permission::RunConversion => "run-conversion",
            Permission::Network => "network",
            Permission::ReadLibrary => "read-library",
            Permission::RunOcr => "run-ocr",
        }
    }

    /// Parse a kebab-case permission name; `None` for unknown names.
    pub fn parse(s: &str) -> Option<Permission> {
        Some(match s {
            "read-documents" => Permission::ReadDocuments,
            "write-documents" => Permission::WriteDocuments,
            "run-conversion" => Permission::RunConversion,
            "network" => Permission::Network,
            "read-library" => Permission::ReadLibrary,
            "run-ocr" => Permission::RunOcr,
            _ => return None,
        })
    }

    /// All permissions, in the order they should be presented to users.
    pub const ALL: [Permission; 6] = [
        Permission::ReadDocuments,
        Permission::WriteDocuments,
        Permission::RunConversion,
        Permission::Network,
        Permission::ReadLibrary,
        Permission::RunOcr,
    ];
}

/// A plugin's declared identity and requested permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    /// Lowercase id, e.g. `com.example.wordcount`.
    pub id: String,
    pub name: String,
    /// `major.minor.patch`, all numeric.
    pub version: String,
    /// Permissions the plugin requests (duplicates rejected).
    pub permissions: Vec<Permission>,
    /// Relative path of the plugin entry point inside its folder,
    /// e.g. `index.js`. Recorded, never executed in this round.
    pub entry_point: String,
}

fn valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '_'
        })
        && id
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn valid_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn valid_entry_point(entry: &str) -> bool {
    if entry.is_empty() || entry.contains('\0') {
        return false;
    }
    if entry.starts_with('/') || entry.starts_with('\\') {
        return false; // absolute paths are forbidden
    }
    if entry.len() >= 2 && entry.as_bytes()[1] == b':' && entry.as_bytes()[0].is_ascii_alphabetic()
    {
        return false; // Windows drive paths are forbidden
    }
    // No `..` segments, no backslashes (entry points are `/`-separated).
    !entry.split('/').any(|seg| seg == ".." || seg.is_empty()) && !entry.contains('\\')
}

/// Raw manifest JSON shape (permissions arrive as strings, so an
/// unknown name can be reported instead of silently dropped).
#[derive(Debug, Deserialize)]
struct RawManifest {
    id: String,
    name: String,
    version: String,
    permissions: Vec<String>,
    entry_point: String,
}

impl PluginManifest {
    /// Parse and validate a manifest from JSON.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let raw: RawManifest =
            serde_json::from_str(json).map_err(|e| format!("cannot parse plugin manifest: {e}"))?;
        if !valid_plugin_id(&raw.id) {
            return Err(format!(
                "invalid plugin id {:?}: use lowercase letters, digits, '.', '-' or '_'",
                raw.id
            ));
        }
        if raw.name.trim().is_empty() {
            return Err("plugin name must not be empty".to_string());
        }
        if !valid_version(&raw.version) {
            return Err(format!(
                "invalid plugin version {:?}: expected major.minor.patch",
                raw.version
            ));
        }
        if !valid_entry_point(&raw.entry_point) {
            return Err(format!(
                "invalid plugin entry point {:?}: must be a relative path without '..'",
                raw.entry_point
            ));
        }
        let mut permissions = Vec::with_capacity(raw.permissions.len());
        for name in &raw.permissions {
            let Some(perm) = Permission::parse(name) else {
                return Err(format!("unknown plugin permission: {name:?}"));
            };
            if permissions.contains(&perm) {
                return Err(format!("duplicate plugin permission: {name:?}"));
            }
            permissions.push(perm);
        }
        Ok(PluginManifest {
            id: raw.id,
            name: raw.name,
            version: raw.version,
            permissions,
            entry_point: raw.entry_point,
        })
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| format!("cannot serialize manifest: {e}"))
    }
}

/// Allow / deny outcome of a policy evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyDecision {
    Allow,
    Deny,
}

/// Explicit per-plugin, per-permission grant/deny table.
///
/// Evaluation order (explicit-deny-wins):
/// 1. An explicit `deny` for this plugin + permission → [`PolicyDecision::Deny`].
/// 2. An explicit `allow` for this plugin + permission → [`PolicyDecision::Allow`].
/// 3. No entry → [`PolicyDecision::Deny`] (default deny; an unlisted
///    permission is never granted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyStore {
    /// plugin id → permission string → allow?
    grants: HashMap<String, HashMap<String, bool>>,
}

impl PolicyStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn grant(&mut self, plugin_id: &str, permission: Permission) {
        self.grants
            .entry(plugin_id.to_string())
            .or_default()
            .insert(permission.as_str().to_string(), true);
    }

    pub fn deny(&mut self, plugin_id: &str, permission: Permission) {
        self.grants
            .entry(plugin_id.to_string())
            .or_default()
            .insert(permission.as_str().to_string(), false);
    }

    /// Remove any explicit entry for this plugin + permission
    /// (evaluation falls back to default deny).
    pub fn revoke(&mut self, plugin_id: &str, permission: Permission) {
        if let Some(perms) = self.grants.get_mut(plugin_id) {
            perms.remove(permission.as_str());
        }
    }

    pub fn evaluate(&self, plugin_id: &str, permission: Permission) -> PolicyDecision {
        match self
            .grants
            .get(plugin_id)
            .and_then(|perms| perms.get(permission.as_str()))
        {
            Some(true) => PolicyDecision::Allow,
            _ => PolicyDecision::Deny,
        }
    }

    /// Serializable policy file format (versioned JSON):
    /// ```json
    /// {"version": 1, "policies": {"<plugin-id>": {"read-documents": "allow", "network": "deny"}}}
    /// ```
    pub fn to_json(&self) -> Result<String, String> {
        let mut policies = serde_json::Map::new();
        for (plugin_id, perms) in &self.grants {
            let mut obj = serde_json::Map::new();
            for (perm, allow) in perms {
                obj.insert(
                    perm.clone(),
                    serde_json::Value::String(if *allow { "allow" } else { "deny" }.to_string()),
                );
            }
            policies.insert(plugin_id.clone(), serde_json::Value::Object(obj));
        }
        serde_json::to_string(&serde_json::json!({ "version": 1, "policies": policies }))
            .map_err(|e| format!("cannot serialize policy store: {e}"))
    }

    /// Parse the policy file format. Unknown permission names and
    /// values other than `allow`/`deny` are errors; unknown plugin
    /// ids are accepted (the plugin may not be installed yet).
    pub fn from_json(json: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("cannot parse policy file: {e}"))?;
        let version = value
            .get("version")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "policy file is missing a numeric version".to_string())?;
        if version != 1 {
            return Err(format!("unsupported policy file version: {version}"));
        }
        let policies = value
            .get("policies")
            .and_then(|v| v.as_object())
            .ok_or_else(|| "policy file is missing the policies object".to_string())?;
        let mut store = PolicyStore::new();
        for (plugin_id, perms) in policies {
            let Some(perms) = perms.as_object() else {
                return Err(format!("policies for {plugin_id:?} are not an object"));
            };
            for (perm_name, decision) in perms {
                let Some(perm) = Permission::parse(perm_name) else {
                    return Err(format!("unknown permission in policy file: {perm_name:?}"));
                };
                let decision = decision
                    .as_str()
                    .ok_or_else(|| format!("policy for {perm_name:?} is not a string"))?;
                match decision {
                    "allow" => store.grant(plugin_id, perm),
                    "deny" => store.deny(plugin_id, perm),
                    _ => {
                        return Err(format!(
                            "policy for {perm_name:?} must be \"allow\" or \"deny\", got {decision:?}"
                        ));
                    }
                }
            }
        }
        Ok(store)
    }
}

/// Prototype plugin host: loads manifests and enforces the policy on
/// every call.
///
/// NO plugin code is loaded or executed here. [`PluginHost::call`]
/// only proves the permission check: it returns a stub acknowledgement
/// when the permission is granted and an error when it is not. A real
/// host that executes plugin code must be built on this check, never
/// around it.
#[derive(Debug, Default)]
pub struct PluginHost {
    manifests: HashMap<String, PluginManifest>,
    policy: PolicyStore,
}

impl PluginHost {
    pub fn new(policy: PolicyStore) -> Self {
        Self {
            manifests: HashMap::new(),
            policy,
        }
    }

    /// Load and validate a manifest. A plugin id may only be loaded once.
    pub fn load_manifest(&mut self, json: &str) -> Result<PluginManifest, String> {
        let manifest = PluginManifest::from_json(json)?;
        if self.manifests.contains_key(&manifest.id) {
            return Err(format!("plugin {:?} is already loaded", manifest.id));
        }
        self.manifests.insert(manifest.id.clone(), manifest.clone());
        Ok(manifest)
    }

    pub fn loaded(&self, plugin_id: &str) -> Option<&PluginManifest> {
        self.manifests.get(plugin_id)
    }

    pub fn policy_mut(&mut self) -> &mut PolicyStore {
        &mut self.policy
    }

    pub fn policy(&self) -> &PolicyStore {
        &self.policy
    }

    /// Dispatch a host call on behalf of a plugin, enforcing the
    /// permission model first. The permission must be both requested
    /// in the plugin's manifest AND granted in the policy; anything
    /// else is denied. No plugin code runs here (prototype stub).
    pub fn call(
        &self,
        plugin_id: &str,
        permission: Permission,
        action: &str,
    ) -> Result<String, String> {
        let Some(manifest) = self.manifests.get(plugin_id) else {
            return Err(format!("unknown plugin: {plugin_id:?}"));
        };
        if !manifest.permissions.contains(&permission) {
            return Err(format!(
                "plugin {:?} did not request permission {:?}; refusing call {action:?}",
                plugin_id,
                permission.as_str()
            ));
        }
        if self.policy.evaluate(plugin_id, permission) != PolicyDecision::Allow {
            return Err(format!(
                "permission {:?} is not granted to plugin {:?}; refusing call {action:?}",
                permission.as_str(),
                plugin_id
            ));
        }
        Ok(format!(
            "host call {action:?} permitted for plugin {:?} (permission {:?})",
            plugin_id,
            permission.as_str()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_json() -> &'static str {
        r#"{
            "id": "com.example.wordcount",
            "name": "Word Count",
            "version": "1.2.0",
            "permissions": ["read-documents", "read-library"],
            "entry_point": "index.js"
        }"#
    }

    #[test]
    fn manifest_parses_and_round_trips() {
        let m = PluginManifest::from_json(manifest_json()).unwrap();
        assert_eq!(m.id, "com.example.wordcount");
        assert_eq!(
            m.permissions,
            vec![Permission::ReadDocuments, Permission::ReadLibrary]
        );
        let back = PluginManifest::from_json(&m.to_json().unwrap()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn manifest_rejects_bad_fields() {
        let cases = [
            // Bad id (uppercase).
            manifest_json().replace("com.example.wordcount", "Com.Example"),
            // Bad version.
            manifest_json().replace("\"1.2.0\"", "\"1.2\""),
            // Traversal entry point.
            manifest_json().replace("index.js", "../evil.js"),
            // Absolute entry point.
            manifest_json().replace("index.js", "/etc/evil.js"),
            // Unknown permission.
            manifest_json().replace("read-library", "run-arbitrary-code"),
            // Duplicate permission.
            manifest_json().replace(
                "\"read-documents\", \"read-library\"",
                "\"read-documents\", \"read-documents\"",
            ),
        ];
        for json in cases {
            assert!(PluginManifest::from_json(&json).is_err(), "{json}");
        }
    }

    #[test]
    fn policy_explicit_deny_wins_and_default_is_deny() {
        let mut store = PolicyStore::new();
        let id = "com.example.wordcount";
        // No entry → deny.
        assert_eq!(
            store.evaluate(id, Permission::Network),
            PolicyDecision::Deny
        );
        store.grant(id, Permission::ReadDocuments);
        assert_eq!(
            store.evaluate(id, Permission::ReadDocuments),
            PolicyDecision::Allow
        );
        // Explicit deny overrides the earlier grant.
        store.deny(id, Permission::ReadDocuments);
        assert_eq!(
            store.evaluate(id, Permission::ReadDocuments),
            PolicyDecision::Deny
        );
        // Revoke → back to default deny.
        store.revoke(id, Permission::ReadDocuments);
        assert_eq!(
            store.evaluate(id, Permission::ReadDocuments),
            PolicyDecision::Deny
        );
        // Other plugins are unaffected.
        assert_eq!(
            store.evaluate("other.plugin", Permission::ReadDocuments),
            PolicyDecision::Deny
        );
    }

    #[test]
    fn policy_file_round_trip_and_rejects_bad_values() {
        let mut store = PolicyStore::new();
        store.grant("p1", Permission::ReadDocuments);
        store.deny("p1", Permission::Network);
        store.grant("p2", Permission::RunOcr);
        let json = store.to_json().unwrap();
        let back = PolicyStore::from_json(&json).unwrap();
        assert_eq!(back, store);
        assert!(PolicyStore::from_json(r#"{"version": 2, "policies": {}}"#).is_err());
        assert!(
            PolicyStore::from_json(r#"{"version": 1, "policies": {"p1": {"network": "maybe"}}}"#)
                .is_err()
        );
        assert!(
            PolicyStore::from_json(r#"{"version": 1, "policies": {"p1": {"fly": "allow"}}}"#)
                .is_err()
        );
    }

    #[test]
    fn host_allows_granted_and_denies_ungranted() {
        let mut policy = PolicyStore::new();
        policy.grant("com.example.wordcount", Permission::ReadDocuments);
        // read-library is requested in the manifest but NOT granted.
        let mut host = PluginHost::new(policy);
        host.load_manifest(manifest_json()).unwrap();

        // Granted + requested → allowed.
        assert!(
            host.call(
                "com.example.wordcount",
                Permission::ReadDocuments,
                "read-file"
            )
            .is_ok()
        );
        // Requested but ungranted → denied.
        let err = host
            .call(
                "com.example.wordcount",
                Permission::ReadLibrary,
                "list-library",
            )
            .unwrap_err();
        assert!(err.contains("not granted"), "{err}");
        // Never requested (not in the manifest at all) → denied.
        let err = host
            .call("com.example.wordcount", Permission::Network, "fetch")
            .unwrap_err();
        assert!(err.contains("did not request"), "{err}");
        // Unknown plugin → error.
        assert!(
            host.call("ghost.plugin", Permission::ReadDocuments, "read-file")
                .is_err()
        );
    }

    #[test]
    fn host_rejects_duplicate_manifest_load() {
        let mut host = PluginHost::new(PolicyStore::new());
        host.load_manifest(manifest_json()).unwrap();
        assert!(host.load_manifest(manifest_json()).is_err());
    }
}

//! Модель аккаунта и хранилище (DPAPI-зашифрованный JSON + бэкап).

use serde::{Deserialize, Serialize};

use crate::core::{paths, vault};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub user_id: Option<u32>,
    pub username: String,
    pub display_name: String,
    /// .ROBLOSECURITY — в открытом виде только в памяти.
    pub cookie: String,
    pub alias: String,
    pub note: String,
    pub favorite: bool,
    pub group: String,
    pub last_place_id: Option<u32>,
    /// unix-секунды последнего запуска
    pub last_launched: Option<u64>,
    pub created_at: u64,
}

impl Account {
    pub fn new(cookie: String) -> Self {
        Account {
            id: uuid::Uuid::new_v4().to_string(),
            user_id: None,
            username: String::new(),
            display_name: String::new(),
            cookie,
            alias: String::new(),
            note: String::new(),
            favorite: false,
            group: String::new(),
            last_place_id: None,
            last_launched: None,
            created_at: now_secs(),
        }
    }

    pub fn title(&self) -> &str {
        if !self.alias.is_empty() {
            &self.alias
        } else if !self.display_name.is_empty() {
            &self.display_name
        } else if !self.username.is_empty() {
            &self.username
        } else {
            "???"
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Относительное «N мин назад» без календарной математики.
pub fn relative_time(secs: u64, lang: &str) -> String {
    let now = now_secs();
    let diff = now.saturating_sub(secs);
    let en = lang == "en";
    if diff < 60 {
        if en { "just now".to_string() } else { "только что".to_string() }
    } else if diff < 3600 {
        if en {
            format!("{} min ago", diff / 60)
        } else {
            format!("{} мин назад", diff / 60)
        }
    } else if diff < 86400 {
        if en {
            format!("{} h ago", diff / 3600)
        } else {
            format!("{} ч назад", diff / 3600)
        }
    } else if en {
        format!("{} d ago", diff / 86400)
    } else {
        format!("{} дн назад", diff / 86400)
    }
}

#[derive(Serialize, Deserialize)]
struct VaultFile {
    version: u32,
    accounts: Vec<Account>,
}

pub struct AccountStore {
    pub accounts: Vec<Account>,
    pub load_error: Option<String>,
}

impl AccountStore {
    pub fn load() -> Self {
        let mut store = AccountStore {
            accounts: Vec::new(),
            load_error: None,
        };
        for path in [paths::vault_path(), paths::vault_backup_path()] {
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            match vault::unprotect(&bytes).and_then(|raw| {
                serde_json::from_slice::<VaultFile>(&raw)
                    .map_err(|e| format!("JSON: {e}"))
            }) {
                Ok(file) => {
                    store.accounts = file.accounts;
                    return store;
                }
                Err(e) => {
                    store.load_error = Some(format!("{}: {e}", path.display()));
                    crate::core::logger::warn(&format!("Не удалось прочитать {}: {e}", path.display()));
                }
            }
        }
        store
    }

    pub fn save(&self) {
        let file = VaultFile {
            version: 1,
            accounts: self.accounts.clone(),
        };
        let Ok(json) = serde_json::to_vec(&file) else {
            return;
        };
        let Ok(blob) = vault::protect(&json) else {
            crate::core::logger::error("Не удалось зашифровать хранилище (DPAPI)");
            return;
        };
        let target = paths::vault_path();
        let tmp = target.with_extension("dat.tmp");
        if std::fs::write(&tmp, &blob).is_err() {
            return;
        }
        // Предыдущий хороший файл -> .bak (защита от обрыва записи).
        if target.is_file() {
            let _ = std::fs::rename(&target, paths::vault_backup_path());
        }
        let _ = std::fs::rename(&tmp, &target);
    }

    pub fn add(&mut self, account: Account) {
        self.accounts.push(account);
        self.save();
    }

    pub fn update(&mut self, account: &Account) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account.id) {
            *a = account.clone();
        }
        self.save();
    }

    pub fn remove(&mut self, account_id: &str) {
        self.accounts.retain(|a| a.id != account_id);
        self.save();
    }

    pub fn get(&self, account_id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == account_id)
    }

    pub fn get_mut(&mut self, account_id: &str) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| a.id == account_id)
    }

    pub fn find_by_user_id(&self, user_id: u32) -> Option<&Account> {
        self.accounts.iter().find(|a| a.user_id == Some(user_id))
    }
}

// ------------------------------------------------------- парсинг вставленных кук

/// Разобрать вставленный текст в список (username, cookie).
/// Поддерживает: голую куку, `user:cookie`, `Cookie: .ROBLOSECURITY=...`, несколько строк.
pub fn parse_cookie_lines(text: &str) -> Vec<(String, String)> {
    let mut result = Vec::new();
    for raw in text.lines() {
        let mut line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.to_lowercase().starts_with("cookie:") {
            line = line["cookie:".len()..].trim();
        }
        if let Some(pos) = line.find(".ROBLOSECURITY=") {
            line = &line[pos + ".ROBLOSECURITY=".len()..];
            line = line.split(';').next().unwrap_or(line).trim();
        }
        if let Some(idx) = line.find("_|") {
            let cookie = line[idx..].split_whitespace().next().unwrap_or("").to_string();
            let username = line[..idx].trim_end_matches([':', ' ']).trim().to_string();
            if !cookie.is_empty() {
                result.push((username, cookie));
            }
            continue;
        }
        if let Some(first) = line.split_whitespace().next() {
            result.push((String::new(), first.to_string()));
        }
    }
    result
}

/// Импорт из старого Roblox Account Manager (AccountData.json).
pub fn import_ram_json(text: &str) -> Vec<(String, String)> {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let items = if data.is_array() {
        data.as_array().cloned().unwrap_or_default()
    } else {
        data.get("accounts")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for item in items {
        let cookie = item
            .get("ROBLOSECURITY")
            .or_else(|| item.get("cookie"))
            .or_else(|| item.get("Cookie"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let username = item
            .get("username")
            .or_else(|| item.get("Username"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !cookie.is_empty() {
            out.push((username.to_string(), cookie.to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_cookie() {
        let out = parse_cookie_lines("_|WARNING:-DO-NOT-SHARE-THIS-123");
        assert_eq!(out, vec![(String::new(), "_|WARNING:-DO-NOT-SHARE-THIS-123".to_string())]);
    }

    #[test]
    fn parses_user_cookie_lines() {
        let out = parse_cookie_lines("alice:_|AAA\nbob:_|BBB");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, "alice");
        assert_eq!(out[1].1, "_|BBB");
    }

    #[test]
    fn parses_cookie_header() {
        let out = parse_cookie_lines("Cookie: .ROBLOSECURITY=_|XYZ; other=1");
        assert_eq!(out, vec![(String::new(), "_|XYZ".to_string())]);
    }

    #[test]
    fn imports_ram_json() {
        let text = r#"[{"username":"alice","ROBLOSECURITY":"_|AAA"}]"#;
        assert_eq!(import_ram_json(text), vec![("alice".to_string(), "_|AAA".to_string())]);
    }
}

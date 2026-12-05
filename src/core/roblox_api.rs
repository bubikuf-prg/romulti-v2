//! Клиент публичных API Roblox: валидация куки, аватары, присутствие, парсинг целей.
//!
//! Все запросы — только на официальные хосты Roblox, с браузерным User-Agent.
//! Любая ошибка сети/API возвращает None/пусто, а не роняет приложение.

use std::sync::OnceLock;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::new_with_config(
            ureq::config::Config::builder()
                .http_status_as_error(false)
                .timeout_global(Some(std::time::Duration::from_secs(20)))
                .build(),
        )
    })
}

/// Низкоуровневый GET: (status, headers, body).
pub fn http_get(url: &str, cookie: Option<&str>) -> Option<(u16, Vec<(String, String)>, Vec<u8>)> {
    let mut req = agent().get(url).header("User-Agent", USER_AGENT);
    if let Some(c) = cookie {
        req = req.header("Cookie", format!(".ROBLOSECURITY={c}"));
    }
    let mut resp = req.call().ok()?;
    let status = resp.status().as_u16();
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                v.to_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    let body = resp.body_mut().read_to_vec().ok()?;
    Some((status, headers, body))
}

/// Низкоуровневый POST с JSON-телом.
pub fn http_post_json(
    url: &str,
    payload: &serde_json::Value,
    cookie: Option<&str>,
) -> Option<(u16, Vec<(String, String)>, Vec<u8>)> {
    let bytes = serde_json::to_vec(payload).ok()?;
    let mut req = agent()
        .post(url)
        .header("User-Agent", USER_AGENT)
        .header("Content-Type", "application/json");
    if let Some(c) = cookie {
        req = req.header("Cookie", format!(".ROBLOSECURITY={c}"));
    }
    let mut resp = req.send(bytes).ok()?;
    let status = resp.status().as_u16();
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                v.to_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    let body = resp.body_mut().read_to_vec().ok()?;
    Some((status, headers, body))
}

fn get_json_value(url: &str, cookie: Option<&str>) -> Option<serde_json::Value> {
    let (status, _, body) = http_get(url, cookie)?;
    if status != 200 {
        return None;
    }
    serde_json::from_slice(&body).ok()
}

fn post_json_value(
    url: &str,
    payload: &serde_json::Value,
    cookie: Option<&str>,
) -> Option<serde_json::Value> {
    let (status, _, body) = http_post_json(url, payload, cookie)?;
    if status != 200 {
        return None;
    }
    serde_json::from_slice(&body).ok()
}

// --------------------------------------------------------------- аккаунт

pub struct UserInfo {
    pub user_id: u32,
    pub username: String,
    pub display_name: String,
}

/// GET /v1/users/authenticated -> информация об аккаунте или None.
pub fn validate_cookie(cookie: &str) -> Option<UserInfo> {
    let data = get_json_value(
        "https://users.roblox.com/v1/users/authenticated",
        Some(cookie),
    )?;
    Some(UserInfo {
        user_id: data.get("id")?.as_u64()? as u32,
        username: data
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        display_name: data
            .get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

/// @username -> userId (для режима «следовать за игроком»).
pub fn resolve_username(username: &str) -> Option<u32> {
    let payload = serde_json::json!({
        "usernames": [username],
        "excludeBannedUsers": false,
    });
    let data = post_json_value(
        "https://users.roblox.com/v1/usernames/users",
        &payload,
        None,
    )?;
    data.get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_u64()
        .map(|v| v as u32)
}

// --------------------------------------------------------------- аватары

/// Батч-запрос headshot'ов: [(user_id, png_bytes)].
pub fn get_headshots(user_ids: &[u32]) -> Vec<(u32, Vec<u8>)> {
    let mut result = Vec::new();
    for chunk in user_ids.chunks(10) {
        let ids = chunk
            .iter()
            .map(|u| u.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let url = format!(
            "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={ids}&size=150x150&format=Png&isCircular=false"
        );
        let Some(data) = get_json_value(&url, None) else {
            continue;
        };
        let Some(items) = data.get("data").and_then(|v| v.as_array()) else {
            continue;
        };
        for item in items {
            let Some(img_url) = item.get("imageUrl").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(uid) = item.get("targetId").and_then(|v| v.as_u64()) else {
                continue;
            };
            if let Some((200, _, body)) = http_get(img_url, None) {
                if !body.is_empty() {
                    result.push((uid as u32, body));
                }
            }
        }
    }
    result
}

pub fn get_place_icon(place_id: u32) -> Option<Vec<u8>> {
    let url = format!(
        "https://thumbnails.roblox.com/v1/places/gameicon?placeIds={place_id}&size=150x150&format=Png"
    );
    let data = get_json_value(&url, None)?;
    let img_url = data
        .get("data")?
        .as_array()?
        .first()?
        .get("imageUrl")?
        .as_str()?;
    let (status, _, body) = http_get(img_url, None)?;
    if status == 200 && !body.is_empty() {
        Some(body)
    } else {
        None
    }
}

// --------------------------------------------------------------- присутствие / баланс

pub struct Presence {
    pub user_id: u32,
    pub place_id: Option<u32>,
    pub job_id: Option<String>,
    pub in_game: bool,
}

pub fn get_presence(cookie: &str, user_ids: &[u32]) -> Vec<Presence> {
    let payload = serde_json::json!({ "userIds": user_ids });
    let Some(data) = post_json_value(
        "https://presence.roblox.com/v1/presence/users",
        &payload,
        Some(cookie),
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(items) = data.get("userPresences").and_then(|v| v.as_array()) {
        for item in items {
            let Some(uid) = item.get("userId").and_then(|v| v.as_u64()) else {
                continue;
            };
            let place = item
                .get("gameId")
                .or_else(|| item.get("placeId"))
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let job = item
                .get("gameInstanceId")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            out.push(Presence {
                user_id: uid as u32,
                in_game: place.is_some(),
                place_id: place,
                job_id: job,
            });
        }
    }
    out
}

pub fn get_robux(cookie: &str, user_id: u32) -> Option<i64> {
    let data = get_json_value(
        &format!("https://economy.roblox.com/v1/users/{user_id}/currency"),
        Some(cookie),
    )?;
    data.get("robux")?.as_i64()
}

// --------------------------------------------------------------- цели запуска

#[derive(Debug, Clone, PartialEq)]
pub enum TargetKind {
    Home,
    Place,
    Job,
    Private,
    Follow,
}

#[derive(Debug, Clone)]
pub struct Target {
    pub kind: TargetKind,
    pub place_id: Option<u32>,
    pub job_id: Option<String>,
    pub access_code: Option<String>,
    pub user_id: Option<u32>,
    /// Для follow до разрешения в id.
    pub username: Option<String>,
}

impl Target {
    pub fn home() -> Self {
        Target {
            kind: TargetKind::Home,
            place_id: None,
            job_id: None,
            access_code: None,
            user_id: None,
            username: None,
        }
    }

    pub fn label(&self) -> String {
        match self.kind {
            TargetKind::Home => "Home".to_string(),
            TargetKind::Follow => match &self.username {
                Some(u) => format!("@{u}"),
                None => format!("Follow {}", self.user_id.unwrap_or(0)),
            },
            TargetKind::Job => format!(
                "Place {} · {}…",
                self.place_id.unwrap_or(0),
                self.job_id.as_deref().unwrap_or("").chars().take(8).collect::<String>()
            ),
            TargetKind::Private => format!("Private · Place {}", self.place_id.unwrap_or(0)),
            TargetKind::Place => format!("Place {}", self.place_id.unwrap_or(0)),
        }
    }
}

/// Разобрать ввод пользователя: placeId, ссылка на игру, приватный сервер,
/// jobId, @username или пусто (домой). Без сетевых вызовов.
pub fn parse_target(text: &str) -> Target {
    let t = text.trim();
    if t.is_empty() {
        return Target::home();
    }
    if let Some(name) = t.strip_prefix('@') {
        let name = name.trim();
        if !name.is_empty() {
            return Target {
                kind: TargetKind::Follow,
                place_id: None,
                job_id: None,
                access_code: None,
                user_id: None,
                username: Some(name.to_string()),
            };
        }
        return Target::home();
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(id) = t.parse::<u32>() {
            return Target {
                kind: TargetKind::Place,
                place_id: Some(id),
                job_id: None,
                access_code: None,
                user_id: None,
                username: None,
            };
        }
    }
    if is_uuid(t) {
        return Target {
            kind: TargetKind::Job,
            place_id: None,
            job_id: Some(t.to_string()),
            access_code: None,
            user_id: None,
            username: None,
        };
    }

    // URL вида roblox://... или https://www.roblox.com/games/...
    let candidate = if let Some(rest) = t.strip_prefix("roblox://") {
        format!("https://{rest}")
    } else {
        t.to_string()
    };
    let parsed = match url_parse(&candidate) {
        Some(p) => p,
        None => return Target::home(),
    };
    let (path, query) = parsed;

    let place_id = find_place_in_path(&path).or_else(|| {
        query
            .get("placeId")
            .and_then(|v| v.parse::<u32>().ok())
    });
    let access = query
        .get("privateServerLinkCode")
        .or_else(|| query.get("linkCode"))
        .or_else(|| query.get("accessCode"))
        .cloned();
    let job = query
        .get("gameInstanceId")
        .or_else(|| query.get("jobId"))
        .cloned();
    let uid = query.get("userId").and_then(|v| v.parse::<u32>().ok());

    if let (Some(code), Some(pid)) = (&access, place_id) {
        return Target {
            kind: TargetKind::Private,
            place_id: Some(pid),
            job_id: None,
            access_code: Some(code.clone()),
            user_id: None,
            username: None,
        };
    }
    if let (Some(j), Some(pid)) = (&job, place_id) {
        return Target {
            kind: TargetKind::Job,
            place_id: Some(pid),
            job_id: Some(j.clone()),
            access_code: None,
            user_id: None,
            username: None,
        };
    }
    if let Some(u) = uid {
        return Target {
            kind: TargetKind::Follow,
            place_id: None,
            job_id: None,
            access_code: None,
            user_id: Some(u),
            username: None,
        };
    }
    if let Some(pid) = place_id {
        return Target {
            kind: TargetKind::Place,
            place_id: Some(pid),
            job_id: None,
            access_code: None,
            user_id: None,
            username: None,
        };
    }
    // Не распознали — ищем число внутри текста.
    if let Some(num) = find_long_number(t) {
        return Target {
            kind: TargetKind::Place,
            place_id: Some(num),
            job_id: None,
            access_code: None,
            user_id: None,
            username: None,
        };
    }
    Target::home()
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.chars()
            .enumerate()
            .all(|(i, c)| c.is_ascii_hexdigit() || (c == '-' && (i == 8 || i == 13 || i == 18 || i == 23)))
}

fn find_place_in_path(path: &str) -> Option<u32> {
    let marker = "/games/";
    let start = path.find(marker)? + marker.len();
    let rest = &path[start..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

fn find_long_number(text: &str) -> Option<u32> {
    let mut current = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            current.push(c);
        } else {
            if current.len() >= 5 {
                if let Ok(n) = current.parse::<u32>() {
                    return Some(n);
                }
            }
            current.clear();
        }
    }
    if current.len() >= 5 {
        current.parse::<u32>().ok()
    } else {
        None
    }
}

/// Минимальный разбор URL: (path, query-map). Без внешних зависимостей.
fn url_parse(url: &str) -> Option<(String, std::collections::HashMap<String, String>)> {
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let (host_path, query_str) = match after_scheme.split_once('?') {
        Some((a, b)) => (a, b),
        None => (after_scheme, ""),
    };
    let path = match host_path.find('/') {
        Some(i) => host_path[i..].to_string(),
        None => "/".to_string(),
    };
    let mut query = std::collections::HashMap::new();
    for pair in query_str.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((a, b)) => (a, b),
            None => (pair, ""),
        };
        query.insert(
            percent_decode(k),
            percent_decode(v),
        );
    }
    Some((path, query))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(n) = u8::from_str_radix(hex, 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_home() {
        assert_eq!(parse_target("").kind, TargetKind::Home);
    }

    #[test]
    fn place_id() {
        let t = parse_target("1818");
        assert_eq!(t.kind, TargetKind::Place);
        assert_eq!(t.place_id, Some(1818));
    }

    #[test]
    fn game_url() {
        let t = parse_target("https://www.roblox.com/games/920587237/Bloxburg");
        assert_eq!(t.place_id, Some(920587237));
    }

    #[test]
    fn private_server_url() {
        let t = parse_target("https://www.roblox.com/games/1818/X?privateServerLinkCode=abc123");
        assert_eq!(t.kind, TargetKind::Private);
        assert_eq!(t.access_code.as_deref(), Some("abc123"));
    }

    #[test]
    fn job_url() {
        let t = parse_target("https://www.roblox.com/games/1818/X?gameInstanceId=11111111-2222-3333-4444-555555555555");
        assert_eq!(t.kind, TargetKind::Job);
    }

    #[test]
    fn roblox_protocol_link() {
        let t = parse_target("roblox://experiences/start?placeId=1818");
        assert_eq!(t.place_id, Some(1818));
    }

    #[test]
    fn follow_username() {
        let t = parse_target("@builderman");
        assert_eq!(t.kind, TargetKind::Follow);
        assert_eq!(t.username.as_deref(), Some("builderman"));
    }
}

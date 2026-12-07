//! Получение одноразового auth-ticket по .ROBLOSECURITY-куке.
//!
//! Поток:
//!   1) POST /v1/authentication-ticket/ с кукой -> обычно 403 + x-csrf-token
//!   2) повторный POST с X-CSRF-TOKEN и RBXAuthenticationNegotiation: 1
//!      -> заголовок rbx-authentication-ticket

use crate::core::roblox_api::{self, USER_AGENT};

const URL: &str = "https://auth.roblox.com/v1/authentication-ticket/";
const AUTHENTICATED_URL: &str = "https://users.roblox.com/v1/users/authenticated";

type Headers = Vec<(String, String)>;

fn post(cookie: &str, csrf: Option<&str>) -> Result<(u16, Headers, String), String> {
    let agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(20)))
            .build(),
    );
    let mut req = agent
        .post(URL)
        .header("User-Agent", USER_AGENT)
        .header("Cookie", format!(".ROBLOSECURITY={cookie}"))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        // Roblox's ticket endpoint rejects requests whose referrer is absent
        // or outside Roblox (UrlReferrer validation).
        .header("Origin", "https://www.roblox.com")
        .header("Referer", "https://www.roblox.com/");
    if let Some(token) = csrf {
        req = req
            .header("X-CSRF-TOKEN", token)
            .header("RBXAuthenticationNegotiation", "1");
    }
    let mut resp = req.send("{}").map_err(|e| format!("Сеть: {e}"))?;
    let status = resp.status().as_u16();
    let headers: Headers = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    let body = resp
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("Не удалось прочитать ответ Roblox: {e}"))?;
    Ok((status, headers, String::from_utf8_lossy(&body).into_owned()))
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Извлекает короткое описание ошибки API, не включая заголовки запроса и cookie.
fn response_detail(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let message = value
        .get("errors")?
        .as_array()?
        .first()?
        .get("message")?
        .as_str()?
        .trim();
    if message.is_empty() {
        return None;
    }
    Some(message.chars().take(180).collect())
}

/// 401/403 на auth-ticket не всегда означают протухшую cookie. Проверяем её
/// отдельно на официальном endpoint'е и сообщаем точный этап отказа.
fn explain_ticket_rejection(cookie: &str, status: u16, body: &str) -> String {
    let detail = response_detail(body)
        .map(|message| format!(" Ответ ticket API: {message}."))
        .unwrap_or_default();
    match roblox_api::http_get(AUTHENTICATED_URL, Some(cookie)) {
        Some((200, _, _)) => format!(
            "Roblox принял сессию аккаунта, но отклонил выдачу auth-ticket (HTTP {status}).{detail} Cookie не помечена как истёкшая."
        ),
        Some((check_status, _, _)) if check_status == 401 || check_status == 403 => format!(
            "Roblox отклонил сессию при проверке аккаунта (HTTP {check_status}). Cookie недействительна, отозвана или скопирована не полностью."
        ),
        Some((check_status, _, _)) => format!(
            "Auth-ticket отклонён (HTTP {status}), а проверить сессию не удалось: endpoint аккаунта вернул HTTP {check_status}.{detail}"
        ),
        None => format!(
            "Auth-ticket отклонён (HTTP {status}), но проверить сессию сейчас не удалось из-за ошибки сети.{detail}"
        ),
    }
}

pub fn get_auth_ticket(cookie: &str) -> Result<String, String> {
    if cookie.trim().is_empty() {
        return Err("Пустая кука".to_string());
    }

    let (status, headers, body) = post(cookie, None)?;
    if let Some(ticket) = header(&headers, "rbx-authentication-ticket") {
        return Ok(ticket.to_string());
    }

    let csrf = header(&headers, "x-csrf-token").map(str::to_string);
    if (status == 401 || status == 403) && csrf.is_some() {
        let (retry_status, retry_headers, retry_body) = post(cookie, csrf.as_deref())?;
        if let Some(ticket) = header(&retry_headers, "rbx-authentication-ticket") {
            return Ok(ticket.to_string());
        }
        if retry_status == 401 || retry_status == 403 {
            return Err(explain_ticket_rejection(cookie, retry_status, &retry_body));
        }
        let detail = response_detail(&retry_body)
            .map(|message| format!(": {message}"))
            .unwrap_or_default();
        return Err(format!("Roblox вернул HTTP {retry_status} при получении тикета{detail}"));
    }

    if status == 401 || status == 403 {
        return Err(explain_ticket_rejection(cookie, status, &body));
    }
    let detail = response_detail(&body)
        .map(|message| format!(": {message}"))
        .unwrap_or_default();
    Err(format!("Roblox вернул HTTP {status} при получении тикета{detail}"))
}

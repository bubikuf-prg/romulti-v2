//! Получение одноразового auth-ticket по .ROBLOSECURITY-куке.
//!
//! Поток (публичный, как в браузере):
//!   1) POST /v1/authentication-ticket/ с кукой -> 403 + заголовок x-csrf-token
//!   2) повторный POST с X-CSRF-TOKEN и RBXAuthenticationNegotiation: 1
//!      -> заголовок rbx-authentication-ticket
//! Тикет живёт минуты и передаётся в roblox-player: URI (gameinfo:...).

use crate::core::roblox_api::USER_AGENT;

const URL: &str = "https://auth.roblox.com/v1/authentication-ticket/";

fn post(cookie: &str, csrf: Option<&str>) -> Result<(u16, Vec<(String, String)>), String> {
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
        // Roblox rejects an empty/octet-stream request body with HTTP 415.
        // The ticket endpoint expects a JSON request, even though no fields are needed.
        .header("Content-Type", "application/json");
    if let Some(token) = csrf {
        req = req
            .header("X-CSRF-TOKEN", token)
            .header("RBXAuthenticationNegotiation", "1");
    }
    let resp = req.send("{}").map_err(|e| format!("Сеть: {e}"))?;
    let status = resp.status().as_u16();
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    Ok((status, headers))
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

pub fn get_auth_ticket(cookie: &str) -> Result<String, String> {
    if cookie.is_empty() {
        return Err("Пустая кука".to_string());
    }
    let (status, headers) = post(cookie, None)?;
    if status == 200 {
        if let Some(ticket) = header(&headers, "rbx-authentication-ticket") {
            return Ok(ticket.to_string());
        }
    }
    let csrf = header(&headers, "x-csrf-token").map(|s| s.to_string());
    if (status == 401 || status == 403) && csrf.is_some() {
        let (status2, headers2) = post(cookie, csrf.as_deref())?;
        if let Some(ticket) = header(&headers2, "rbx-authentication-ticket") {
            return Ok(ticket.to_string());
        }
        if status2 == 401 || status2 == 403 {
            return Err("Кука недействительна или истекла (401/403)".to_string());
        }
        return Err(format!("Roblox вернул {status2} при получении тикета"));
    }
    if status == 401 || status == 403 {
        return Err("Кука недействительна или истекла (401/403)".to_string());
    }
    Err(format!("Roblox вернул {status} при получении тикета"))
}

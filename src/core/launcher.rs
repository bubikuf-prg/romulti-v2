//! Запуск RobloxPlayerBeta.exe с auth-ticket и целью (домой / игра / сервер).
//!
//! URI формата roblox-player:1+launchmode:play+gameinfo:<ticket>+placelauncherurl:<url>
//! — именно так RobloxPlayerLauncher передаёт запуск клиенту после 2024 года.
//! Если exe не найден, откатываемся на зарегистрированный протокол roblox-player:
//! через ShellExecute (сработает и с Bloxstrap/Fishstrap как обработчиком).

use std::process::Command;

use crate::core::auth::get_auth_ticket;
use crate::core::paths;
use crate::core::roblox_api::{get_presence, resolve_username, Target, TargetKind};

pub struct LaunchOutcome {
    pub ok: bool,
    pub pid: Option<u32>,
    pub error: Option<String>,
    /// exe | protocol
    pub method: String,
}

impl LaunchOutcome {
    fn fail(error: String) -> Self {
        LaunchOutcome {
            ok: false,
            pid: None,
            error: Some(error),
            method: String::new(),
        }
    }
}

/// URL PlaceLauncher.ashx для нужного типа цели.
pub fn build_place_launcher_url(target: &Target) -> String {
    let base = "https://assetgame.roblox.com/game/PlaceLauncher.ashx?request=RequestGame";
    if target.kind == TargetKind::Home {
        return String::new();
    }
    let mut url = format!("{base}&placeId={}&isPlaySolo=false", target.place_id.unwrap_or(0));
    if target.kind == TargetKind::Job {
        if let Some(job) = &target.job_id {
            url.push_str(&format!("&gameInstanceId={job}"));
        }
    }
    if target.kind == TargetKind::Private {
        if let Some(code) = &target.access_code {
            url.push_str(&format!("&accessCode={}", percent_encode(code)));
        }
    }
    url
}

pub fn build_launch_uri(ticket: &str, target: &Target) -> String {
    if target.kind == TargetKind::Home {
        return format!(
            "roblox-player:1+launchmode:app+gameinfo:{ticket}+robloxLocale:en_us+gameLocale:en_us+LaunchExp:InApp"
        );
    }
    let launcher_url = build_place_launcher_url(target);
    let encoded = percent_encode(&launcher_url);
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+placelauncherurl:{encoded}+robloxLocale:en_us+gameLocale:en_us+LaunchExp:InApp"
    )
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// «Следовать за игроком»: по presence узнаём его placeId+jobId и идём туда.
fn resolve_follow(cookie: &str, target: &Target) -> Target {
    let user_id = match target.user_id {
        Some(id) => Some(id),
        None => target
            .username
            .as_deref()
            .and_then(resolve_username),
    };
    let Some(uid) = user_id else {
        return Target::home();
    };
    for p in get_presence(cookie, &[uid]) {
        if p.user_id == uid {
            if let (Some(place), Some(job)) = (p.place_id, p.job_id) {
                return Target {
                    kind: TargetKind::Job,
                    place_id: Some(place),
                    job_id: Some(job),
                    access_code: None,
                    user_id: None,
                    username: None,
                };
            }
            if let Some(place) = p.place_id {
                return Target {
                    kind: TargetKind::Place,
                    place_id: Some(place),
                    job_id: None,
                    access_code: None,
                    user_id: None,
                    username: None,
                };
            }
        }
    }
    Target::home()
}

/// Полный цикл: тикет -> URI -> процесс.
pub fn launch(cookie: &str, target: &Target, player_exe: &str) -> LaunchOutcome {
    let target = if target.kind == TargetKind::Follow {
        resolve_follow(cookie, target)
    } else {
        target.clone()
    };
    let ticket = match get_auth_ticket(cookie) {
        Ok(t) => t,
        Err(e) => return LaunchOutcome::fail(e),
    };
    let uri = build_launch_uri(&ticket, &target);

    if let Some(exe) = paths::find_player_exe(player_exe) {
        match Command::new(&exe)
            .arg(&uri)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(child) => {
                return LaunchOutcome {
                    ok: true,
                    pid: Some(child.id()),
                    error: None,
                    method: "exe".to_string(),
                };
            }
            Err(e) => {
                return LaunchOutcome::fail(format!("Не удалось запустить {}: {e}", exe.display()));
            }
        }
    }

    // Запасной путь: системный обработчик протокола roblox-player:.
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::core::PCWSTR;

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }
        let op = wide("open");
        let file = wide(&uri);
        let result = unsafe {
            ShellExecuteW(
                HWND::default(),
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD(1), // SW_SHOWNORMAL
            )
        };
        if result.0 as usize > 32 {
            return LaunchOutcome {
                ok: true,
                pid: None,
                error: None,
                method: "protocol".to_string(),
            };
        }
        LaunchOutcome::fail(format!(
            "RobloxPlayerBeta.exe не найден, протокол не сработал (ShellExecute={:?})",
            result.0
        ))
    }
    #[cfg(not(windows))]
    {
        LaunchOutcome::fail("RobloxPlayerBeta.exe не найден (не Windows)".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(kind: TargetKind, place: Option<u32>) -> Target {
        Target {
            kind,
            place_id: place,
            job_id: None,
            access_code: None,
            user_id: None,
            username: None,
        }
    }

    #[test]
    fn home_uri() {
        let uri = build_launch_uri("TICKET", &target(TargetKind::Home, None));
        assert!(uri.contains("launchmode:app"));
        assert!(uri.contains("gameinfo:TICKET"));
    }

    #[test]
    fn place_uri() {
        let uri = build_launch_uri("TICKET", &target(TargetKind::Place, Some(1818)));
        assert!(uri.contains("launchmode:play"));
        assert!(uri.contains("placeId%3D1818"));
    }

    #[test]
    fn job_uri() {
        let mut t = target(TargetKind::Job, Some(1));
        t.job_id = Some("J".to_string());
        let uri = build_launch_uri("T", &t);
        assert!(uri.contains("gameInstanceId"));
    }

    #[test]
    fn private_uri() {
        let mut t = target(TargetKind::Private, Some(1));
        t.access_code = Some("CODE".to_string());
        let uri = build_launch_uri("T", &t);
        assert!(uri.contains("accessCode"));
    }
}

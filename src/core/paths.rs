//! Пути к данным приложения и поиск RobloxPlayerBeta.exe.

use std::path::PathBuf;

/// %LOCALAPPDATA% на Windows.
pub fn data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("RoMulti");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn vault_path() -> PathBuf {
    data_dir().join("accounts.dat")
}

pub fn vault_backup_path() -> PathBuf {
    data_dir().join("accounts.dat.bak")
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn log_path() -> PathBuf {
    data_dir().join("romulti.log")
}

/// Папки, в которых могут лежать версии Roblox Player (офиц. + бутстрапперы).
fn player_search_bases() -> Vec<PathBuf> {
    let lad = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let mut bases = vec![
        lad.join("Roblox"),
        lad.join("Bloxstrap"),
        lad.join("Fishstrap"),
        lad.join("Voidstrap"),
        lad.join("Froststrap"),
    ];
    if let Some(pf) = std::env::var_os("ProgramFiles(x86)").or_else(|| std::env::var_os("ProgramFiles")) {
        bases.push(PathBuf::from(pf).join("Roblox"));
    }
    bases
}

/// Найти RobloxPlayerBeta.exe. `custom` — путь из настроек (если задан и существует).
pub fn find_player_exe(custom: &str) -> Option<PathBuf> {
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for base in player_search_bases() {
        let versions = base.join("Versions");
        if let Ok(entries) = std::fs::read_dir(&versions) {
            for entry in entries.flatten() {
                let exe = entry.path().join("RobloxPlayerBeta.exe");
                if exe.is_file() {
                    candidates.push(exe);
                }
            }
        }
    }
    // Самая свежая версия — по времени изменения файла.
    candidates.sort_by_key(|p| {
        std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    });
    candidates.into_iter().last()
}

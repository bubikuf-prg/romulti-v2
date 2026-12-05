//! Общие ClientSettings Roblox (FPS-cap и графика) — пишутся перед запуском.
//!
//! Ограничение Roblox: ClientSettings общие на все клиенты (не на аккаунт),
//! поэтому настройки применяются ко всем запущенным клиентам сразу.
//! Неизвестные ключи Roblox просто игнорирует, так что файл безопасен.

use std::path::PathBuf;

use crate::core::logger::info;

fn graphics_quality(graphics: &str) -> Option<i32> {
    match graphics {
        "low" => Some(1),
        "medium" => Some(5),
        "high" => Some(8),
        "ultra" => Some(10),
        _ => None,
    }
}

/// Записать ClientAppSettings.json. Возвращает путь или None.
pub fn apply_client_settings(fps_cap: i32, graphics: &str) -> Option<PathBuf> {
    let mut map = serde_json::Map::new();
    if fps_cap > 0 {
        map.insert(
            "DFIntTaskSchedulerTargetFps".to_string(),
            serde_json::json!(fps_cap),
        );
    }
    if let Some(q) = graphics_quality(graphics) {
        map.insert("GraphicsMode".to_string(), serde_json::json!(1));
        map.insert("GraphicsQuality".to_string(), serde_json::json!(q));
    }
    if map.is_empty() {
        return None;
    }
    let lad = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let folder = lad.join("Roblox").join("ClientSettings");
    let _ = std::fs::create_dir_all(&folder);
    let path = folder.join("ClientAppSettings.json");
    let json = serde_json::to_string_pretty(&serde_json::Value::Object(map)).ok()?;
    std::fs::write(&path, json).ok()?;
    info(&format!(
        "ClientSettings применены: FPS={}, графика={graphics}",
        if fps_cap > 0 {
            fps_cap.to_string()
        } else {
            "∞".to_string()
        }
    ));
    Some(path)
}

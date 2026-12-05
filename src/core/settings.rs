//! Настройки приложения (открытый JSON, секретов здесь нет).

use serde::{Deserialize, Serialize};

use crate::core::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub multi_instance: bool,
    /// Пауза между запусками в батче (сек)
    pub launch_delay: f32,
    /// "" = авто-поиск RobloxPlayerBeta.exe
    pub player_exe: String,
    /// 0 = без ограничения
    pub fps_cap: i32,
    /// auto | low | medium | high | ultra
    pub graphics: String,
    pub anti_afk: bool,
    /// сек между «нажатиями пробела»
    pub anti_afk_interval: i32,
    pub sound: bool,
    /// dark | light | midnight
    pub theme: String,
    /// blue | purple | green | red | orange | pink
    pub accent: String,
    /// ru | en
    pub language: String,
    /// Последний ввод в поле «Запустить в»
    pub last_target: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            multi_instance: true,
            launch_delay: 3.0,
            player_exe: String::new(),
            fps_cap: 0,
            graphics: "auto".to_string(),
            anti_afk: false,
            anti_afk_interval: 300,
            sound: true,
            theme: "dark".to_string(),
            accent: "blue".to_string(),
            language: "ru".to_string(),
            last_target: String::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = paths::settings_path();
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(s) = serde_json::from_slice::<Settings>(&bytes) {
                return s;
            }
        }
        Settings::default()
    }

    pub fn save(&self) {
        let path = paths::settings_path();
        let tmp = path.with_extension("json.tmp");
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

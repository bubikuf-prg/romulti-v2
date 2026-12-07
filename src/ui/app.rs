//! Главное окно RoMulti: сайдбар, страницы (аккаунты / настройки / журнал),
//! карточки аккаунтов, модалки, фоновые задачи и анимации.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use egui::{Color32, Context, TextureHandle, Ui};

use crate::core::accounts::{relative_time, Account, AccountStore};
use crate::core::launcher::{self, LaunchOutcome};
use crate::core::logger;
use crate::core::multi_instance::{MutexHolder, MutexStatus};
use crate::core::processes::{self, ProcessTracker};
use crate::core::roblox_api;
use crate::core::settings::Settings;
use crate::core::sound::SoundEngine;
use crate::ui::i18n::{self, Lang};
use crate::ui::theme::{self, Accent, Theme, ThemeColors};
use crate::ui::widgets;

pub const VERSION: &str = "1.0.0";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Accounts,
    Settings,
    Log,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Running,
    Favorites,
}

enum Modal {
    None,
    Add {
        text: String,
        status: String,
        status_ok: bool,
        busy: bool,
        show_help: bool,
    },
    Edit {
        id: String,
        alias: String,
        note: String,
        group: String,
        favorite: bool,
    },
    ConfirmRemove {
        id: String,
    },
}

enum AppEvent {
    Validated {
        cookie: String,
        username: String,
        user_id: Option<u32>,
        display_name: String,
        error: Option<String>,
    },
    ValidationDone {
        added: usize,
        failed: usize,
    },
    LaunchDone {
        account_id: String,
        outcome: LaunchOutcome,
        target_label: String,
        place_id: Option<u32>,
        before: Vec<u32>,
    },
    DiscoveredPid {
        account_id: String,
        pid: Option<u32>,
    },
    Avatars {
        items: Vec<(u32, Vec<u8>)>,
    },
    Presence {
        items: Vec<roblox_api::Presence>,
    },
    Robux {
        items: Vec<(u32, i64)>,
    },
}

pub struct RomultiApp {
    store: AccountStore,
    settings: Settings,
    tracker: ProcessTracker,
    mutex: MutexHolder,
    sound: SoundEngine,
    tx: Sender<AppEvent>,
    rx: Receiver<AppEvent>,
    page: Page,
    page_changed_at: Instant,
    search: String,
    filter: Filter,
    selected: HashSet<String>,
    target_input: String,
    avatars: HashMap<u32, TextureHandle>,
    pending_avatars: Vec<(u32, Vec<u8>)>,
    presence: HashMap<u32, (Option<u32>, Option<String>)>,
    robux: HashMap<u32, i64>,
    launching: HashSet<String>,
    expired: HashSet<String>,
    batch_queue: VecDeque<String>,
    batch_next_at: Option<Instant>,
    modal: Modal,
    modal_opened_at: Instant,
    status_text: String,
    status_ok: bool,
    last_poll: Instant,
    last_presence: Instant,
    last_antiafk: Instant,
    last_settings_save: Instant,
    settings_dirty: bool,
    log_lines: Vec<String>,
    colors: ThemeColors,
    started_at: Instant,
}

impl RomultiApp {
    pub fn new() -> Self {
        let store = AccountStore::load();
        let settings = Settings::load();
        let (tx, rx) = channel::<AppEvent>();
        let mut mutex = MutexHolder::new();
        if settings.multi_instance {
            mutex.enable();
        }
        let status_text = match &store.load_error {
            Some(e) => format!("{}: {e}", i18n::tr(Lang::from_str(&settings.language), "load_error")),
            None => i18n::tr(Lang::from_str(&settings.language), "ready").to_string(),
        };
        let target_input = settings.last_target.clone();
        let mut app = RomultiApp {
            store,
            settings,
            tracker: ProcessTracker::new(),
            mutex,
            sound: SoundEngine::new(),
            tx,
            rx,
            page: Page::Accounts,
            page_changed_at: Instant::now(),
            search: String::new(),
            filter: Filter::All,
            selected: HashSet::new(),
            target_input,
            avatars: HashMap::new(),
            pending_avatars: Vec::new(),
            presence: HashMap::new(),
            robux: HashMap::new(),
            launching: HashSet::new(),
            expired: HashSet::new(),
            batch_queue: VecDeque::new(),
            batch_next_at: None,
            modal: Modal::None,
            modal_opened_at: Instant::now(),
            status_text,
            status_ok: true,
            last_poll: Instant::now(),
            last_presence: Instant::now(),
            last_antiafk: Instant::now(),
            last_settings_save: Instant::now(),
            settings_dirty: false,
            log_lines: logger::recent(),
            colors: ThemeColors {
                accent: Color32::WHITE,
                card_bg: Color32::BLACK,
                card_border: Color32::GRAY,
                sidebar_bg: Color32::BLACK,
                text: Color32::WHITE,
                muted: Color32::GRAY,
                success: Color32::GREEN,
                warning: Color32::YELLOW,
                danger: Color32::RED,
                track: Color32::GRAY,
            },
            started_at: Instant::now(),
        };
        app.sound.enabled = app.settings.sound;
        app.spawn_refresh();
        app
    }

    fn lang(&self) -> Lang {
        Lang::from_str(&self.settings.language)
    }

    fn t(&self, key: &str) -> &'static str {
        i18n::tr(self.lang(), key)
    }

    fn set_status(&mut self, text: String, ok: bool) {
        self.status_text = text;
        self.status_ok = ok;
    }

    fn open_modal(&mut self, modal: Modal) {
        self.modal = modal;
        self.modal_opened_at = Instant::now();
    }

    // ------------------------------------------------------- фоновые задачи

    fn spawn_validation(&mut self, lines: Vec<(String, String)>) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut added = 0usize;
            let mut failed = 0usize;
            for (hint, cookie) in lines {
                match roblox_api::validate_cookie(&cookie) {
                    Some(info) => {
                        added += 1;
                        let _ = tx.send(AppEvent::Validated {
                            cookie,
                            username: info.username,
                            user_id: Some(info.user_id),
                            display_name: info.display_name,
                            error: None,
                        });
                    }
                    None => {
                        failed += 1;
                        let _ = tx.send(AppEvent::Validated {
                            cookie,
                            username: hint,
                            user_id: None,
                            display_name: String::new(),
                            error: Some("invalid".to_string()),
                        });
                    }
                }
            }
            let _ = tx.send(AppEvent::ValidationDone { added, failed });
        });
    }

    fn spawn_refresh(&mut self) {
        let accounts: Vec<(String, u32)> = self
            .store
            .accounts
            .iter()
            .filter_map(|a| a.user_id.map(|u| (a.cookie.clone(), u)))
            .collect();
        if accounts.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let ids: Vec<u32> = accounts.iter().map(|(_, u)| *u).collect();
            let pres = roblox_api::get_presence(&accounts[0].0, &ids);
            let _ = tx.send(AppEvent::Presence { items: pres });
            let mut robux = Vec::new();
            for (cookie, uid) in &accounts {
                if let Some(r) = roblox_api::get_robux(cookie, *uid) {
                    robux.push((*uid, r));
                }
            }
            let _ = tx.send(AppEvent::Robux { items: robux });
            let avatars = roblox_api::get_headshots(&ids);
            let _ = tx.send(AppEvent::Avatars { items: avatars });
        });
    }

    fn spawn_discover(&mut self, account_id: String, before: Vec<u32>) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let pid = processes::discover_new_pid(&before, 20);
            let _ = tx.send(AppEvent::DiscoveredPid { account_id, pid });
        });
    }

    // ------------------------------------------------------------- действия

    fn launch_account(&mut self, account_id: &str) {
        let Some(acc) = self.store.get(account_id).cloned() else {
            return;
        };
        if self.tracker.account_pid(account_id).is_some() || self.launching.contains(account_id) {
            return;
        }
        if acc.cookie.is_empty() {
            self.set_status(
                format!("{}: {}", acc.title(), self.t("status_expired")),
                false,
            );
            self.sound.error();
            return;
        }
        if processes::list_roblox_pids().is_empty() && paths_exe_missing(&self.settings.player_exe) {
            self.set_status(self.t("no_roblox").to_string(), false);
            self.sound.error();
            return;
        }
        let target = roblox_api::parse_target(&self.target_input);
        self.settings.last_target = self.target_input.clone();
        self.settings_dirty = true;
        self.launching.insert(account_id.to_string());
        let tx = self.tx.clone();
        let cookie = acc.cookie.clone();
        let player_exe = self.settings.player_exe.clone();
        let before = processes::list_roblox_pids();
        let label = target.label();
        let place_id = target.place_id;
        let id = account_id.to_string();
        let label_for_log = label.clone();
        std::thread::spawn(move || {
            let outcome = launcher::launch(&cookie, &target, &player_exe);
            let _ = tx.send(AppEvent::LaunchDone {
                account_id: id,
                outcome,
                target_label: label,
                place_id,
                before,
            });
        });
        self.sound.launch();
        logger::info(&format!("Запуск {} -> {}", acc.title(), label_for_log));
    }

    fn launch_selected(&mut self) {
        let ids: Vec<String> = self
            .selected
            .iter()
            .filter(|id| {
                self.tracker.account_pid(id).is_none() && !self.launching.contains(*id)
            })
            .cloned()
            .collect();
        if ids.is_empty() {
            self.set_status(self.t("no_selected").to_string(), false);
            return;
        }
        self.batch_queue = ids.into_iter().collect();
        self.batch_next_at = Some(Instant::now());
    }

    fn close_account(&mut self, account_id: &str) {
        if self.tracker.close_account(account_id) {
            self.sound.click();
            logger::info("Клиент закрыт");
        }
    }

    fn close_all(&mut self) {
        let n = self.tracker.close_all();
        self.set_status(format!("{}: {n}", self.t("closed_ok")), true);
        self.sound.click();
    }

    fn arrange(&mut self) {
        let pids = self.tracker.tracked_pids();
        let n = processes::arrange_windows(&pids, 2);
        self.set_status(format!("{}: {n}", self.t("arranged_ok")), true);
        self.sound.click();
    }

    // ------------------------------------------------------------ события

    fn handle_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Validated {
                cookie,
                username,
                user_id,
                display_name,
                error,
            } => {
                if let Some(err) = error {
                    let _ = err;
                    if let Modal::Add { status, status_ok, .. } = &mut self.modal {
                        *status = format!("✗ {username}");
                        *status_ok = false;
                    }
                    return;
                }
                let uid = user_id.unwrap_or(0);
                if let Some(existing) = self
                    .store
                    .accounts
                    .iter()
                    .find(|a| a.user_id == Some(uid))
                    .map(|a| a.id.clone())
                {
                    if let Some(acc) = self.store.get_mut(&existing) {
                        acc.cookie = cookie;
                        acc.username = username.clone();
                        acc.display_name = display_name.clone();
                    }
                    self.store.save();
                    self.expired.remove(&existing);
                    self.set_status(
                        format!("{}: {username}", self.t("updated_ok")),
                        true,
                    );
                } else {
                    let mut acc = Account::new(cookie);
                    acc.user_id = Some(uid);
                    acc.username = username.clone();
                    acc.display_name = display_name.clone();
                    let id = acc.id.clone();
                    self.store.add(acc);
                    self.expired.remove(&id);
                    self.set_status(format!("{}: {username}", self.t("added_ok")), true);
                }
                if let Modal::Add { status, status_ok, .. } = &mut self.modal {
                    *status = format!("✓ {username}");
                    *status_ok = true;
                }
                self.spawn_refresh();
            }
            AppEvent::ValidationDone { added, failed } => {
                let added_ok = self.t("added_ok").to_string();
                let added_fail = self.t("added_fail").to_string();
                if let Modal::Add { busy, status, status_ok, .. } = &mut self.modal {
                    *busy = false;
                    *status = format!("{added_ok}: {added} · {added_fail}: {failed}");
                    *status_ok = failed == 0;
                }
                if added > 0 {
                    self.sound.success();
                } else if failed > 0 {
                    self.sound.error();
                }
            }
            AppEvent::LaunchDone {
                account_id,
                outcome,
                target_label,
                place_id,
                before,
            } => {
                self.launching.remove(&account_id);
                let title = self
                    .store
                    .get(&account_id)
                    .map(|a| a.title().to_string())
                    .unwrap_or_default();
                if outcome.ok {
                    match outcome.pid {
                        Some(pid) => self.tracker.track(Some(pid), &account_id),
                        None => self.spawn_discover(account_id.clone(), before),
                    }
                    if let Some(acc) = self.store.get_mut(&account_id) {
                        acc.last_launched = Some(crate::core::accounts::now_secs());
                        if place_id.is_some() {
                            acc.last_place_id = place_id;
                        }
                    }
                    self.store.save();
                    self.expired.remove(&account_id);
                    self.set_status(
                        format!("{}: {} {}", self.t("launch_ok"), title, target_label),
                        true,
                    );
                    self.sound.success();
                    logger::info(&format!("Запущено: {title} -> {target_label}"));
                } else {
                    let err = outcome.error.unwrap_or_else(|| "unknown".to_string());
                    if err.contains("Кука") || err.contains("401") || err.contains("403") {
                        self.expired.insert(account_id.clone());
                    }
                    self.set_status(format!("{}: {title}: {err}", self.t("launch_fail")), false);
                    self.sound.error();
                    logger::error(&format!("Не удалось запустить {title}: {err}"));
                }
            }
            AppEvent::DiscoveredPid { account_id, pid } => {
                if let Some(pid) = pid {
                    self.tracker.track(Some(pid), &account_id);
                }
            }
            AppEvent::Avatars { items } => {
                // Декодирование в текстуры — в update (нужен ctx).
                for (uid, bytes) in items {
                    if !self.avatars.contains_key(&uid) {
                        self.pending_avatars.push((uid, bytes));
                    }
                }
            }
            AppEvent::Presence { items } => {
                for p in items {
                    self.presence.insert(p.user_id, (p.place_id, p.job_id));
                }
            }
            AppEvent::Robux { items } => {
                for (uid, r) in items {
                    self.robux.insert(uid, r);
                }
            }
        }
    }

    // --------------------------------------------------------------- update

}

impl eframe::App for RomultiApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let theme = Theme::from_str(&self.settings.theme);
        let accent = Accent::from_str(&self.settings.accent);
        self.colors = theme::apply(ctx, theme, accent);
        self.sound.enabled = self.settings.sound;

        // События из фоновых потоков.
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ev);
        }
        // Отложенные аватары -> текстуры (нужен ctx).
        let pending = std::mem::take(&mut self.pending_avatars);
        for (uid, bytes) in pending {
            if self.avatars.contains_key(&uid) {
                continue;
            }
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                let tex = ctx.load_texture(
                    format!("avatar-{uid}"),
                    color,
                    egui::TextureOptions::default(),
                );
                self.avatars.insert(uid, tex);
            }
        }

        let now = Instant::now();
        if now.duration_since(self.last_poll) >= Duration::from_secs(2) {
            self.tracker.poll();
            self.log_lines = logger::recent();
            self.last_poll = now;
        }
        if now.duration_since(self.last_presence) >= Duration::from_secs(30) {
            self.spawn_refresh();
            self.last_presence = now;
        }
        // Батч-запуск с задержкой.
        if let Some(next) = self.batch_next_at {
            if now >= next {
                if let Some(id) = self.batch_queue.pop_front() {
                    self.launch_account(&id);
                    self.batch_next_at = Some(
                        now + Duration::from_secs_f32(self.settings.launch_delay.max(0.0)),
                    );
                } else {
                    self.batch_next_at = None;
                }
            }
        }
        // Anti-AFK.
        if self.settings.anti_afk
            && now.duration_since(self.last_antiafk)
                >= Duration::from_secs(self.settings.anti_afk_interval.max(30) as u64)
        {
            self.last_antiafk = now;
            for pid in self.tracker.tracked_pids() {
                if let Some(hwnd) = processes::find_window_for_pid(pid) {
                    processes::send_space_to_window(hwnd);
                }
            }
        }
        // Отложенная запись настроек.
        if self.settings_dirty
            && now.duration_since(self.last_settings_save) >= Duration::from_secs(2)
        {
            self.settings.save();
            self.settings_dirty = false;
            self.last_settings_save = now;
        }

        ctx.request_repaint_after(Duration::from_millis(250));

        self.draw_sidebar(ctx);
        self.draw_statusbar(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            self.draw_topbar(ui);
            ui.separator();
            // Анимация перехода страниц: лёгкий подъём.
            let t = (now.duration_since(self.page_changed_at).as_secs_f32() / 0.25).clamp(0.0, 1.0);
            let ease = t * t * (3.0 - 2.0 * t);
            ui.add_space((1.0 - ease) * 14.0);
            match self.page {
                Page::Accounts => self.draw_accounts(ui),
                Page::Settings => self.draw_settings(ui),
                Page::Log => self.draw_log(ui),
            }
        });
        self.draw_modal(ctx);
    }

    // -------------------------------------------------------------- сайдбар

}

impl RomultiApp {
    fn draw_sidebar(&mut self, ctx: &Context) {
        let colors = self.colors;
        egui::SidePanel::left("sidebar")
            .exact_width(226.0)
            .frame(egui::Frame::NONE.fill(colors.sidebar_bg).inner_margin(egui::Margin {
                left: 16, right: 16, top: 18, bottom: 14,
            }))
            .show(ctx, |ui| {
                // Brand block: high-contrast mark, restrained wordmark, version tag.
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(42.0, 42.0), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, egui::CornerRadius::same(13), colors.accent);
                    painter.rect_filled(
                        egui::Rect::from_min_size(rect.min + egui::vec2(9.0, 8.0), egui::vec2(18.0, 18.0)),
                        egui::CornerRadius::same(5),
                        Color32::WHITE,
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(rect.min + egui::vec2(16.0, 16.0), egui::vec2(17.0, 17.0)),
                        egui::CornerRadius::same(5),
                        colors.accent,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("RoMulti").size(20.0).strong().color(colors.text));
                        ui.label(egui::RichText::new("ACCOUNT STUDIO").size(9.0).strong().color(colors.muted));
                    });
                });
                ui.add_space(34.0);
                ui.label(egui::RichText::new(if self.lang() == Lang::Ru { "РАБОЧЕЕ ПРОСТРАНСТВО" } else { "WORKSPACE" })
                    .size(9.0).strong().color(colors.muted));
                ui.add_space(10.0);

                let items = [
                    (Page::Accounts, "▦", self.t("nav_accounts")),
                    (Page::Settings, "◈", self.t("nav_settings")),
                    (Page::Log, "≡", self.t("nav_log")),
                ];
                for (page, icon, label) in items {
                    let active = self.page == page;
                    let fill = if active {
                        widgets::lerp_color(colors.sidebar_bg, colors.accent, 0.20)
                    } else {
                        colors.sidebar_bg
                    };
                    let tint = if active { colors.text } else { colors.muted };
                    let button = egui::Button::new(
                        egui::RichText::new(format!("{icon}     {label}"))
                            .size(14.0).color(tint).strong(),
                    )
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0, if active {
                        Color32::from_rgba_unmultiplied(colors.accent.r(), colors.accent.g(), colors.accent.b(), 70)
                    } else { colors.sidebar_bg }))
                    .corner_radius(egui::CornerRadius::same(11))
                    .min_size(egui::vec2(ui.available_width(), 44.0));
                    let response = ui.add(button);
                    if active {
                        let indicator = egui::Rect::from_min_size(
                            egui::pos2(response.rect.left() + 1.0, response.rect.top() + 11.0),
                            egui::vec2(3.0, response.rect.height() - 22.0),
                        );
                        ui.painter().rect_filled(indicator, egui::CornerRadius::same(2), colors.accent);
                    }
                    if response.clicked() && self.page != page {
                        self.page = page;
                        self.page_changed_at = Instant::now();
                        self.sound.click();
                    }
                    ui.add_space(5.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(egui::RichText::new(format!("v{VERSION}  ·  native edition"))
                        .size(10.0).color(colors.muted));
                    ui.add_space(12.0);
                    let (dot, text, detail) = match self.mutex.status {
                        MutexStatus::On => (colors.success, self.t("multi_on"), if self.lang() == Lang::Ru { "готово к запуску" } else { "ready to launch" }),
                        MutexStatus::Off => (colors.muted, self.t("multi_off"), if self.lang() == Lang::Ru { "один клиент" } else { "single client" }),
                        MutexStatus::Conflict => (colors.danger, self.t("multi_conflict"), if self.lang() == Lang::Ru { "проверьте процессы" } else { "check running clients" }),
                        MutexStatus::Unsupported => (colors.muted, self.t("multi_off"), if self.lang() == Lang::Ru { "только Windows" } else { "Windows only" }),
                    };
                    egui::Frame::NONE
                        .fill(colors.card_bg)
                        .stroke(egui::Stroke::new(1.0, colors.card_border))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                widgets::status_dot(ui, dot, 0.0);
                                ui.label(egui::RichText::new(self.t("multi_status_word")).size(10.0).color(colors.muted));
                            });
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(text).size(13.0).strong().color(colors.text));
                            ui.label(egui::RichText::new(detail).size(10.0).color(colors.muted));
                        });
                    ui.add_space(16.0);
                });
            });
    }

    // ------------------------------------------------------------ статусбар

    fn draw_statusbar(&mut self, ctx: &Context) {
        let colors = self.colors;
        let running = self.tracker.tracked_pids().len();
        let total = self.store.accounts.len();
        let status_text = self.status_text.clone();
        let status_ok = self.status_ok;
        egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {total} · {}: {running}",
                        self.t("accounts_word"),
                        self.t("running_word")
                    ))
                    .size(12.0)
                    .color(colors.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let c = if status_ok { colors.success } else { colors.danger };
                    ui.label(egui::RichText::new(status_text).size(12.0).color(c));
                });
            });
        });
    }

    // --------------------------------------------------------------- топбар

    fn draw_topbar(&mut self, ui: &mut Ui) {
        let colors = self.colors;
        let (title, subtitle) = match self.page {
            Page::Accounts => (
                self.t("accounts_title"),
                if self.lang() == Lang::Ru { "Все игровые сессии — в одном месте" } else { "All your game sessions, in one place" },
            ),
            Page::Settings => (
                self.t("settings_title"),
                if self.lang() == Lang::Ru { "Настрой приложение под себя" } else { "Make the app work your way" },
            ),
            Page::Log => (
                self.t("log_title"),
                if self.lang() == Lang::Ru { "События и диагностика приложения" } else { "App events and diagnostics" },
            ),
        };

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).size(26.0).strong().color(colors.text));
                ui.label(egui::RichText::new(subtitle).size(12.0).color(colors.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match self.page {
                    Page::Accounts => {
                        if widgets::primary_button(ui, self.t("add_account"), colors.accent, true) {
                            self.open_modal(Modal::Add {
                                text: String::new(), status: String::new(), status_ok: true,
                                busy: false, show_help: false,
                            });
                            self.sound.click();
                        }
                        if widgets::ghost_button(ui, self.t("arrange"), &colors, true) {
                            self.arrange();
                        }
                        if widgets::ghost_button(ui, self.t("close_all"), &colors, true) {
                            self.close_all();
                        }
                        if widgets::ghost_button(ui, self.t("launch_selected"), &colors, !self.selected.is_empty()) {
                            self.launch_selected();
                        }
                    }
                    Page::Log => {
                        if widgets::ghost_button(ui, self.t("clear_btn"), &colors, true) {
                            logger::clear();
                            self.log_lines.clear();
                            self.sound.click();
                        }
                    }
                    Page::Settings => {}
                }
            });
        });

        if self.page == Page::Accounts {
            let search_hint = self.t("search_hint").to_string();
            ui.add_space(16.0);
            egui::Frame::NONE
                .fill(colors.card_bg)
                .stroke(egui::Stroke::new(1.0, colors.card_border))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let filters = [
                            (Filter::All, self.t("filter_all")),
                            (Filter::Running, self.t("filter_running")),
                            (Filter::Favorites, self.t("filter_fav")),
                        ];
                        let selected = match self.filter {
                            Filter::All => 0,
                            Filter::Running => 1,
                            Filter::Favorites => 2,
                        };
                        let labels: Vec<&str> = filters.iter().map(|(_, label)| *label).collect();
                        if let Some(index) = widgets::segmented(ui, &labels, selected, &colors) {
                            self.filter = match index {
                                1 => Filter::Running,
                                2 => Filter::Favorites,
                                _ => Filter::All,
                            };
                            self.sound.click();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.search)
                                .hint_text(search_hint)
                                .desired_width(220.0));
                        });
                    });
                });
            ui.add_space(14.0);
        } else {
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
        }
    }

    // ------------------------------------------------------------- аккаунты

    fn filtered_accounts(&self) -> Vec<Account> {
        let q = self.search.to_lowercase();
        self.store
            .accounts
            .iter()
            .filter(|a| {
                let by_filter = match self.filter {
                    Filter::All => true,
                    Filter::Running => self.tracker.account_pid(&a.id).is_some(),
                    Filter::Favorites => a.favorite,
                };
                let by_search = q.is_empty()
                    || a.title().to_lowercase().contains(&q)
                    || a.username.to_lowercase().contains(&q);
                by_filter && by_search
            })
            .cloned()
            .collect()
    }

    fn draw_accounts(&mut self, ui: &mut Ui) {
        let colors = self.colors;
        let accounts = self.filtered_accounts();
        if accounts.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(
                    egui::RichText::new(self.t("empty_title"))
                        .size(20.0)
                        .strong()
                        .color(colors.text),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(self.t("empty_text"))
                        .size(13.0)
                        .color(colors.muted),
                );
                ui.add_space(14.0);
                if widgets::primary_button(ui, self.t("add_account"), colors.accent, true) {
                    self.open_modal(Modal::Add {
                        text: String::new(),
                        status: String::new(),
                        status_ok: true,
                        busy: false,
                        show_help: false,
                    });
                    self.sound.click();
                }
            });
            self.draw_launch_bar(ui);
            return;
        }

        let running_count = self.tracker.tracked_pids().len();
        let favorite_count = self.store.accounts.iter().filter(|account| account.favorite).count();
        let summary_labels = if self.lang() == Lang::Ru {
            ["АККАУНТОВ", "ЗАПУЩЕНО", "ИЗБРАННОЕ"]
        } else {
            ["ACCOUNTS", "RUNNING", "FAVORITES"]
        };
        let summary_values = [
            self.store.accounts.len().to_string(),
            running_count.to_string(),
            favorite_count.to_string(),
        ];
        let summary_colors = [colors.accent, colors.success, colors.warning];
        let tile_width = ((ui.available_width() - 24.0) / 3.0).max(150.0);
        ui.horizontal(|ui| {
            for index in 0..3 {
                egui::Frame::NONE
                    .fill(colors.card_bg)
                    .stroke(egui::Stroke::new(1.0, colors.card_border))
                    .corner_radius(egui::CornerRadius::same(13))
                    .inner_margin(egui::Margin::symmetric(15, 12))
                    .show(ui, |ui| {
                        ui.set_min_width(tile_width - 30.0);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&summary_values[index]).size(22.0).strong().color(colors.text));
                                ui.label(egui::RichText::new(summary_labels[index]).size(9.0).strong().color(colors.muted));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 28.0), egui::Sense::hover());
                                ui.painter().rect_filled(rect, egui::CornerRadius::same(4), summary_colors[index]);
                            });
                        });
                    });
                ui.add_space(8.0);
            }
        });
        ui.add_space(14.0);

        let card_w = 330.0;
        let gap = 12.0;
        let avail = ui.available_width();
        let cols = ((avail + gap) / (card_w + gap)).floor().max(1.0) as usize;
        let pulse = ((self.started_at.elapsed().as_secs_f32() * 2.0).sin() * 0.5 + 0.5) * 0.6;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for chunk in accounts.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        for acc in chunk {
                            self.draw_card(ui, acc, pulse);
                            ui.add_space(gap);
                        }
                    });
                    ui.add_space(gap);
                }
            });
        self.draw_launch_bar(ui);
    }

    fn draw_launch_bar(&mut self, ui: &mut Ui) {
        let colors = self.colors;
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(self.t("launch_into"))
                    .size(13.0)
                    .color(colors.muted),
            );
            let launch_hint = self.t("launch_hint").to_string();
            let edit = egui::TextEdit::singleline(&mut self.target_input)
                .hint_text(launch_hint)
                .desired_width(ui.available_width().max(200.0));
            ui.add(edit);
        });
    }

    fn draw_card(&mut self, ui: &mut Ui, acc: &Account, pulse: f32) {
        let colors = self.colors;
        let id = acc.id.clone();
        let running_pid = self.tracker.account_pid(&id);
        let is_running = running_pid.is_some();
        let is_launching = self.launching.contains(&id);
        let is_expired = self.expired.contains(&id);
        let is_selected = self.selected.contains(&id);
        let info = self.tracker.info(&id);
        let (ram, cpu) = match info {
            Some(i) => (i.ram_mb, i.cpu_percent),
            None => (0.0, 0.0),
        };


        let border = if is_selected {
            colors.accent
        } else {
            colors.card_border
        };
        let border_w = if is_selected { 1.5 } else { 1.0 };

        let mut do_launch = false;
        let mut do_close = false;
        let mut do_edit = false;
        let mut do_fav = false;
        let mut do_select = false;

        egui::Frame::NONE
            .fill(colors.card_bg)
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(14))
            .stroke(egui::Stroke::new(border_w, border))
            .show(ui, |ui| {
                ui.set_width(302.0);
                ui.horizontal_top(|ui| {
                    // Аватар.
                    if let Some(uid) = acc.user_id {
                        if let Some(tex) = self.avatars.get(&uid) {
                            let tex_id = tex.id();
                            ui.add(egui::Image::new((tex_id, egui::vec2(56.0, 56.0))));
                        } else {
                            self.draw_avatar_placeholder(ui);
                        }
                    } else {
                        self.draw_avatar_placeholder(ui);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(acc.title())
                                    .size(15.0)
                                    .strong()
                                    .color(colors.text),
                            );
                            let star = if acc.favorite { "★" } else { "☆" };
                            let star_color = if acc.favorite {
                                colors.accent
                            } else {
                                colors.muted
                            };
                            let star_btn = egui::Button::new(
                                egui::RichText::new(star).color(star_color).size(16.0),
                            )
                            .fill(colors.card_bg)
                            .corner_radius(egui::CornerRadius::same(6));
                            if ui.add(star_btn).clicked() {
                                do_fav = true;
                            }
                        });
                        let sub = if acc.username.is_empty() {
                            acc.display_name.clone()
                        } else {
                            format!("@{}", acc.username)
                        };
                        ui.label(egui::RichText::new(sub).size(12.0).color(colors.muted));
                        // Статус.
                        ui.horizontal(|ui| {
                            if is_launching {
                                widgets::status_dot(ui, colors.accent, pulse);
                                ui.label(
                                    egui::RichText::new(self.t("status_launching"))
                                        .size(12.0)
                                        .color(colors.accent),
                                );
                            } else if is_running {
                                widgets::status_dot(ui, colors.success, pulse);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · PID {} · {:.0} МБ · {:.0}%",
                                        self.t("status_running"),
                                        running_pid.unwrap_or(0),
                                        ram,
                                        cpu
                                    ))
                                    .size(12.0)
                                    .color(colors.success),
                                );
                            } else if is_expired {
                                widgets::status_dot(ui, colors.danger, 0.0);
                                ui.label(
                                    egui::RichText::new(self.t("status_expired"))
                                        .size(12.0)
                                        .color(colors.danger),
                                );
                            } else {
                                widgets::status_dot(ui, colors.muted, 0.0);
                                ui.label(
                                    egui::RichText::new(self.t("status_idle"))
                                        .size(12.0)
                                        .color(colors.muted),
                                );
                            }
                        });
                    });
                    // Чекбокс выбора.
                    let mut checked = is_selected;
                    if ui.checkbox(&mut checked, "").changed() {
                        do_select = true;
                    }
                });
                ui.add_space(8.0);
                // Доп. информация: Robux, присутствие, последний запуск.
                let mut infos: Vec<String> = Vec::new();
                if let Some(uid) = acc.user_id {
                    if let Some(r) = self.robux.get(&uid) {
                        infos.push(format!("R$ {r}"));
                    }
                    if let Some((place, _)) = self.presence.get(&uid) {
                        if let Some(p) = place {
                            infos.push(format!("{} · {} {p}", self.t("in_game_word"), self.t("place_word")));
                        }
                    }
                }
                if let Some(ts) = acc.last_launched {
                    infos.push(format!(
                        "{} {}",
                        self.t("last_launched_word"),
                        relative_time(ts, &self.settings.language)
                    ));
                }
                if !infos.is_empty() {
                    ui.label(
                        egui::RichText::new(infos.join("  ·  "))
                            .size(11.0)
                            .color(colors.muted),
                    );
                    ui.add_space(6.0);
                }
                ui.horizontal(|ui| {
                    if is_running {
                        if widgets::danger_button(ui, self.t("close_btn"), &colors, true) {
                            do_close = true;
                        }
                    } else if widgets::primary_button(
                        ui,
                        self.t("launch_btn"),
                        colors.accent,
                        !is_launching,
                    ) {
                        do_launch = true;
                    }
                    if widgets::ghost_button(ui, self.t("edit_btn"), &colors, true) {
                        do_edit = true;
                    }
                });
            });

        if do_launch {
            self.launch_account(&id);
        }
        if do_close {
            self.close_account(&id);
        }
        if do_edit {
            if let Some(a) = self.store.get(&id).cloned() {
                self.open_modal(Modal::Edit {
                    id: a.id.clone(),
                    alias: a.alias.clone(),
                    note: a.note.clone(),
                    group: a.group.clone(),
                    favorite: a.favorite,
                });
            }
        }
        if do_fav {
            if let Some(a) = self.store.get_mut(&id) {
                a.favorite = !a.favorite;
            }
            self.store.save();
            self.sound.click();
        }
        if do_select {
            if self.selected.contains(&id) {
                self.selected.remove(&id);
            } else {
                self.selected.insert(id.clone());
            }
            self.sound.click();
        }
    }

    fn draw_avatar_placeholder(&self, ui: &mut Ui) {
        let colors = self.colors;
        let resp = ui.allocate_response(egui::vec2(56.0, 56.0), egui::Sense::hover());
        let rect = resp.rect;
        let painter = ui.painter();
        painter.rect_filled(rect, egui::CornerRadius::same(12), colors.card_border);
        let c = rect.center();
        painter.circle_filled(c + egui::vec2(0.0, -6.0), 10.0, colors.muted);
        let shoulders = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 12.0, rect.bottom() - 16.0),
            egui::vec2(32.0, 14.0),
        );
        painter.rect_filled(shoulders, egui::CornerRadius::same(7), colors.muted);
    }

    // ------------------------------------------------------------- настройки

    fn draw_settings(&mut self, ui: &mut Ui) {
        let colors = self.colors;
        let mut changed = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Мульти-инстанс.
                widgets::section_title(ui, self.t("multi_title"), &colors);
                ui.horizontal(|ui| {
                    let mut on = self.mutex.is_on();
                    if widgets::toggle(ui, "set_multi", &mut on, colors.accent) {
                        if on {
                            self.mutex.enable();
                        } else {
                            self.mutex.disable();
                        }
                        self.sound.toggle();
                        changed = true;
                    }
                    let status = match self.mutex.status {
                        MutexStatus::On => self.t("multi_on"),
                        MutexStatus::Off => self.t("multi_off"),
                        MutexStatus::Conflict => self.t("multi_conflict"),
                        MutexStatus::Unsupported => self.t("multi_off"),
                    };
                    ui.label(egui::RichText::new(status).size(13.0).color(colors.text));
                    if self.mutex.status == MutexStatus::Conflict
                        && widgets::ghost_button(ui, self.t("retry_btn"), &colors, true)
                    {
                        self.mutex.enable();
                        self.sound.click();
                    }
                });
                widgets::hint_text(ui, self.t("multi_hint"), &colors);

                // Запуск.
                widgets::section_title(ui, self.t("launch_into"), &colors);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(self.t("delay_title"))
                            .size(13.0)
                            .color(colors.text),
                    );
                    let mut delay = self.settings.launch_delay;
                    if widgets::slider(ui, &mut delay, 0.0, 10.0, colors.accent, colors.track) {
                        self.settings.launch_delay = delay;
                        changed = true;
                    }
                    ui.label(
                        egui::RichText::new(format!("{:.1} {}", delay, self.t("seconds_word")))
                            .size(13.0)
                            .color(colors.muted),
                    );
                });
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(self.t("player_exe_title"))
                        .size(13.0)
                        .color(colors.text),
                );
                let exe_edit = egui::TextEdit::singleline(&mut self.settings.player_exe)
                    .hint_text("C:\\Users\\…\\RobloxPlayerBeta.exe")
                    .desired_width(ui.available_width().max(200.0));
                if ui.add(exe_edit).changed() {
                    changed = true;
                }

                // Производительность.
                widgets::section_title(ui, self.t("graphics_title"), &colors);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(self.t("fps_title"))
                            .size(13.0)
                            .color(colors.text),
                    );
                    let mut fps = self.settings.fps_cap as f32;
                    if widgets::slider(ui, &mut fps, 0.0, 240.0, colors.accent, colors.track) {
                        self.settings.fps_cap = fps.round() as i32;
                        changed = true;
                        crate::core::clientsettings::apply_client_settings(
                            self.settings.fps_cap,
                            &self.settings.graphics,
                        );
                    }
                    let fps_text = if self.settings.fps_cap <= 0 {
                        self.t("fps_unlimited").to_string()
                    } else {
                        self.settings.fps_cap.to_string()
                    };
                    ui.label(egui::RichText::new(fps_text).size(13.0).color(colors.muted));
                });
                ui.add_space(8.0);
                let g_opts = [
                    self.t("g_auto"),
                    self.t("g_low"),
                    self.t("g_medium"),
                    self.t("g_high"),
                    self.t("g_ultra"),
                ];
                let g_sel = match self.settings.graphics.as_str() {
                    "low" => 1,
                    "medium" => 2,
                    "high" => 3,
                    "ultra" => 4,
                    _ => 0,
                };
                if let Some(i) = widgets::segmented(ui, &g_opts, g_sel, &colors) {
                    self.settings.graphics = ["auto", "low", "medium", "high", "ultra"][i].to_string();
                    changed = true;
                    crate::core::clientsettings::apply_client_settings(
                        self.settings.fps_cap,
                        &self.settings.graphics,
                    );
                    self.sound.click();
                }
                widgets::hint_text(ui, self.t("graphics_note"), &colors);

                // Anti-AFK.
                widgets::section_title(ui, self.t("antiafk_title"), &colors);
                ui.horizontal(|ui| {
                    let mut on = self.settings.anti_afk;
                    if widgets::toggle(ui, "set_antiafk", &mut on, colors.accent) {
                        self.settings.anti_afk = on;
                        changed = true;
                        self.sound.toggle();
                    }
                    let mut interval = self.settings.anti_afk_interval as f32;
                    if widgets::slider(ui, &mut interval, 60.0, 900.0, colors.accent, colors.track) {
                        self.settings.anti_afk_interval = interval.round() as i32;
                        changed = true;
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {}",
                            self.settings.anti_afk_interval,
                            self.t("seconds_word")
                        ))
                        .size(13.0)
                        .color(colors.muted),
                    );
                });
                widgets::hint_text(ui, self.t("antiafk_hint"), &colors);

                // Звук.
                widgets::section_title(ui, self.t("sound_title"), &colors);
                ui.horizontal(|ui| {
                    let mut on = self.settings.sound;
                    if widgets::toggle(ui, "set_sound", &mut on, colors.accent) {
                        self.settings.sound = on;
                        changed = true;
                        self.sound.enabled = on;
                        self.sound.toggle();
                    }
                });

                // Оформление.
                widgets::section_title(ui, self.t("theme_title"), &colors);
                let t_opts = [
                    self.t("theme_dark"),
                    self.t("theme_light"),
                    self.t("theme_midnight"),
                ];
                let t_sel = match self.settings.theme.as_str() {
                    "light" => 1,
                    "midnight" => 2,
                    _ => 0,
                };
                if let Some(i) = widgets::segmented(ui, &t_opts, t_sel, &colors) {
                    self.settings.theme = ["dark", "light", "midnight"][i].to_string();
                    changed = true;
                    self.sound.click();
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(self.t("accent_title"))
                        .size(13.0)
                        .color(colors.text),
                );
                ui.horizontal(|ui| {
                    for acc in Accent::all() {
                        let selected = self.settings.accent == acc.as_str();
                        let resp =
                            ui.allocate_response(egui::vec2(30.0, 30.0), egui::Sense::click());
                        let rect = resp.rect;
                        let painter = ui.painter();
                        painter.circle_filled(rect.center(), 12.0, acc.color());
                        if selected {
                            painter.circle_stroke(
                                rect.center(),
                                15.0,
                                egui::Stroke::new(2.0, colors.text),
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            self.settings.accent = acc.as_str().to_string();
                            changed = true;
                            self.sound.click();
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(self.t("lang_title"))
                        .size(13.0)
                        .color(colors.text),
                );
                let l_opts = ["Русский", "English"];
                let l_sel = if self.settings.language == "en" { 1 } else { 0 };
                if let Some(i) = widgets::segmented(ui, &l_opts, l_sel, &colors) {
                    self.settings.language = if i == 1 { "en" } else { "ru" }.to_string();
                    changed = true;
                    self.sound.click();
                }

                // Данные.
                widgets::section_title(ui, self.t("data_title"), &colors);
                if widgets::ghost_button(ui, self.t("open_folder"), &colors, true) {
                    open_data_folder();
                    self.sound.click();
                }
                widgets::hint_text(ui, self.t("data_note"), &colors);

                // О программе.
                widgets::section_title(ui, self.t("about_title"), &colors);
                ui.label(
                    egui::RichText::new(self.t("about_text"))
                        .size(12.0)
                        .color(colors.muted),
                );
                ui.add_space(30.0);
            });

        if changed {
            self.settings_dirty = true;
        }
    }

    // ---------------------------------------------------------------- журнал

    fn draw_log(&mut self, ui: &mut Ui) {
        let colors = self.colors;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in &self.log_lines {
                    ui.label(egui::RichText::new(line).size(12.0).color(colors.muted));
                }
            });
    }

    // --------------------------------------------------------------- модалки

    fn draw_modal(&mut self, ctx: &Context) {
        let t = (self.modal_opened_at.elapsed().as_secs_f32() / 0.2).clamp(0.0, 1.0);
        let ease = t * t * (3.0 - 2.0 * t);
        let offset = egui::vec2(0.0, (1.0 - ease) * 16.0);
        match self.modal {
            Modal::None => {}
            Modal::Add { .. } => self.draw_add_modal(ctx, offset),
            Modal::Edit { .. } => self.draw_edit_modal(ctx, offset),
            Modal::ConfirmRemove { .. } => self.draw_confirm_modal(ctx, offset),
        }
    }

    fn draw_add_modal(&mut self, ctx: &Context, offset: egui::Vec2) {
        let colors = self.colors;
        let (mut text, status, status_ok, busy, show_help) = match &self.modal {
            Modal::Add {
                text,
                status,
                status_ok,
                busy,
                show_help,
            } => (
                text.clone(),
                status.clone(),
                *status_ok,
                *busy,
                *show_help,
            ),
            _ => return,
        };
        let title = self.t("add_title").to_string();
        let hint = self.t("add_hint").to_string();
        let validate_label = self.t("validate_save").to_string();
        let how_label = self.t("how_to").to_string();
        let how_text = self.t("how_to_text").to_string();
        let close_label = self.t("cancel_btn").to_string();
        let busy_label = self.t("busy_validating").to_string();
        let mut do_validate = false;
        let mut do_close = false;
        let mut do_help = false;
        egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, offset)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                ui.label(egui::RichText::new(&hint).size(12.0).color(colors.muted));
                ui.add_space(8.0);
                let edit = egui::TextEdit::multiline(&mut text)
                    .hint_text(".ROBLOSECURITY=_|…")
                    .desired_rows(5)
                    .desired_width(500.0);
                ui.add(edit);
                if !status.is_empty() {
                    let c = if status_ok {
                        colors.success
                    } else {
                        colors.danger
                    };
                    ui.label(egui::RichText::new(&status).size(12.0).color(c));
                }
                if show_help {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(&how_text).size(12.0).color(colors.muted));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let label = if busy {
                        busy_label.clone()
                    } else {
                        validate_label.clone()
                    };
                    if widgets::primary_button(ui, &label, colors.accent, !busy) {
                        do_validate = true;
                    }
                    if widgets::ghost_button(ui, &how_label, &colors, true) {
                        do_help = true;
                    }
                    if widgets::ghost_button(ui, &close_label, &colors, true) {
                        do_close = true;
                    }
                });
            });
        if let Modal::Add { text: t, .. } = &mut self.modal {
            *t = text;
        }
        if do_help {
            if let Modal::Add { show_help, .. } = &mut self.modal {
                *show_help = !*show_help;
            }
            self.sound.click();
        }
        if do_close {
            self.modal = Modal::None;
            self.sound.click();
        }
        if do_validate {
            let raw = match &self.modal {
                Modal::Add { text, .. } => text.clone(),
                _ => String::new(),
            };
            let lines = if raw.trim_start().starts_with('[') || raw.trim_start().starts_with('{') {
                crate::core::accounts::import_ram_json(&raw)
            } else {
                crate::core::accounts::parse_cookie_lines(&raw)
            };
            if lines.is_empty() {
                let cookie_empty = self.t("cookie_empty").to_string();
                if let Modal::Add {
                    status, status_ok, ..
                } = &mut self.modal
                {
                    *status = cookie_empty;
                    *status_ok = false;
                }
                self.sound.error();
            } else {
                if let Modal::Add { busy, .. } = &mut self.modal {
                    *busy = true;
                }
                self.spawn_validation(lines);
            }
        }
    }

    fn draw_edit_modal(&mut self, ctx: &Context, offset: egui::Vec2) {
        let colors = self.colors;
        let (id, mut alias, mut note, mut group, mut favorite) = match &self.modal {
            Modal::Edit {
                id,
                alias,
                note,
                group,
                favorite,
            } => (
                id.clone(),
                alias.clone(),
                note.clone(),
                group.clone(),
                *favorite,
            ),
            _ => return,
        };
        let title = self.t("edit_title").to_string();
        let alias_label = self.t("alias").to_string();
        let note_label = self.t("note").to_string();
        let group_label = self.t("group").to_string();
        let fav_label = self.t("favorite").to_string();
        let save_label = self.t("save_btn").to_string();
        let remove_label = self.t("remove_btn").to_string();
        let cancel_label = self.t("cancel_btn").to_string();
        let mut do_save = false;
        let mut do_remove = false;
        let mut do_cancel = false;
        egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, offset)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(egui::RichText::new(&alias_label).size(12.0).color(colors.muted));
                ui.add(egui::TextEdit::singleline(&mut alias).desired_width(420.0));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&note_label).size(12.0).color(colors.muted));
                ui.add(egui::TextEdit::singleline(&mut note).desired_width(420.0));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&group_label).size(12.0).color(colors.muted));
                ui.add(egui::TextEdit::singleline(&mut group).desired_width(420.0));
                ui.add_space(8.0);
                ui.checkbox(&mut favorite, fav_label);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, &save_label, colors.accent, true) {
                        do_save = true;
                    }
                    if widgets::danger_button(ui, &remove_label, &colors, true) {
                        do_remove = true;
                    }
                    if widgets::ghost_button(ui, &cancel_label, &colors, true) {
                        do_cancel = true;
                    }
                });
            });
        if do_save {
            if let Some(acc) = self.store.get_mut(&id) {
                acc.alias = alias;
                acc.note = note;
                acc.group = group;
                acc.favorite = favorite;
            }
            self.store.save();
            self.set_status(self.t("saved_ok").to_string(), true);
            self.modal = Modal::None;
            self.sound.success();
        }
        if do_remove {
            self.open_modal(Modal::ConfirmRemove { id });
        }
        if do_cancel {
            self.modal = Modal::None;
            self.sound.click();
        }
    }

    fn draw_confirm_modal(&mut self, ctx: &Context, offset: egui::Vec2) {
        let colors = self.colors;
        let id = match &self.modal {
            Modal::ConfirmRemove { id } => id.clone(),
            _ => return,
        };
        let title = self.t("confirm_remove_title").to_string();
        let acc_title = self
            .store
            .get(&id)
            .map(|a| a.title().to_string())
            .unwrap_or_default();
        let remove_label = self.t("remove_btn").to_string();
        let cancel_label = self.t("cancel_btn").to_string();
        let mut do_remove = false;
        let mut do_cancel = false;
        egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, offset)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(
                    egui::RichText::new(format!("{acc_title}?"))
                        .size(14.0)
                        .color(colors.text),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::danger_button(ui, &remove_label, &colors, true) {
                        do_remove = true;
                    }
                    if widgets::ghost_button(ui, &cancel_label, &colors, true) {
                        do_cancel = true;
                    }
                });
            });
        if do_remove {
            self.store.remove(&id);
            self.selected.remove(&id);
            self.set_status(self.t("removed_ok").to_string(), true);
            self.modal = Modal::None;
            self.sound.click();
        }
        if do_cancel {
            self.modal = Modal::None;
            self.sound.click();
        }
    }

}

impl Drop for RomultiApp {
    fn drop(&mut self) {
        self.settings.save();
        self.store.save();
        self.mutex.disable();
    }
}

fn paths_exe_missing(custom: &str) -> bool {
    crate::core::paths::find_player_exe(custom).is_none()
}

fn open_data_folder() {
    let dir = crate::core::paths::data_dir();
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}

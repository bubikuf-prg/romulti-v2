//! Держатель мьютексов ROBLOX_singletonMutex / ROBLOX_singletonEvent.
//!
//! Как это работает: RobloxPlayerBeta при старте создаёт именованные объекты
//! сеанса ROBLOX_singletonMutex и ROBLOX_singletonEvent. Если они уже существуют,
//! клиент считает, что «предшественник» жив, и вместо нового окна просто
//! фокусирует старое. Если предшественника нет (объекты держит посторонний
//! процесс — наш менеджер), запуск «проваливается» в обычное открытие окна.
//!
//! Поэтому менеджер создаёт оба объекта ДО первого запуска Roblox и держит их
//! всю сессию на отдельном потоке (владение мьютексом привязано к потоку).
//! Никаких инжектов, правок файлов и закрытия чужих хэндлов — только свои объекты.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;

use crate::core::logger::{info, warn};

const MUTEX_NAMES: [&str; 2] = ["ROBLOX_singletonMutex", "ROBLOX_singletonEvent"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutexStatus {
    Off,
    On,
    Conflict,
    Unsupported,
}

pub struct MutexHolder {
    pub status: MutexStatus,
    thread: Option<JoinHandle<()>>,
    stop_tx: Option<Sender<()>>,
}

impl MutexHolder {
    pub fn new() -> Self {
        MutexHolder {
            status: if cfg!(windows) {
                MutexStatus::Off
            } else {
                MutexStatus::Unsupported
            },
            thread: None,
            stop_tx: None,
        }
    }

    pub fn is_on(&self) -> bool {
        self.status == MutexStatus::On
    }

    /// Включить: создать мьютексы на отдельном потоке. Возвращает true при успехе.
    pub fn enable(&mut self) -> bool {
        if !cfg!(windows) {
            self.status = MutexStatus::Unsupported;
            return false;
        }
        if self.is_on() {
            return true;
        }
        let (tx, rx) = channel::<()>();
        let (status_tx, status_rx) = channel::<MutexStatus>();
        self.stop_tx = Some(tx);
        self.thread = Some(std::thread::spawn(move || {
            run_holder(rx, status_tx);
        }));
        // Ждём, пока поток создаст объекты и выставит статус.
        match status_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(s) => {
                self.status = s;
                if s == MutexStatus::On {
                    info("Мульти-инстанс включён: мьютексы singleton удерживаются");
                } else if s == MutexStatus::Conflict {
                    warn("Мьютекс singleton уже занят (Roblox запущен?) — закройте Roblox и попробуйте снова");
                }
            }
            Err(_) => {
                self.status = MutexStatus::Conflict;
            }
        }
        self.is_on()
    }

    pub fn disable(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if self.status == MutexStatus::On {
            self.status = MutexStatus::Off;
            info("Мульти-инстанс выключен: мьютексы освобождены");
        }
    }
}

impl Drop for MutexHolder {
    fn drop(&mut self) {
        self.disable();
    }
}

#[cfg(windows)]
fn run_holder(stop_rx: Receiver<()>, status_tx: Sender<MutexStatus>) {
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
    use windows::core::PCWSTR;

    let mut handles: Vec<HANDLE> = Vec::new();
    for name in MUTEX_NAMES {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let created = unsafe { CreateMutexW(None, true, PCWSTR(wide.as_ptr())) };
        let handle = match created {
            Ok(h) => h,
            Err(_) => {
                release_all(&handles);
                let _ = status_tx.send(MutexStatus::Conflict);
                return;
            }
        };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // Объект уже существует — им владеет живой Roblox/бутстраппер.
            unsafe {
                let _ = CloseHandle(handle);
            }
            release_all(&handles);
            let _ = status_tx.send(MutexStatus::Conflict);
            return;
        }
        handles.push(handle);
    }
    let _ = status_tx.send(MutexStatus::On);
    // Держим мьютексы, пока не попросят остановиться.
    while stop_rx.recv_timeout(std::time::Duration::from_millis(500)).is_err() {}
    release_all(&handles);
}

#[cfg(windows)]
fn release_all(handles: &[windows::Win32::Foundation::HANDLE]) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::ReleaseMutex;
    for h in handles {
        unsafe {
            let _ = ReleaseMutex(*h);
            let _ = CloseHandle(*h);
        }
    }
}

#[cfg(not(windows))]
fn run_holder(_stop_rx: Receiver<()>, status_tx: Sender<MutexStatus>) {
    let _ = status_tx.send(MutexStatus::Unsupported);
}

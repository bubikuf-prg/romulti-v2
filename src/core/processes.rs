//! Трекинг запущенных Roblox-клиентов: PID, CPU%, RAM, завершение, окна.
//!
//! Только Win32 (windows crate). На других ОС функции безопасно возвращают пусто/False.

use std::collections::HashMap;
use std::time::Instant;

pub struct ProcInfo {
    pub pid: u32,
    pub account_id: String,
    pub started_at: Instant,
    pub cpu_percent: f32,
    pub ram_mb: f32,
    last_cpu: f64,
    last_wall: f64,
}

pub struct ProcessTracker {
    procs: HashMap<u32, ProcInfo>,
}

impl ProcessTracker {
    pub fn new() -> Self {
        ProcessTracker {
            procs: HashMap::new(),
        }
    }

    pub fn track(&mut self, pid: Option<u32>, account_id: &str) {
        if let Some(pid) = pid {
            self.procs.insert(
                pid,
                ProcInfo {
                    pid,
                    account_id: account_id.to_string(),
                    started_at: Instant::now(),
                    cpu_percent: 0.0,
                    ram_mb: 0.0,
                    last_cpu: 0.0,
                    last_wall: 0.0,
                },
            );
        }
    }

    pub fn tracked_pids(&self) -> Vec<u32> {
        self.procs.keys().copied().collect()
    }

    pub fn account_pid(&self, account_id: &str) -> Option<u32> {
        self.procs
            .values()
            .find(|p| p.account_id == account_id)
            .map(|p| p.pid)
    }

    pub fn running_account_ids(&self) -> Vec<String> {
        self.procs.values().map(|p| p.account_id.clone()).collect()
    }

    pub fn info(&self, account_id: &str) -> Option<&ProcInfo> {
        self.procs.values().find(|p| p.account_id == account_id)
    }

    /// Обновить CPU/RAM, убрать завершившиеся. Вызывать раз в ~2 сек.
    pub fn poll(&mut self) {
        #[cfg(windows)]
        {
            let dead: Vec<u32> = self
                .procs
                .keys()
                .copied()
                .filter(|pid| !pid_alive(*pid))
                .collect();
            for pid in dead {
                self.procs.remove(&pid);
            }
            let cores = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1) as f64;
            for info in self.procs.values_mut() {
                let (cpu, ram) = pid_stats(info.pid);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                if info.last_wall > 0.0 && now > info.last_wall {
                    info.cpu_percent =
                        (((cpu - info.last_cpu) / (now - info.last_wall)) * 100.0 / cores)
                            .max(0.0) as f32;
                }
                info.last_cpu = cpu;
                info.last_wall = now;
                info.ram_mb = ram;
            }
        }
    }

    pub fn close(&mut self, pid: u32) -> bool {
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::Threading::{
                OpenProcess, TerminateProcess, PROCESS_TERMINATE,
            };
            let ok = unsafe {
                match OpenProcess(PROCESS_TERMINATE, false, pid) {
                    Ok(h) => {
                        let r = TerminateProcess(h, 0).is_ok();
                        let _ = CloseHandle(h);
                        r
                    }
                    Err(_) => false,
                }
            };
            if ok {
                self.procs.remove(&pid);
            }
            ok
        }
        #[cfg(not(windows))]
        {
            let _ = pid;
            false
        }
    }

    pub fn close_account(&mut self, account_id: &str) -> bool {
        match self.account_pid(account_id) {
            Some(pid) => self.close(pid),
            None => false,
        }
    }

    pub fn close_all(&mut self) -> usize {
        let pids = self.tracked_pids();
        let mut n = 0;
        for pid in pids {
            if self.close(pid) {
                n += 1;
            }
        }
        n
    }
}

// ------------------------------------------------------------- Win32 helpers

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok && code == 259 // STILL_ACTIVE
    }
}

#[cfg(windows)]
fn pid_stats(pid: u32) -> (f64, f32) {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (0.0, 0.0);
        };
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel_t = FILETIME::default();
        let mut user_t = FILETIME::default();
        let mut cpu = 0.0f64;
        if GetProcessTimes(
            h,
            &mut created,
            &mut exited,
            &mut kernel_t,
            &mut user_t,
        )
        .is_ok()
        {
            let k = ((kernel_t.dwHighDateTime as u64) << 32) + kernel_t.dwLowDateTime as u64;
            let u = ((user_t.dwHighDateTime as u64) << 32) + user_t.dwLowDateTime as u64;
            cpu = (k + u) as f64 / 10_000_000.0;
        }
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let mut ram = 0.0f32;
        if GetProcessMemoryInfo(h, &mut pmc, pmc.cb).is_ok() {
            ram = pmc.WorkingSetSize as f32 / (1024.0 * 1024.0);
        }
        let _ = CloseHandle(h);
        (cpu, ram)
    }
}

/// Все PID процессов RobloxPlayerBeta.exe (для детекта «уже запущен»).
pub fn list_roblox_pids() -> Vec<u32> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, HMODULE, PWSTR};
        use windows::Win32::System::ProcessStatus::{EnumProcesses, GetModuleBaseNameW};
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let mut arr = vec![0u32; 4096];
            let mut needed: u32 = 0;
            if EnumProcesses(&mut arr, &mut needed).is_err() {
                return Vec::new();
            }
            let count = (needed as usize / 4).min(arr.len());
            let mut out = Vec::new();
            for &pid in &arr[..count] {
                if pid == 0 {
                    continue;
                }
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                    continue;
                };
                let mut buf = vec![0u16; 260];
                let found = GetModuleBaseNameW(h, HMODULE::default(), PWSTR(buf.as_mut_ptr()), 260)
                    .is_ok();
                let _ = CloseHandle(h);
                if found {
                    let name = String::from_utf16_lossy(&buf);
                    let name = name.trim_end_matches('\0');
                    if name.eq_ignore_ascii_case("RobloxPlayerBeta.exe") {
                        out.push(pid);
                    }
                }
            }
            out
        }
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Дождаться появления нового Roblox-процесса (для запуска через протокол).
pub fn discover_new_pid(before: &[u32], timeout_secs: u64) -> Option<u32> {
    let deadline = Instant::now() + std::time::Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        for pid in list_roblox_pids() {
            if !before.contains(&pid) {
                return Some(pid);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    None
}

#[cfg(windows)]
static ENUM_TARGET_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(windows)]
static ENUM_FOUND_HWND: std::sync::Mutex<Option<windows::Win32::Foundation::HWND>> =
    std::sync::Mutex::new(None);

#[cfg(windows)]
unsafe extern "system" fn enum_windows_cb(
    hwnd: windows::Win32::Foundation::HWND,
    _l: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::BOOL {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible};
    let target = ENUM_TARGET_PID.load(std::sync::atomic::Ordering::Relaxed);
    let mut wpid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut wpid));
    if wpid == target && IsWindowVisible(hwnd).0 != 0 {
        *ENUM_FOUND_HWND.lock().unwrap() = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

/// HWND главного окна процесса (для Anti-AFK и выравнивания).
pub fn find_window_for_pid(pid: u32) -> Option<usize> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
        ENUM_TARGET_PID.store(pid, std::sync::atomic::Ordering::Relaxed);
        *ENUM_FOUND_HWND.lock().unwrap() = None;
        unsafe {
            let _ = EnumWindows(Some(enum_windows_cb), windows::Win32::Foundation::LPARAM(0));
        }
        ENUM_FOUND_HWND
            .lock()
            .unwrap()
            .map(|h| h.0 as usize)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Anti-AFK: фокус на окно + пробел через SendInput.
pub fn send_space_to_window(hwnd_usize: usize) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY};
        use windows::Win32::UI::WindowsAndMessaging::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KIBDINPUT, SendInput, SetForegroundWindow,
        };
        let hwnd = HWND(hwnd_usize as isize);
        unsafe {
            SetForegroundWindow(hwnd);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        let down = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                Ki: KIBDINPUT {
                    wVk: VIRTUAL_KEY(0x20),
                    wScan: VIRTUAL_KEY(0),
                    dwFlags: KEYBD_EVENT_FLAGS::default(),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let up = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                Ki: KIBDINPUT {
                    wVk: VIRTUAL_KEY(0x20),
                    wScan: VIRTUAL_KEY(0),
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [down, up];
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        sent == 2
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd_usize;
        false
    }
}

/// Разложить окна клиентов плиткой по экрану. Возвращает число окон.
pub fn arrange_windows(pids: &[u32], cols: usize) -> usize {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN, SWP_NOZORDER,
        };
        if pids.is_empty() {
            return 0;
        }
        let hwnds: Vec<HWND> = pids
            .iter()
            .filter_map(|p| find_window_for_pid(*p))
            .map(|h| HWND(h as isize))
            .collect();
        if hwnds.is_empty() {
            return 0;
        }
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let cols = cols.max(1);
        let rows = (hwnds.len() + cols - 1) / cols;
        let w = sw / cols as i32;
        let h = sh / rows as i32;
        for (i, hwnd) in hwnds.iter().enumerate() {
            let x = (i % cols) as i32 * w;
            let y = (i / cols) as i32 * h;
            unsafe {
                let _ = SetWindowPos(*hwnd, None, x, y, w, h, SWP_NOZORDER);
            }
        }
        hwnds.len()
    }
    #[cfg(not(windows))]
    {
        let _ = (pids, cols);
        0
    }
}

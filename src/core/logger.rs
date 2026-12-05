//! Простой логгер: файл + кольцевой буфер для вкладки «Журнал».

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;

static BUFFER: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub fn init() {
    let path = crate::core::paths::log_path();
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 1_000_000 {
            let _ = std::fs::rename(&path, path.with_extension("log.1"));
        }
    }
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
        *FILE.lock().unwrap() = Some(f);
    }
}

fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let s = secs % 86400;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

pub fn log(message: &str) {
    let line = format!("[{}] {}", stamp(), message);
    {
        let mut buf = BUFFER.lock().unwrap();
        if buf.len() >= 800 {
            buf.pop_front();
        }
        buf.push_back(line.clone());
    }
    if let Some(f) = FILE.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{line}");
        let _ = f.flush();
    }
    println!("{line}");
}

pub fn info(message: &str) {
    log(message);
}

pub fn warn(message: &str) {
    log(&format!("[!] {message}"));
}

pub fn error(message: &str) {
    log(&format!("[x] {message}"));
}

pub fn recent() -> Vec<String> {
    BUFFER.lock().unwrap().iter().cloned().collect()
}

pub fn clear() {
    BUFFER.lock().unwrap().clear();
}

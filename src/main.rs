//! GTA6RPC: Discord Rich Presence that mirrors whether the game exe is
//! running. Pick the exe in the GUI (or config.json), press Start, and
//! Discord shows "Grand Theft Auto VI" with an elapsed timer while the
//! process exists. Nothing is read from or written to game memory.
//!
//! shortcut: presence is binary (running / not running). Richer telemetry
//! (driving state, loading, pause) is left to contributors — see README.

mod gui;

use std::ffi::c_void;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

// Discord Application ID owned by the project author. Contributors:
// replace with your own Application ID from the Discord Developer Portal
// (README → Setup) if you publish your own build.
const DISCORD_APP_ID: &str = "1580529157329133642";

const TH32CS_SNAPPROCESS: u32 = 0x2;
const POLL: Duration = Duration::from_secs(3);

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
    fn Process32FirstW(handle: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(handle: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

fn find_pid(name: &str) -> Option<u32> {
    // SAFETY: snapshot handle is closed on all paths; entry buffer outlives calls.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return None;
        }
        let mut entry = ProcessEntry32W {
            dw_size: size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0; 260],
        };
        let mut pid = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let exe = String::from_utf16_lossy(&entry.sz_exe_file);
                if exe.trim_end_matches('\0').eq_ignore_ascii_case(name) {
                    pid = Some(entry.th32_process_id);
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        pid
    }
}

fn default_process_name() -> String {
    "game_scarlett_master.exe".to_string()
}

#[derive(Deserialize, Serialize)]
struct Config {
    #[serde(default)]
    exe_path: String,
    #[serde(default = "default_process_name")]
    process_name: String,
}

fn config_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("config.json")
}

fn load_config() -> Config {
    let text = fs::read_to_string(config_path()).expect("config.json must sit next to Cargo.toml");
    serde_json::from_str(&text).expect("config.json is invalid JSON")
}

fn save_config(cfg: &Config) {
    let text = serde_json::to_string_pretty(cfg).expect("config serializes");
    fs::write(config_path(), text).expect("config.json writable");
}

fn exe_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

use discord_rich_presence::{
    activity::{Activity, ActivityType, Timestamps},
    DiscordIpc, DiscordIpcClient,
};

/// Process-presence state machine, shared by the CLI loop and the GUI thread.
struct Watcher {
    client: Option<DiscordIpcClient>,
    shown: bool,
    started_at: Option<i64>,
}

impl Watcher {
    fn new() -> Self {
        Self { client: None, shown: false, started_at: None }
    }

    fn clear(&mut self) {
        if let Some(c) = self.client.as_mut() {
            if c.clear_activity().is_err() {
                self.client = None;
            }
        }
        self.shown = false;
        self.started_at = None;
    }

    /// One poll. Returns a human status line for CLI/GUI display.
    fn step(&mut self, cfg: &Config) -> String {
        if find_pid(&cfg.process_name).is_none() {
            self.clear();
            return format!("Waiting for {}...", cfg.process_name);
        }
        if self.shown {
            return "Running — Grand Theft Auto VI detected".to_string();
        }
        let started = *self.started_at.get_or_insert_with(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        });
        let activity = Activity::new()
            .activity_type(ActivityType::Playing)
            .details("Grand Theft Auto VI")
            .timestamps(Timestamps::new().start(started));
        let result: Result<(), Box<dyn std::error::Error>> = (|| {
            if self.client.is_none() {
                let mut c = DiscordIpcClient::new(DISCORD_APP_ID)?;
                c.connect()?;
                self.client = Some(c);
            }
            self.client.as_mut().unwrap().set_activity(activity)
        })();
        match result {
            Ok(()) => {
                self.shown = true;
                "Running — Grand Theft Auto VI detected".to_string()
            }
            Err(e) => {
                self.client = None;
                format!("Failed to connect to Discord ({e}) — retrying automatically")
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--gui") {
        gui::run();
        return;
    }

    let cfg = load_config();
    if args.iter().any(|a| a == "--once") {
        println!("{}", serde_json::json!({"running": find_pid(&cfg.process_name).is_some()}));
        return;
    }

    let mut watcher = Watcher::new();
    let mut last_status = String::new();
    loop {
        let cfg = load_config();
        let status = watcher.step(&cfg);
        if status != last_status {
            println!("{status}");
            last_status = status;
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_name_extracts_file_name() {
        assert_eq!(exe_name(r"D:\games\vodka.exe"), "vodka.exe");
        assert_eq!(exe_name("game_scarlett_master.exe"), "game_scarlett_master.exe");
        assert_eq!(exe_name(""), "");
    }

    #[test]
    fn find_pid_missing_process_is_none() {
        assert_eq!(find_pid("gta6rpc_definitely_not_running_9x7.exe"), None);
    }
}

#![windows_subsystem = "windows"]

//! GTA6RPC: Discord Rich Presence that mirrors whether the game exe is
//! running. Pick the exe in the GUI (or config.json), press Start, and
//! Discord shows "Grand Theft Auto VI" with an elapsed timer while the
//! process exists. Rust only watches the process and reads an optional
//! telemetry file written by our ViceHook plugin; it injects nothing.
//!
//! shortcut: telemetry file only knows vehicle/foot and speed; add fields
//! when a verified mapping exists. Missing/stale file falls back to binary.

mod gui;

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

// Discord Application ID owned by the project author. Contributors:
// replace with your own Application ID from the Discord Developer Portal
// (README → Setup) if you publish your own build.
const DISCORD_APP_ID: &str = "1580529157329133642";

const TH32CS_SNAPPROCESS: u32 = 0x2;
const POLL: Duration = Duration::from_secs(3);
const TELEMETRY_MAX_AGE: Duration = Duration::from_secs(5);
const BOOT_LOADING_GRACE_SECS: i64 = 120;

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

fn default_minimize_to_tray() -> bool {
    true
}

#[derive(Deserialize, Serialize)]
struct Config {
    #[serde(default)]
    exe_path: String,
    #[serde(default = "default_process_name")]
    process_name: String,
    #[serde(default)]
    telemetry_path: String,
    #[serde(default = "default_minimize_to_tray")]
    minimize_to_tray: bool,
}

/// Config sits beside the exe in releases. In dev (cargo run) fall back to
/// the repo-root config.json when no config sits beside the built exe.
fn config_path() -> PathBuf {
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("config.json")));
    let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("config.json");
    match beside_exe {
        Some(p) if p.exists() => p,
        _ if dev.exists() => dev,
        other => other.unwrap_or(dev),
    }
}

fn load_config() -> Config {
    match fs::read_to_string(config_path()) {
        Ok(text) => serde_json::from_str(&text).expect("config.json is invalid JSON"),
        Err(_) => Config {
            process_name: default_process_name(),
            exe_path: String::new(),
            telemetry_path: String::new(),
            minimize_to_tray: true,
        },
    }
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

/// What the presence shows. `Paused` is inferred by the watcher from a
/// telemetry file that stopped updating, never written by the plugin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Display {
    Binary,
    Foot,
    Vehicle,
    Loading,
    Paused,
}

/// What to show when no fresh telemetry exists.
fn stale_display(seen_telemetry: bool, last_loading: bool, boot_grace: bool) -> Display {
    if last_loading {
        Display::Loading
    } else if seen_telemetry {
        Display::Paused
    } else if boot_grace {
        Display::Loading
    } else {
        Display::Binary
    }
}

/// Telemetry file first line: "vehicle", "foot", or "loading"; else unknown.
fn parse_state(text: &str) -> Option<Display> {
    match text.lines().next().map(str::trim) {
        Some("vehicle") => Some(Display::Vehicle),
        Some("foot") => Some(Display::Foot),
        Some("loading") => Some(Display::Loading),
        _ => None,
    }
}

/// Optional second line of the telemetry file: speed in km/h, sanity-capped.
fn parse_speed(text: &str) -> Option<u32> {
    let kmh: u32 = text.lines().nth(1)?.trim().parse().ok()?;
    (kmh <= 400).then_some(kmh)
}

/// Discord details/state lines for a telemetry state.
fn activity_text(state: Option<Display>, speed: Option<u32>) -> (String, Option<String>) {
    match state {
        Some(Display::Vehicle) => {
            let state = match speed {
                Some(0) => Some("Parked".to_string()),
                Some(kmh) => Some(format!("{kmh} km/h")),
                None => None,
            };
            ("Driving in Leonida".to_string(), state)
        }
        Some(Display::Foot) => ("On foot in Leonida".to_string(), None),
        Some(Display::Loading) => ("Loading...".to_string(), None),
        Some(Display::Paused) => ("Game paused".to_string(), None),
        Some(Display::Binary) | None => ("Grand Theft Auto VI".to_string(), None),
    }
}

/// Mods folders in lookup order: exe folder (larp/vodka), darner, local darner, victory.
fn candidate_dirs_from(
    exe_path: &str,
    darner_home: Option<PathBuf>,
    local_appdata: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push = |d: PathBuf| {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    };
    if let Some(parent) = Path::new(exe_path).parent() {
        if !parent.as_os_str().is_empty() {
            push(parent.join("mods"));
        }
    }
    if let Some(home) = darner_home {
        push(home.join("mods"));
    }
    if let Some(local) = local_appdata {
        push(local.join("darner").join("mods"));
        push(local.join("victory").join("mods"));
    }
    dirs
}

fn candidate_dirs(cfg: &Config) -> Vec<PathBuf> {
    let mut dirs = candidate_dirs_from(
        &cfg.exe_path,
        std::env::var_os("DARNER_HOME").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    );
    if !cfg.telemetry_path.is_empty() {
        if let Some(parent) = Path::new(&cfg.telemetry_path).parent() {
            if !dirs.iter().any(|d| d == parent) {
                dirs.insert(0, parent.to_path_buf());
            }
        }
    }
    dirs
}

/// Telemetry files to try, in order. An explicit config path wins alone.
fn telemetry_candidates(cfg: &Config) -> Vec<PathBuf> {
    if !cfg.telemetry_path.is_empty() {
        return vec![PathBuf::from(&cfg.telemetry_path)];
    }
    candidate_dirs(cfg)
        .iter()
        .map(|d| d.join("telemetry.txt"))
        .collect()
}

/// Fresh telemetry only: (state, speed). None when missing, stale, or invalid.
fn fresh_telemetry(cfg: &Config) -> Option<(Display, Option<u32>)> {
    for path in telemetry_candidates(cfg) {
        let Ok(modified) = fs::metadata(&path).and_then(|m| m.modified()) else {
            continue;
        };
        if !matches!(modified.elapsed(), Ok(age) if age <= TELEMETRY_MAX_AGE) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(kind) = parse_state(&text) {
            return Some((kind, parse_speed(&text)));
        }
    }
    None
}

/// ViceHook and our plugin both present in one candidate mods folder.
fn plugin_installed(cfg: &Config) -> bool {
    candidate_dirs(cfg)
        .iter()
        .any(|d| d.join("ViceHook.dll").exists() && d.join("telemetry.asi").exists())
}

/// Second status line: live telemetry text, installed hint, or missing hint.
fn support_line(live: Option<String>, installed: bool) -> String {
    match live {
        Some(text) => format!("Telemetry: {text}"),
        None if installed => "Telemetry: installed (waiting for game)".to_string(),
        None => "Telemetry: not detected (ViceHook not found in mods)".to_string(),
    }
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
    shown_details: Option<String>,
    seen_telemetry: bool,
    last_loading: bool,
}

impl Watcher {
    fn new() -> Self {
        Self {
            client: None,
            shown: false,
            started_at: None,
            shown_details: None,
            seen_telemetry: false,
            last_loading: false,
        }
    }

    fn clear(&mut self) {
        if let Some(c) = self.client.as_mut() {
            if c.clear_activity().is_err() {
                self.client = None;
            }
        }
        self.shown = false;
        self.started_at = None;
        self.shown_details = None;
        self.seen_telemetry = false;
        self.last_loading = false;
    }

    /// One poll. Returns a human status line for CLI/GUI display.
    fn step(&mut self, cfg: &Config) -> String {
        if find_pid(&cfg.process_name).is_none() {
            self.clear();
            let support = support_line(None, plugin_installed(cfg));
            return format!("Waiting for {}...\n{support}", cfg.process_name);
        }
        // shortcut: no paused getter exists in the SDK. A telemetry file that
        // stops updating while the game lives reads as Paused, but only after
        // fresh telemetry was seen this session; a dead plugin also lands here.
        // Before any telemetry was seen, the first BOOT_LOADING_GRACE_SECS after
        // process detection reads as Loading; a missing plugin then falls back
        // to binary. Upgrade path: a verified paused native, clock-freeze
        // sampling, or disk-IO counters to split Loading from Paused.
        let fresh = fresh_telemetry(cfg);
        let live = fresh.is_some();
        let (details, state) = match fresh {
            Some((kind, speed)) => {
                self.seen_telemetry = true;
                self.last_loading = kind == Display::Loading;
                activity_text(Some(kind), speed)
            }
            None => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let boot_grace = self
                    .started_at
                    .map(|s| now.saturating_sub(s) < BOOT_LOADING_GRACE_SECS)
                    .unwrap_or(true);
                let kind = stale_display(self.seen_telemetry, self.last_loading, boot_grace);
                activity_text(Some(kind), None)
            }
        };
        let telemetry_status = support_line(
            live.then(|| match &state {
                Some(s) => format!("{details} · {s}"),
                None => details.clone(),
            }),
            !live && plugin_installed(cfg),
        );
        let running_status = format!("Running: Grand Theft Auto VI detected\n{telemetry_status}");
        let cache_key = format!("{}\n{}", details, state.as_deref().unwrap_or(""));
        if self.shown && self.shown_details.as_deref() == Some(cache_key.as_str()) {
            return running_status;
        }
        let started = *self.started_at.get_or_insert_with(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        });
        let mut activity = Activity::new()
            .activity_type(ActivityType::Playing)
            .details(details.as_str())
            .timestamps(Timestamps::new().start(started));
        if let Some(state) = &state {
            activity = activity.state(state);
        }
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
                self.shown_details = Some(cache_key);
                running_status
            }
            Err(e) => {
                self.client = None;
                self.shown = false;
                self.shown_details = None;
                format!("Failed to connect to Discord ({e}). Retrying automatically")
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--once") {
        let cfg = load_config();
        println!("{}", serde_json::json!({"running": find_pid(&cfg.process_name).is_some()}));
        return;
    }
    if !args.iter().any(|a| a == "--cli") {
        gui::run();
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
    fn parse_state_reads_vehicle_foot_and_loading() {
        assert_eq!(parse_state("vehicle\n"), Some(Display::Vehicle));
        assert_eq!(parse_state("vehicle\n87\n"), Some(Display::Vehicle));
        assert_eq!(parse_state("foot\n"), Some(Display::Foot));
        assert_eq!(parse_state("loading\n"), Some(Display::Loading));
        assert_eq!(parse_state("garbage"), None);
        assert_eq!(parse_state(""), None);
    }

    #[test]
    fn parse_speed_reads_second_line_within_sanity_range() {
        assert_eq!(parse_speed("vehicle\n87\n"), Some(87));
        assert_eq!(parse_speed("vehicle\n0\n"), Some(0));
        assert_eq!(parse_speed("foot\n"), None);
        assert_eq!(parse_speed("vehicle\ngarbage\n"), None);
        assert_eq!(parse_speed("vehicle\n9999\n"), None);
    }

    #[test]
    fn activity_text_formats_details_and_state() {
        assert_eq!(
            activity_text(Some(Display::Vehicle), Some(87)),
            ("Driving in Leonida".to_string(), Some("87 km/h".to_string()))
        );
        assert_eq!(
            activity_text(Some(Display::Vehicle), Some(0)),
            ("Driving in Leonida".to_string(), Some("Parked".to_string()))
        );
        assert_eq!(
            activity_text(Some(Display::Vehicle), None),
            ("Driving in Leonida".to_string(), None)
        );
        assert_eq!(
            activity_text(Some(Display::Foot), None),
            ("On foot in Leonida".to_string(), None)
        );
        assert_eq!(
            activity_text(Some(Display::Loading), None),
            ("Loading...".to_string(), None)
        );
        assert_eq!(
            activity_text(Some(Display::Paused), None),
            ("Game paused".to_string(), None)
        );
        assert_eq!(
            activity_text(None, None),
            ("Grand Theft Auto VI".to_string(), None)
        );
    }

    #[test]
    fn stale_display_prefers_loading_then_paused_then_boot_grace() {
        assert_eq!(stale_display(true, true, false), Display::Loading);
        assert_eq!(stale_display(true, false, true), Display::Paused);
        assert_eq!(stale_display(false, false, true), Display::Loading);
        assert_eq!(stale_display(false, false, false), Display::Binary);
    }

    #[test]
    fn candidate_dirs_order_exe_then_darner_then_local() {
        let dirs = candidate_dirs_from(
            r"D:\games\vodka-win64\vodka.exe",
            Some(PathBuf::from(r"D:\darner")),
            Some(PathBuf::from(r"C:\local")),
        );
        assert_eq!(
            dirs,
            vec![
                PathBuf::from(r"D:\games\vodka-win64\mods"),
                PathBuf::from(r"D:\darner\mods"),
                PathBuf::from(r"C:\local\darner\mods"),
                PathBuf::from(r"C:\local\victory\mods"),
            ]
        );
    }

    #[test]
    fn candidate_dirs_dedupes_and_skips_empty_exe() {
        let dirs = candidate_dirs_from(
            "",
            Some(PathBuf::from(r"C:\local\darner")),
            Some(PathBuf::from(r"C:\local")),
        );
        assert_eq!(dirs.len(), 2);
        assert_eq!(dirs[0], PathBuf::from(r"C:\local\darner\mods"));
    }

    #[test]
    fn support_line_reports_live_installed_or_missing() {
        assert_eq!(
            support_line(Some("Driving in Leonida · 87 km/h".to_string()), false),
            "Telemetry: Driving in Leonida · 87 km/h"
        );
        assert_eq!(
            support_line(None, true),
            "Telemetry: installed (waiting for game)"
        );
        assert_eq!(
            support_line(None, false),
            "Telemetry: not detected (ViceHook not found in mods)"
        );
    }

    #[test]
    fn config_defaults_minimize_to_tray_on() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(cfg.minimize_to_tray);
        assert_eq!(cfg.process_name, "game_scarlett_master.exe");
        let cfg: Config = serde_json::from_str(r#"{"minimize_to_tray":false}"#).unwrap();
        assert!(!cfg.minimize_to_tray);
    }

    #[test]
    fn find_pid_missing_process_is_none() {
        assert_eq!(find_pid("gta6rpc_definitely_not_running_9x7.exe"), None);
    }
}

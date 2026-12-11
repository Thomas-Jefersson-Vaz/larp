//! LARP Launcher: the settings, the start, the live log and the updates of a
//! Native K&M LARP package (the `Larp` folder of the project's release zips).
//!
//! It drives the package's own files and nothing else: `bin\launch.ps1` starts
//! the game (as `series-x.cmd` / `series-s.cmd` do), `game-dir.txt`,
//! `options.ini` and `user.env` hold the settings (the same lines a player
//! edits by hand), and `launcher.ini` keeps the launcher's own two choices.
//! Updates come from the project's GitHub releases: the UPDATE zip of the
//! package's channel (NVIDIA or AMD), checked against the SHA-256 GitHub gives
//! for the asset before anything is written; the player's files are never
//! touched by an update.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The project's releases.
const REPO: &str = "Thomas-Jefersson-Vaz/larp";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TITLE_EXE: &str = "game_scarlett_master.exe";
/// The player's files and folders in the package: no update writes them.
const KEEP: [&str; 10] = [
    "game-dir.txt",
    "options.ini",
    "user.env",
    "user.ps1",
    "controls.ini",
    "launcher.ini",
    "larp-launcher.json",
    "data",
    "cache",
    "logs",
];
/// The `user.env` lines the launcher owns (the rest of the file stays as written).
const ENV_HDR: &str = "LARP_HDR";
const ENV_MFG: &str = "LARP_MFG_UNLOCKER";
/// The LARP's own startup video (`bin\intro.mp4`): `0` turns it off.
const ENV_STARTUP_VIDEO: &str = "LARP_STARTUP_VIDEO";

struct AppState {
    game: Mutex<Option<Child>>,
    progress: Mutex<Progress>,
}

#[derive(Clone, Default, Serialize)]
struct Progress {
    active: bool,
    stage: String,
    done: u64,
    total: u64,
    error: Option<String>,
    finished: Option<String>,
}

// ---------------------------------------------------------------------------
// Where the package is.
// ---------------------------------------------------------------------------

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

fn is_package(dir: &Path) -> bool {
    dir.join("bin").join("launch.ps1").is_file()
}

#[derive(Default, Serialize, Deserialize)]
struct Config {
    package_dir: Option<String>,
}

fn config_path() -> PathBuf {
    exe_dir().join("larp-launcher.json")
}

fn load_config() -> Config {
    fs::read_to_string(config_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The package: the launcher's own folder, a `Larp` folder beside it, else the
/// one chosen before (kept in `larp-launcher.json` beside the launcher).
fn package_dir() -> Option<PathBuf> {
    let here = exe_dir();
    if is_package(&here) {
        return Some(here);
    }
    let beside = here.join("Larp");
    if is_package(&beside) {
        return Some(beside);
    }
    load_config().package_dir.map(PathBuf::from).filter(|p| is_package(p))
}

fn need_package() -> Result<PathBuf, String> {
    package_dir().ok_or_else(|| "Escolha a pasta Larp primeiro (a que tem series-x.cmd e a pasta bin).".to_owned())
}

/// Text of a file without a UTF-8 BOM; empty when missing.
fn read_text(path: &Path) -> String {
    let t = fs::read_to_string(path).unwrap_or_default();
    t.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(t)
}

fn game_dir(pkg: &Path) -> Option<String> {
    let t = read_text(&pkg.join("game-dir.txt"));
    let first = t.lines().next()?.trim().to_owned();
    (!first.is_empty()).then_some(first)
}

// ---------------------------------------------------------------------------
// `key = value` files.
// ---------------------------------------------------------------------------

/// The value of `key` in an ini (`;` and `#` start comments).
fn ini_get(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let t = line.split([';', '#']).next().unwrap_or("").trim();
        let (k, v) = t.split_once('=')?;
        k.trim().eq_ignore_ascii_case(key).then(|| v.trim().to_owned())
    })
}

/// `text` with `key = value` in place of its line (comments kept), or added.
fn ini_set(text: &str, key: &str, value: &str) -> String {
    let mut out = Vec::new();
    let mut done = false;
    for line in text.lines() {
        let t = line.trim_start();
        let is_key = !t.starts_with([';', '#'])
            && t.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key));
        if !is_key {
            out.push(line.to_owned());
        } else if !done {
            out.push(format!("{key} = {value}"));
            done = true;
        }
    }
    if !done {
        out.push(format!("{key} = {value}"));
    }
    out.join("\r\n") + "\r\n"
}

/// The value of `NAME=value` in `user.env` (comment lines skipped).
fn env_get(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let t = line.trim();
        if t.starts_with(['#', ';']) {
            return None;
        }
        let (k, v) = t.split_once('=')?;
        (k.trim() == name).then(|| v.trim().trim_matches(['"', '\'']).to_owned())
    })
}

/// `text` without its `NAME=` lines, then `NAME=value` added when `value` is given.
fn env_set(text: &str, name: &str, value: Option<&str>) -> String {
    let mut out: Vec<String> = text
        .lines()
        .filter(|line| {
            let t = line.trim();
            t.starts_with(['#', ';']) || t.split_once('=').is_none_or(|(k, _)| k.trim() != name)
        })
        .map(str::to_owned)
        .collect();
    if let Some(v) = value {
        out.push(format!("{name}={v}"));
    }
    out.join("\r\n") + "\r\n"
}

/// `user.env` with the startup video as the intro choice says: off is
/// `LARP_STARTUP_VIDEO=0`; on drops only an "off" line (a file named there stays).
fn startup_video_env(env: &str, intro: bool) -> String {
    let current = env_get(env, ENV_STARTUP_VIDEO);
    let is_off = current
        .as_deref()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
    match (intro, is_off) {
        (false, true) if current.as_deref() == Some("0") => env.to_owned(),
        (false, _) => env_set(env, ENV_STARTUP_VIDEO, Some("0")),
        (true, true) => env_set(env, ENV_STARTUP_VIDEO, None),
        (true, false) => env.to_owned(),
    }
}

/// Writes the intro choice into `user.env` (launch.ps1 clears the `LARP_*`
/// variables and reads them back from there), when it is not there yet.
fn sync_startup_video(pkg: &Path, intro: bool) -> Result<(), String> {
    let path = pkg.join("user.env");
    let env = read_text(&path);
    let next = startup_video_env(&env, intro);
    if next != env {
        fs::write(&path, next).map_err(|e| format!("Não consegui gravar user.env: {e}"))?;
    }
    Ok(())
}

fn on(v: Option<String>) -> bool {
    v.is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes" | "on"))
}

// ---------------------------------------------------------------------------
// The state the window shows.
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct State {
    launcher_version: &'static str,
    package_dir: Option<String>,
    game_dir: Option<String>,
    game_ok: bool,
    frame_rate: String,
    stream_budget: String,
    series_s: bool,
    intro: bool,
    hdr: bool,
    mfg: bool,
    build_line: String,
    installed_tag: Option<String>,
    channel: String,
    gpu: String,
    gpu_channel: Option<String>,
    has_full_runtime: bool,
}

/// The tag in BUILD.txt (`... tag v1.3.1-rc.4-kbm)`), if it names one.
fn installed_tag(build: &str) -> Option<String> {
    let at = build.find("tag v")?;
    let tag: String =
        build[at + 4..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
    (tag.len() > 1).then_some(tag)
}

/// The package's channel: AMD when its BUILD.txt says so, else NVIDIA.
fn channel_of(build: &str) -> &'static str {
    let first = build.lines().next().unwrap_or("");
    if first.contains("AMD") || first.contains("-amd-") {
        "amd"
    } else {
        "nvidia"
    }
}

fn tag_channel(tag: &str) -> &'static str {
    if tag.contains("-amd") {
        "amd"
    } else {
        "nvidia"
    }
}

/// The display adapters (read once: the query takes a second).
fn gpu_names() -> &'static str {
    static GPU: OnceLock<String> = OnceLock::new();
    GPU.get_or_init(|| {
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -notmatch 'Basic|Virtual|Remote' } | ForEach-Object Name) -join ' / '",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default()
    })
}

fn gpu_channel(gpu: &str) -> Option<String> {
    let g = gpu.to_ascii_lowercase();
    if g.contains("nvidia") || g.contains("geforce") || g.contains("rtx") {
        Some("nvidia".into())
    } else if g.contains("radeon") || g.contains("amd") {
        Some("amd".into())
    } else {
        None
    }
}

#[tauri::command]
async fn get_state() -> State {
    tauri::async_runtime::spawn_blocking(state_now).await.unwrap_or_else(|_| state_now())
}

fn state_now() -> State {
    let pkg = package_dir();
    let gpu = gpu_names().to_owned();
    let mut s = State {
        launcher_version: env!("CARGO_PKG_VERSION"),
        package_dir: pkg.as_ref().map(|p| p.display().to_string()),
        game_dir: None,
        game_ok: false,
        frame_rate: "60".into(),
        stream_budget: "default".into(),
        series_s: false,
        intro: false,
        hdr: false,
        mfg: false,
        build_line: String::new(),
        installed_tag: None,
        channel: "nvidia".into(),
        gpu_channel: gpu_channel(&gpu),
        gpu,
        has_full_runtime: false,
    };
    let Some(pkg) = pkg else {
        return s;
    };
    s.game_dir = game_dir(&pkg);
    s.game_ok = s.game_dir.as_ref().is_some_and(|d| Path::new(d).join(TITLE_EXE).is_file());
    let opt = read_text(&pkg.join("options.ini"));
    if let Some(v) = ini_get(&opt, "frame_rate") {
        s.frame_rate = v;
    }
    if let Some(v) = ini_get(&opt, "stream_budget") {
        s.stream_budget = v;
    }
    let prefs = read_text(&pkg.join("launcher.ini"));
    s.series_s = on(ini_get(&prefs, "series_s"));
    s.intro = on(ini_get(&prefs, "intro"));
    let env = read_text(&pkg.join("user.env"));
    s.hdr = on(env_get(&env, ENV_HDR));
    s.mfg = on(env_get(&env, ENV_MFG));
    let build = read_text(&pkg.join("BUILD.txt"));
    s.build_line = build.lines().next().unwrap_or("").trim().to_owned();
    s.installed_tag = installed_tag(&build);
    s.channel = channel_of(&build).into();
    s.has_full_runtime = pkg.join("bin").join("D3D12").is_dir();
    s
}

// ---------------------------------------------------------------------------
// Choosing folders, saving the settings.
// ---------------------------------------------------------------------------

#[tauri::command]
async fn pick_package_dir() -> Result<Option<String>, String> {
    let Some(dir) = rfd::AsyncFileDialog::new().set_title("A pasta Larp (com series-x.cmd e bin)").pick_folder().await
    else {
        return Ok(None);
    };
    let mut dir = dir.path().to_path_buf();
    if !is_package(&dir) && is_package(&dir.join("Larp")) {
        dir = dir.join("Larp");
    }
    if !is_package(&dir) {
        return Err(format!("{} não é uma pasta Larp: falta bin\\launch.ps1.", dir.display()));
    }
    let cfg = Config { package_dir: Some(dir.display().to_string()) };
    fs::write(config_path(), serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Não consegui gravar {}: {e}", config_path().display()))?;
    Ok(Some(dir.display().to_string()))
}

#[tauri::command]
async fn pick_game_dir() -> Result<Option<String>, String> {
    let pkg = need_package()?;
    let Some(dir) = rfd::AsyncFileDialog::new().set_title(format!("A pasta do jogo (com {TITLE_EXE})")).pick_folder().await
    else {
        return Ok(None);
    };
    let dir = dir.path().to_path_buf();
    if !dir.join(TITLE_EXE).is_file() {
        return Err(format!("{TITLE_EXE} não está em {}.", dir.display()));
    }
    fs::write(pkg.join("game-dir.txt"), format!("{}\r\n", dir.display()))
        .map_err(|e| format!("Não consegui gravar game-dir.txt: {e}"))?;
    Ok(Some(dir.display().to_string()))
}

#[derive(Deserialize)]
struct Settings {
    frame_rate: String,
    stream_budget: String,
    series_s: bool,
    intro: bool,
    hdr: bool,
    mfg: bool,
}

#[tauri::command]
fn save_settings(settings: Settings) -> Result<(), String> {
    let pkg = need_package()?;
    if !matches!(settings.frame_rate.as_str(), "30" | "40" | "60") {
        return Err("Quadros por segundo: 30, 40 ou 60.".into());
    }
    let budget = settings.stream_budget.trim().to_ascii_lowercase();
    let budget_ok = budget == "default"
        || (budget.len() <= 7 && !budget.starts_with('0') && budget.chars().all(|c| c.is_ascii_digit()) && !budget.is_empty());
    if !budget_ok {
        return Err("Orçamento de streaming: default ou um número de MB (como 3000).".into());
    }
    let write = |name: &str, text: String| {
        fs::write(pkg.join(name), text).map_err(|e| format!("Não consegui gravar {name}: {e}"))
    };
    let opt = read_text(&pkg.join("options.ini"));
    write("options.ini", ini_set(&ini_set(&opt, "frame_rate", &settings.frame_rate), "stream_budget", &budget))?;
    let prefs = read_text(&pkg.join("launcher.ini"));
    let flag = |b: bool| if b { "1" } else { "0" };
    write(
        "launcher.ini",
        ini_set(&ini_set(&prefs, "series_s", flag(settings.series_s)), "intro", flag(settings.intro)),
    )?;
    let env = read_text(&pkg.join("user.env"));
    let env = env_set(&env, ENV_HDR, settings.hdr.then_some("1"));
    let env = env_set(&env, ENV_MFG, settings.mfg.then_some("1"));
    let env = startup_video_env(&env, settings.intro);
    write("user.env", env)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Playing.
// ---------------------------------------------------------------------------

fn running(slot: &mut Option<Child>) -> Option<u32> {
    let child = slot.as_mut()?;
    match child.try_wait() {
        Ok(None) => Some(child.id()),
        _ => None,
    }
}

#[tauri::command]
fn play(state: tauri::State<AppState>) -> Result<(), String> {
    let pkg = need_package()?;
    let game = game_dir(&pkg).ok_or("Escolha a pasta do jogo primeiro.")?;
    if !Path::new(&game).join(TITLE_EXE).is_file() {
        return Err(format!("{TITLE_EXE} não está em {game}: escolha a pasta do jogo de novo."));
    }
    if state.progress.lock().unwrap_or_else(|e| e.into_inner()).active {
        return Err("Uma atualização está em andamento.".into());
    }
    let mut slot = state.game.lock().unwrap_or_else(|e| e.into_inner());
    if running(&mut slot).is_some() {
        return Err("O jogo já está rodando.".into());
    }
    let prefs = read_text(&pkg.join("launcher.ini"));
    let intro = on(ini_get(&prefs, "intro"));
    // Both videos follow the choice: the title's (-skipToIIS) and the LARP's intro.mp4.
    sync_startup_video(&pkg, intro)?;
    let logs = pkg.join("logs");
    fs::create_dir_all(&logs).map_err(|e| format!("Não consegui criar logs: {e}"))?;
    // What launch.ps1 itself prints (its errors, as a missing game-dir.txt).
    let out = File::create(logs.join("launcher-run.txt")).map_err(|e| format!("logs\\launcher-run.txt: {e}"))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(pkg.join("bin").join("launch.ps1"));
    if on(ini_get(&prefs, "series_s")) {
        cmd.arg("-SeriesS");
    }
    if intro {
        cmd.arg("-Intro");
    }
    cmd.current_dir(&pkg)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .creation_flags(CREATE_NO_WINDOW);
    *slot = Some(cmd.spawn().map_err(|e| format!("Não consegui iniciar o PowerShell: {e}"))?);
    Ok(())
}

#[tauri::command]
fn stop(state: tauri::State<AppState>) -> Result<(), String> {
    let mut slot = state.game.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pid) = running(&mut slot) else {
        return Ok(());
    };
    // The PowerShell started here and what it started (larp.exe, the game).
    Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("taskkill: {e}"))?;
    if let Some(c) = slot.as_mut() {
        let _ = c.wait();
    }
    Ok(())
}

#[derive(Serialize)]
struct Status {
    running: bool,
    log_name: String,
    log: String,
}

/// The last `max` bytes of a file, from a line start, without ANSI colours.
fn tail(path: &Path, max: u64) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let from = len.saturating_sub(max);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if from > 0 {
        if let Some(nl) = text.find('\n') {
            text.drain(..=nl);
        }
    }
    Some(strip_ansi(&text))
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for d in chars.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[tauri::command]
fn status(state: tauri::State<AppState>) -> Status {
    let is_running = running(&mut state.game.lock().unwrap_or_else(|e| e.into_inner())).is_some();
    let Some(pkg) = package_dir() else {
        return Status { running: false, log_name: String::new(), log: String::new() };
    };
    let logs = pkg.join("logs");
    // While the game runs its detailed log is play.log.err; after, launch.ps1 folds it into play.log.
    let names: &[&str] =
        if is_running { &["play.log.err", "play.log", "launcher-run.txt"] } else { &["play.log", "launcher-run.txt"] };
    for name in names {
        if let Some(t) = tail(&logs.join(name), 96 * 1024).filter(|t| !t.trim().is_empty()) {
            return Status { running: is_running, log_name: format!("logs\\{name}"), log: t };
        }
    }
    Status { running: is_running, log_name: String::new(), log: String::new() }
}

#[tauri::command]
fn open_folder(which: String) -> Result<(), String> {
    let pkg = need_package()?;
    let dir = match which.as_str() {
        "logs" => pkg.join("logs"),
        "data" => pkg.join("data"),
        "game" => PathBuf::from(game_dir(&pkg).ok_or("Sem pasta do jogo.")?),
        _ => pkg,
    };
    fs::create_dir_all(&dir).ok();
    Command::new("explorer.exe").arg(&dir).spawn().map_err(|e| format!("explorer: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Updates from the project's GitHub releases.
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
struct AssetInfo {
    name: String,
    size: u64,
    url: String,
    digest: Option<String>,
}

#[derive(Clone, Serialize)]
struct ReleaseInfo {
    tag: String,
    name: String,
    prerelease: bool,
    published: String,
    notes: String,
    page: String,
    channel: String,
    update: Option<AssetInfo>,
    full: Option<AssetInfo>,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .user_agent(concat!("larp-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn fetch_releases() -> Result<Vec<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=40");
    let v: serde_json::Value = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub não respondeu: {e}"))?
        .into_json()
        .map_err(|e| format!("Resposta do GitHub inválida: {e}"))?;
    let list = v.as_array().ok_or("Resposta do GitHub inválida (não é uma lista).")?;
    let s = |r: &serde_json::Value, k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
    let mut out = Vec::new();
    for r in list {
        if r.get("draft").and_then(|d| d.as_bool()).unwrap_or(false) {
            continue;
        }
        let tag = s(r, "tag_name");
        // Only this project's Native K&M packages.
        if !tag.ends_with("-kbm") {
            continue;
        }
        let assets: Vec<AssetInfo> = r
            .get("assets")
            .and_then(|a| a.as_array())
            .map(|a| {
                a.iter()
                    .map(|x| AssetInfo {
                        name: s(x, "name"),
                        size: x.get("size").and_then(|n| n.as_u64()).unwrap_or(0),
                        url: s(x, "browser_download_url"),
                        digest: x.get("digest").and_then(|d| d.as_str()).map(str::to_owned),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pick = |kind: &str| assets.iter().find(|a| a.name.ends_with(".zip") && a.name.contains(kind)).cloned();
        out.push(ReleaseInfo {
            channel: tag_channel(&tag).into(),
            name: s(r, "name"),
            prerelease: r.get("prerelease").and_then(|p| p.as_bool()).unwrap_or(false),
            published: s(r, "published_at"),
            notes: s(r, "body"),
            page: s(r, "html_url"),
            update: pick("UPDATE"),
            full: pick("FULL"),
            tag,
        });
    }
    out.sort_by(|a, b| b.published.cmp(&a.published));
    Ok(out)
}

#[tauri::command]
async fn check_updates() -> Result<Vec<ReleaseInfo>, String> {
    tauri::async_runtime::spawn_blocking(fetch_releases).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn update_progress(state: tauri::State<AppState>) -> Progress {
    state.progress.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
fn install_update(app: tauri::AppHandle, state: tauri::State<AppState>, tag: String) -> Result<(), String> {
    use tauri::Manager;
    let pkg = need_package()?;
    if running(&mut state.game.lock().unwrap_or_else(|e| e.into_inner())).is_some() {
        return Err("Feche o jogo antes de atualizar.".into());
    }
    if !pkg.join("bin").join("D3D12").is_dir() {
        return Err("Esta pasta não tem bin\\D3D12: o zip UPDATE não a traz. Instale o zip FULL do release numa pasta nova.".into());
    }
    {
        let mut p = state.progress.lock().unwrap_or_else(|e| e.into_inner());
        if p.active {
            return Err("Uma atualização já está em andamento.".into());
        }
        *p = Progress { active: true, stage: "Procurando o release".into(), ..Progress::default() };
    }
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let set = |f: &dyn Fn(&mut Progress)| f(&mut st.progress.lock().unwrap_or_else(|e| e.into_inner()));
        let result = run_update(&pkg, &tag, &set);
        set(&|p| {
            p.active = false;
            match &result {
                Ok(()) => p.finished = Some(tag.clone()),
                Err(e) => p.error = Some(e.clone()),
            }
        });
    });
    Ok(())
}

fn run_update(pkg: &Path, tag: &str, set: &dyn Fn(&dyn Fn(&mut Progress))) -> Result<(), String> {
    let releases = fetch_releases()?;
    let rel = releases.iter().find(|r| r.tag == tag).ok_or(format!("Release {tag} não encontrado."))?;
    let asset = rel.update.clone().ok_or(format!("O release {tag} não tem zip UPDATE."))?;
    let want = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .ok_or("O GitHub não deu o SHA-256 deste arquivo: atualização recusada.")?;
    let work = pkg.join(".launcher-update");
    fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let zip_path = work.join(&asset.name);
    let part = work.join(format!("{}.part", asset.name));

    // Download, hashing as it comes.
    set(&|p| {
        p.stage = format!("Baixando {}", asset.name);
        p.total = asset.size;
        p.done = 0;
    });
    let resp = agent().get(&asset.url).call().map_err(|e| format!("Download falhou: {e}"))?;
    let mut reader = resp.into_reader();
    let mut file = File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Download interrompido: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Gravação falhou: {e}"))?;
        done += n as u64;
        set(&|p| p.done = done);
    }
    drop(file);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != want {
        let _ = fs::remove_file(&part);
        return Err(format!("SHA-256 não confere (esperado {want}, recebido {got}): nada foi instalado."));
    }
    fs::rename(&part, &zip_path).map_err(|e| e.to_string())?;

    // Extract `Larp/...` over the package, the player's files left out.
    set(&|p| {
        p.stage = "Instalando".into();
        p.done = 0;
        p.total = 0;
    });
    let mut zip = zip::ZipArchive::new(File::open(&zip_path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Zip inválido: {e}"))?;
    let total = zip.len() as u64;
    set(&|p| p.total = total);
    let exe = pkg.join("bin").join("larp.exe");
    if exe.is_file() {
        fs::copy(&exe, pkg.join("bin").join("larp.exe.before-update.bak"))
            .map_err(|e| format!("Backup do larp.exe falhou: {e}"))?;
    }
    // The launcher itself may be in the zip (Larp\larp-launcher.exe) and running from that very path.
    let me = std::env::current_exe().ok().and_then(|p| fs::canonicalize(p).ok());
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        set(&|p| p.done = i as u64 + 1);
        let Some(path) = entry.enclosed_name() else {
            return Err(format!("Caminho inválido no zip: {}", entry.name()));
        };
        let mut parts = path.components();
        let Some(first) = parts.next() else { continue };
        if first.as_os_str() != "Larp" {
            continue; // INSTALL-UPDATE.txt and the like, beside the folder
        }
        let rel: PathBuf = parts.collect();
        let Some(top) = rel.components().next() else { continue };
        let top = top.as_os_str().to_string_lossy().to_ascii_lowercase();
        if KEEP.contains(&top.as_str()) {
            continue;
        }
        let target = pkg.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let aside = move_aside_if_self(&target, me.as_deref())?;
        let written = File::create(&target).and_then(|mut out| std::io::copy(&mut entry, &mut out));
        if let Err(e) = written {
            if let Some(old) = aside {
                let _ = fs::remove_file(&target);
                let _ = fs::rename(&old, &target);
            }
            return Err(format!("{}: {e}", target.display()));
        }
    }
    drop(zip);
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir(&work);
    Ok(())
}

/// `<exe>.old`: where a running launcher's own exe goes while an update writes the new one.
fn old_exe(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

/// Windows refuses to overwrite a running exe but lets it be renamed: when `target` is the launcher
/// itself (`me`, canonical), it moves to `<target>.old` (removed at the next start) and `Some(old)`
/// says where, so a failed write can put it back. Any other file: `None`, nothing moves.
fn move_aside_if_self(target: &Path, me: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let (Some(me), Ok(t)) = (me, fs::canonicalize(target)) else { return Ok(None) };
    if t != me {
        return Ok(None);
    }
    let old = old_exe(target);
    let _ = fs::remove_file(&old);
    fs::rename(target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(Some(old))
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    // Only the project's own pages.
    if !url.starts_with(&format!("https://github.com/{REPO}/")) {
        return Err("Endereço fora do projeto.".into());
    }
    Command::new("explorer.exe").arg(url).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    // What an update moved aside last time (see `move_aside_if_self`); still in use: it stays for now.
    if let Ok(me) = std::env::current_exe() {
        let _ = fs::remove_file(old_exe(&me));
    }
    // The adapter query starts now, so the first state is quick.
    std::thread::spawn(|| {
        gpu_names();
    });
    tauri::Builder::default()
        .manage(AppState { game: Mutex::new(None), progress: Mutex::new(Progress::default()) })
        .invoke_handler(tauri::generate_handler![
            get_state,
            pick_package_dir,
            pick_game_dir,
            save_settings,
            play,
            stop,
            status,
            open_folder,
            check_updates,
            update_progress,
            install_update,
            open_url
        ])
        .run(tauri::generate_context!())
        .expect("the launcher's window");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_set_replaces_in_place_and_keeps_comments() {
        let t = "; frames\r\nframe_rate = 60\r\n; budget\r\nstream_budget = default\r\n";
        let s = ini_set(t, "frame_rate", "40");
        assert_eq!(s, "; frames\r\nframe_rate = 40\r\n; budget\r\nstream_budget = default\r\n");
        assert_eq!(ini_get(&s, "frame_rate").as_deref(), Some("40"));
        assert_eq!(ini_get("; frame_rate = 30\r\n", "frame_rate"), None, "a comment is not a value");
        assert!(ini_set("", "series_s", "1").contains("series_s = 1"));
    }

    #[test]
    fn env_set_keeps_other_lines() {
        let t = "# note\r\nLARP_RESIDENCY_ALIAS_POOL=1\r\nLARP_HDR=1\r\n";
        let off = env_set(t, ENV_HDR, None);
        assert_eq!(off, "# note\r\nLARP_RESIDENCY_ALIAS_POOL=1\r\n");
        let on_ = env_set(&off, ENV_MFG, Some("1"));
        assert_eq!(env_get(&on_, ENV_MFG).as_deref(), Some("1"));
        assert_eq!(env_get(&on_, "LARP_RESIDENCY_ALIAS_POOL").as_deref(), Some("1"));
        assert_eq!(env_get("# LARP_HDR=1\r\n", ENV_HDR), None);
    }

    #[test]
    fn intro_choice_sets_the_startup_video() {
        let base = "LARP_HDR=1\r\n";
        let off = startup_video_env(base, false);
        assert_eq!(env_get(&off, ENV_STARTUP_VIDEO).as_deref(), Some("0"));
        assert_eq!(startup_video_env(&off, false), off, "already off: unchanged");
        let on_ = startup_video_env(&off, true);
        assert_eq!(env_get(&on_, ENV_STARTUP_VIDEO), None);
        assert_eq!(env_get(&on_, ENV_HDR).as_deref(), Some("1"));
        let named = "LARP_STARTUP_VIDEO=D:\\v.mp4\r\n";
        assert_eq!(startup_video_env(named, true), named, "a file named there stays");
        assert_eq!(env_get(&startup_video_env(named, false), ENV_STARTUP_VIDEO).as_deref(), Some("0"));
    }

    #[test]
    fn build_txt_gives_tag_and_channel() {
        let nv = "UNOFFICIAL Community Test Build: v1.3.1-rc.4-kbm (commit ad40dfb1) - Windows NVIDIA (UPDATE) - GPL\nSource: x (branch b, tag v1.3.1-rc.4-kbm)\n";
        assert_eq!(installed_tag(nv).as_deref(), Some("v1.3.1-rc.4-kbm"));
        assert_eq!(channel_of(nv), "nvidia");
        let amd = "UNOFFICIAL Community Test Build: v1.3.1-amd-rc.4-kbm (commit 191dfdb6) - Windows AMD (FULL)\nSource: x (tag v1.3.1-amd-rc.4-kbm)\n";
        assert_eq!(channel_of(amd), "amd");
        assert_eq!(installed_tag("local test build").as_deref(), None);
        assert_eq!(tag_channel("v1.3.1-amd-rc.4-kbm"), "amd");
        assert_eq!(tag_channel("v1.3.1-rc.4-kbm"), "nvidia");
    }

    #[test]
    fn only_the_running_exe_moves_aside() {
        let dir = std::env::temp_dir().join(format!("larp-launcher-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (me, other) = (dir.join("larp-launcher.exe"), dir.join("options.ini"));
        fs::write(&me, b"old launcher").unwrap();
        fs::write(&other, b"x").unwrap();
        let canon = fs::canonicalize(&me).unwrap();
        assert_eq!(move_aside_if_self(&other, Some(&canon)).unwrap(), None);
        assert_eq!(move_aside_if_self(&dir.join("missing.exe"), Some(&canon)).unwrap(), None);
        assert_eq!(move_aside_if_self(&me, None).unwrap(), None);
        assert!(other.is_file() && me.is_file());
        fs::write(old_exe(&me), b"from an earlier update").unwrap();
        let old = move_aside_if_self(&me, Some(&canon)).unwrap();
        assert_eq!(old.as_deref(), Some(old_exe(&me).as_path()));
        assert!(!me.exists());
        assert_eq!(fs::read(old_exe(&me)).unwrap(), b"old launcher");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ansi_colours_go() {
        assert_eq!(strip_ansi("\u{1b}[2m2026\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m x"), "2026  INFO x");
    }
}

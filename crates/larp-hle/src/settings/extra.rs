//! The new look's rows for what the layer reads at its start from
//! elsewhere than the settings file: the start options kept in the menu's
//! own file (read by `larp run` before the title starts, the environment
//! and the command line going first), the mouse and camera lines of
//! `controls.ini` (read by `crate::modules::gameinput`), and NVIDIA's
//! shader heap (read at the start, set by `larp nv-profile` as
//! Administrator).

use std::sync::Mutex;

use crate::modules::gameinput::mouse;

use super::State;
use super::menu;

/// Where a start option is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Store {
    /// The menu's own file, by its key.
    Menu,
    /// `controls.ini`, by its key.
    Controls,
}

/// A row the layer takes at its next start.
pub(super) struct Start {
    pub(super) key: &'static str,
    pub(super) store: Store,
    /// Its values as kept and the message key of each one's name (or the
    /// name itself when it has no key); the first is the default.
    pub(super) values: &'static [(&'static str, &'static str)],
    /// The variable or option of the command line that goes first.
    pub(super) first: Option<&'static str>,
}

const OFF_ON: &[(&str, &str)] = &[("0", "menu.choice.off"), ("1", "menu.choice.on")];
const ON_OFF: &[(&str, &str)] = &[("1", "menu.choice.on"), ("0", "menu.choice.off")];

/// Every start option, by its key in `LAYOUT` (`+key`).
pub(super) const STARTS: &[Start] = &[
    Start {
        key: "vehicle_auto_center",
        store: Store::Controls,
        values: &[("1", "menu.choice.on"), ("auto", "menu.choice.auto"), ("0", "menu.choice.off")],
        first: Some("LARP_VEHICLE_AUTO_CENTER"),
    },
    Start {
        key: "sensitivity",
        store: Store::Controls,
        values: &[("1", "1"), ("0.25", "0.25"), ("0.5", "0.5"), ("0.75", "0.75"), ("1.25", "1.25"), ("1.5", "1.5"), ("2", "2"), ("3", "3")],
        first: Some("LARP_MOUSE_SENS"),
    },
    Start { key: "invert_y", store: Store::Controls, values: OFF_ON, first: Some("LARP_MOUSE_INVERT_Y") },
    Start { key: "wheel_invert", store: Store::Controls, values: OFF_ON, first: Some("LARP_WHEEL_SCROLL_INVERT") },
    Start {
        key: "controls",
        store: Store::Menu,
        values: &[("auto", "menu.choice.auto"), ("mnk", "look.controls.mnk"), ("pad", "look.controls.pad")],
        first: Some("LARP_CONTROLS"),
    },
    Start {
        key: "prompts",
        store: Store::Menu,
        values: &[("auto", "menu.choice.auto"), ("xbox", "Xbox"), ("playstation", "PlayStation"), ("keys", "look.prompts.keys")],
        first: Some("LARP_PROMPTS"),
    },
    Start {
        key: "ds_triggers",
        store: Store::Menu,
        values: &[("auto", "menu.choice.auto"), ("1", "menu.choice.on"), ("0", "menu.choice.off")],
        first: Some("LARP_DS_TRIGGERS"),
    },
    Start {
        key: "ds_trigger_strength",
        store: Store::Menu,
        values: &[
            ("strong", "look.intensity.strong"),
            ("medium", "look.intensity.medium"),
            ("weak", "look.intensity.weak"),
            ("off", "menu.choice.off"),
        ],
        first: Some("LARP_DS_TRIGGER_STRENGTH"),
    },
    Start {
        key: "ds_lightbar",
        store: Store::Menu,
        values: &[
            ("dynamic", "look.lightbar.dynamic"),
            ("off", "menu.choice.off"),
            ("blue", "look.lightbar.blue"),
            ("red", "look.lightbar.red"),
            ("amber", "look.lightbar.amber"),
            ("magenta", "look.lightbar.magenta"),
            ("white", "look.lightbar.white"),
        ],
        first: Some("LARP_DS_LIGHTBAR"),
    },
    Start {
        key: "ds_haptics",
        store: Store::Menu,
        values: &[("auto", "menu.choice.auto"), ("1", "menu.choice.on"), ("0", "menu.choice.off")],
        first: Some("LARP_DS_HAPTICS"),
    },
    Start {
        key: "haptics_gain",
        store: Store::Menu,
        values: &[
            ("8", "+8 dB"),
            ("0", "0 dB"),
            ("4", "+4 dB"),
            ("6", "+6 dB"),
            ("10", "+10 dB"),
            ("12", "+12 dB"),
            ("14", "+14 dB"),
        ],
        first: Some("LARP_HAPTICS_GAIN_DB"),
    },
    Start { key: "mfg_unlocker", store: Store::Menu, values: OFF_ON, first: Some("LARP_MFG_UNLOCKER") },
    Start {
        key: "fg_backend",
        store: Store::Menu,
        values: &[("ngx", "look.fg_backend.larp"), ("streamline", "Streamline")],
        first: Some("LARP_FG_BACKEND"),
    },
    Start {
        key: "perf_overlay",
        store: Store::Menu,
        values: &[("0", "menu.choice.off"), ("mini", "look.perf.small"), ("1", "look.perf.medium")],
        first: Some("LARP_PERF_OVERLAY"),
    },
    Start { key: "advisor", store: Store::Menu, values: ON_OFF, first: Some("LARP_NO_ADVISOR") },
    Start {
        key: "panel_shown",
        store: Store::Menu,
        values: &[("0", "menu.choice.off"), ("mini", "look.perf.small"), ("1", "look.perf.medium")],
        first: None,
    },
    Start {
        key: "panel_scale",
        store: Store::Menu,
        values: &[("50", "50%"), ("60", "60%"), ("70", "70%"), ("80", "80%"), ("90", "90%"), ("100", "100%"), ("110", "110%"), ("120", "120%"), ("130", "130%"), ("140", "140%"), ("150", "150%")],
        first: Some("LARP_PANEL_SCALE"),
    },
    Start {
        key: "panel_corner",
        store: Store::Menu,
        values: &[
            ("top-left", "look.corner.top_left"),
            ("top-right", "look.corner.top_right"),
            ("bottom-left", "look.corner.bottom_left"),
            ("bottom-right", "look.corner.bottom_right"),
        ],
        first: Some("LARP_PANEL_CORNER"),
    },
    Start {
        key: "panel_opacity",
        store: Store::Menu,
        values: &[("50", "50%"), ("0", "0%"), ("25", "25%"), ("75", "75%"), ("100", "100%")],
        first: Some("LARP_PANEL_OPACITY"),
    },
    Start {
        key: "panel_color",
        store: Store::Menu,
        values: &[("black", "look.color.black"), ("plum", "look.color.plum"), ("graphite", "look.color.graphite"), ("navy", "look.color.navy"), ("petrol", "look.color.petrol"), ("forest", "look.color.forest"), ("wine", "look.color.wine"), ("violet", "look.color.violet"), ("brown", "look.color.brown"), ("midnight", "look.color.midnight")],
        first: Some("LARP_PANEL_COLOR"),
    },
    Start { key: "panel_small_detail", store: Store::Menu, values: ON_OFF, first: Some("LARP_PANEL_SMALL_DETAIL") },
    Start {
        key: "display_mode",
        store: Store::Menu,
        values: &[("windowed", "look.display.windowed"), ("borderless", "look.display.borderless")],
        first: Some("LARP_DISPLAY_MODE"),
    },
    Start { key: "stretch", store: Store::Menu, values: OFF_ON, first: Some("LARP_STRETCH") },
    Start {
        key: "stream_budget",
        store: Store::Menu,
        values: &[("", "menu.value.default"), ("2000", "2000 MB"), ("3000", "3000 MB"), ("4000", "4000 MB"), ("5000", "5000 MB"), ("6000", "6000 MB")],
        first: Some("--stream-budget"),
    },
    Start {
        key: "card_budget",
        store: Store::Menu,
        values: &[("", "menu.value.default"), ("4096", "4096 MB"), ("6144", "6144 MB"), ("8192", "8192 MB"), ("10240", "10240 MB"), ("12288", "12288 MB")],
        first: Some("--card-budget"),
    },
    Start {
        key: "graphics_preset",
        store: Store::Menu,
        values: PRESET_TIERS,
        first: None,
    },
    Start { key: "group_lighting", store: Store::Menu, values: GROUP_TIERS, first: None },
    Start { key: "group_shadows", store: Store::Menu, values: GROUP_TIERS, first: None },
    Start { key: "group_reflections", store: Store::Menu, values: GROUP_TIERS, first: None },
    Start { key: "group_water_volumetrics", store: Store::Menu, values: GROUP_TIERS, first: None },
    Start { key: "group_textures", store: Store::Menu, values: GROUP_TIERS, first: None },
    Start { key: "group_world", store: Store::Menu, values: GROUP_TIERS, first: None },
];

const PRESET_TIERS: &[(&str, &str)] = &[
    ("ultra_low", "look.preset.ultra_low"),
    ("low", "menu.choice.low"),
    ("medium", "menu.choice.medium"),
    ("high", "menu.choice.high"),
    ("ultra", "menu.choice.ultra"),
    ("restore", "look.preset.performance.restore"),
];

const GROUP_TIERS: &[(&str, &str)] = &[
    ("default", "menu.value.default"),
    ("ultra_low", "look.preset.ultra_low"),
    ("low", "menu.choice.low"),
    ("medium", "menu.choice.medium"),
    ("high", "menu.choice.high"),
    ("ultra", "menu.choice.ultra"),
];

pub(super) fn start(key: &str) -> Option<usize> {
    STARTS.iter().position(|s| s.key == key)
}

/// A value's name as shown.
pub(super) fn name(text: &'static str) -> &'static str {
    larp_core::i18n::lookup(text).unwrap_or(text)
}

/// `key`'s value in the `controls.ini` at `path`, decoded as the game reads
/// it (UTF-16 or a code page too).
#[cfg(test)]
fn controls_value_at(path: &std::path::Path, key: &str) -> Option<String> {
    controls_value_in(&mouse::decode_controls(&std::fs::read(path).ok()?), key)
}

/// `key`'s value in a `controls.ini` text as the game reads it
/// (`crate::modules::gameinput::mouse`): its last line, empty values and a
/// byte order mark skipped.
#[cfg(test)]
fn controls_value_in(text: &str, key: &str) -> Option<String> {
    mouse::parse_ini_text(text).remove(&key.to_ascii_lowercase())
}

/// `key = to` in the `controls.ini` at `path`, decoded as the game reads it
/// (UTF-16 or a code page too). A file that is there but cannot be read is
/// left as it is: written from nothing, it would lose every other line.
#[cfg(test)]
fn set_controls_value_at(path: &std::path::Path, key: &str, to: &str) -> std::io::Result<()> {
    let text = match std::fs::read(path) {
        Ok(bytes) => mouse::decode_controls(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            tracing::warn!(path = %path.display(), %e, "controls.ini not read, so not written");
            return Err(e);
        }
    };
    let mut found = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            let k = l.split([';', '#']).next().unwrap_or("").split_once('=').map(|(k, _)| k.trim().to_owned());
            // (A byte order mark before the first key is kept, not taken as part of it.)
            if k.is_some_and(|k| k.trim_start_matches('\u{FEFF}').eq_ignore_ascii_case(key)) {
                found = true;
                let bom = if l.starts_with('\u{FEFF}') { "\u{FEFF}" } else { "" };
                format!("{bom}{key} = {to}")
            } else {
                l.to_owned()
            }
        })
        .collect();
    if !found {
        out.push(format!("{key} = {to}"));
    }
    std::fs::write(path, out.join("\r\n") + "\r\n")
}

/// Matches a numeric sensitivity (e.g. `1.50` from `mouse::look_sensitivity()`)
/// against `Start::values` (e.g. `"1.5"`), returning the closest option index.
fn sensitivity_value_index(values: &[(&str, &str)], sens: f32) -> usize {
    values
        .iter()
        .enumerate()
        .filter_map(|(idx, (v, _))| v.parse::<f32>().ok().map(|n| (idx, (n - sens).abs())))
        .min_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .map_or(0, |(idx, _)| idx)
}

fn current_controls_index(o: &Start) -> usize {
    match o.key {
        "sensitivity" => sensitivity_value_index(o.values, mouse::look_sensitivity()),
        "invert_y" => {
            let wanted = if mouse::look_invert_y() { "1" } else { "0" };
            o.values.iter().position(|(v, _)| *v == wanted).unwrap_or(0)
        }
        "wheel_invert" => {
            let wanted = if mouse::wheel_invert() { "1" } else { "0" };
            o.values.iter().position(|(v, _)| *v == wanted).unwrap_or(0)
        }
        "vehicle_auto_center" => {
            let wanted = mouse::vehicle_auto_center_mode().ini_value();
            o.values.iter().position(|(v, _)| *v == wanted).unwrap_or(0)
        }
        _ => default_of(o),
    }
}

/// The index of a start option's value as kept (0, the default, when not kept).
pub(super) fn current(s: &State, i: usize) -> usize {
    let o = &STARTS[i];
    if o.key == "graphics_preset" {
        if let Some(v) = menu::value(s, o.key)
            && let Some(idx) = o.values[..5].iter().position(|(k, _)| *k == v)
        {
            return idx;
        }
        return if performance_backup_available(s) { 5 } else { 2 };
    }
    if let Some(rows) = group_rows(o.key) {
        return group_current_index(s, o, rows);
    }
    if o.key == "panel_shown" {
        // (What shows now: F9 changes it too.)
        return larp_gpu::overlay::perf::size() as usize;
    }
    match o.store {
        Store::Menu => menu::value(s, o.key)
            .and_then(|k| o.values.iter().position(|(v, _)| *v == k))
            .unwrap_or_else(|| default_of(o)),
        Store::Controls => current_controls_index(o),
    }
}

/// The value an option has when the file has none: the first, but for the panels' size, whose
/// default (100 %) is in the middle so that smaller sizes come before it.
fn default_of(o: &Start) -> usize {
    if o.key == "panel_scale" { o.values.iter().position(|(v, _)| *v == "100").unwrap_or(0) } else { 0 }
}

/// Whether what goes first (the environment, the command line) fixes the option.
pub(super) fn fixed(i: usize) -> bool {
    match STARTS[i].first {
        Some(first) if first.starts_with("--") => std::env::args().any(|a| a == first || a.starts_with(&format!("{first}="))),
        Some(var) => env_chooses(std::env::var_os(var).as_deref()) && !SET_BY_MENU.lock().unwrap_or_else(|e| e.into_inner()).contains(&var),
        None => false,
    }
}

/// Whether a start option's variable, of the value `value`, chooses for it:
/// set and not blank. Every reader of these variables takes a blank value
/// (cmd keeps the space of `set LARP_CONTROLS= && ...`) as unset, so it
/// neither fixes the option here nor keeps `larp run` from taking the
/// menu's choice.
pub fn env_chooses(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.to_string_lossy().trim().is_empty())
}

/// The variables `larp run` set from the menu's file (not fixed by the user).
static SET_BY_MENU: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Notes that `var` was set from the menu's file at the start.
pub fn set_by_menu(var: &'static str) {
    SET_BY_MENU.lock().unwrap_or_else(|e| e.into_inner()).push(var);
}

/// A start option set to its value `to` and kept.
pub(super) fn set(s: &mut State, i: usize, to: usize) {
    let o = &STARTS[i];
    if o.key == "graphics_preset" {
        if to >= 5 {
            restore_graphics_preset(s);
        } else {
            apply_graphics_preset(s, to);
        }
        return;
    }
    if let Some(rows) = group_rows(o.key) {
        apply_group_tier(s, o, rows, to);
        return;
    }
    let value = o.values[to].0;
    if o.key == "panel_shown" {
        // At once and not kept: the panel at the start is `perf_overlay`'s.
        larp_gpu::overlay::perf::set_size(larp_gpu::overlay::perf::Size::of(to as u32));
        println!("settings       menu: panel_shown -> {}", name(o.values[to].1));
        return;
    }
    match o.store {
        Store::Menu => menu::set_value(s, o.key, (to != default_of(o) && !value.is_empty()).then_some(value)),
        Store::Controls => {
            let res = match o.key {
                "sensitivity" => value
                    .parse::<f32>()
                    .map_err(|e| e.to_string())
                    .and_then(mouse::set_sensitivity),
                "invert_y" => mouse::set_invert_y(value == "1"),
                "wheel_invert" => mouse::set_wheel_invert(value == "1"),
                "vehicle_auto_center" => mouse::AutoCenterMode::parse(value)
                    .ok_or_else(|| format!("invalid auto-center mode: {value}"))
                    .and_then(mouse::set_vehicle_auto_center_mode),
                other => Err(format!("unknown controls option: {other}")),
            };
            if let Err(e) = res {
                println!("settings       menu: controls.ini not written ({e})");
            }
            let now = o.key != "vehicle_auto_center" || crate::vehicle::auto_center_hook_active();
            println!(
                "settings       menu: {} -> {}{}",
                o.key,
                name(o.values[to].1),
                if now { "" } else { " at the next start" }
            );
            return;
        }
    }
    if o.key.starts_with("panel_") {
        // At once: the panels read it at their next painting.
        larp_gpu::overlay::panels::set(o.key, value);
        println!("settings       menu: {} -> {}", o.key, name(o.values[to].1));
        return;
    }
    if o.key == "display_mode" {
        // Also at once, as Alt+Enter does.
        let now = larp_gpu::set_borderless(value == "borderless");
        println!("settings       menu: display_mode -> {}{}", name(o.values[to].1), if now { "" } else { " at the next start" });
        return;
    }
    if o.key == "ds_trigger_strength" {
        crate::modules::gameinput::set_dualsense_trigger_intensity(value);
        println!("settings       menu: ds_trigger_strength -> {}", name(o.values[to].1));
        return;
    }
    if o.key == "ds_lightbar" {
        crate::modules::gameinput::set_dualsense_lightbar((value != "dynamic").then_some(value));
        println!("settings       menu: ds_lightbar -> {}", name(o.values[to].1));
        return;
    }
    if o.key == "ds_haptics" {
        let now = crate::modules::gameinput::set_dualsense_haptics(value);
        println!(
            "settings       menu: ds_haptics -> {}{}",
            name(o.values[to].1),
            if now { "" } else { " at the next start" }
        );
        return;
    }
    if o.key == "haptics_gain" {
        if let Ok(db) = value.parse::<f32>() {
            crate::modules::gameinput::set_dualsense_haptics_gain_db(db);
        }
        println!("settings       menu: haptics_gain -> {}", name(o.values[to].1));
        return;
    }
    println!("settings       menu: {} at the next start -> {}", o.key, name(o.values[to].1));
}

/// Alt+Enter switched the window (`larp_gpu::on_alt_enter`): the display
/// mode is kept as the menu's row keeps it, so the row shows what is on the
/// screen and the next start opens in it. Nothing is kept while the
/// environment or the command line fixes the option, as it goes first at the
/// next start anyway.
pub(super) fn alt_enter_switched(s: &mut State, borderless: bool) {
    let Some(i) = STARTS.iter().position(|o| o.key == "display_mode") else {
        return;
    };
    if fixed(i) {
        return;
    }
    let o = &STARTS[i];
    let wanted = if borderless { "borderless" } else { "windowed" };
    let to = o.values.iter().position(|(v, _)| *v == wanted).unwrap_or(0);
    if current(s, i) == to {
        return;
    }
    menu::set_value(s, o.key, (to != 0).then_some(o.values[to].0));
    println!("settings       Alt+Enter: display_mode -> {} (kept for the next start)", name(o.values[to].1));
}

type TierRow = (&'static str, [&'static str; 5]);

// Tier order: [Ultra Low, Low, Medium, High, Ultra].
// Intentionally excludes `upscaler_mode = native` (Series S assertion +0x2219650),
// resolution, frame_rate, frame_generation, upscaler, gamma, and exposure.
const UPSCALE_PRESET_ROWS: &[TierRow] = &[
    ("upscaler_mode", ["ultra performance", "performance", "balanced", "quality", "ultra quality"]),
];

const LIGHTING_GROUP: &[TierRow] = &[
    ("lighting_quality", ["low", "low", "medium", "high", "ultra"]),
    ("global_illumination_quality", ["low", "low", "medium", "high", "ultra"]),
    ("alpha_transmission", ["low", "low", "medium", "high", "ultra"]),
    ("subsurface_scatter_quality", ["low", "low", "medium", "high", "ultra"]),
    ("timecycle_quality", ["low", "low", "medium", "high", "ultra"]),
    ("volumetrics_lighting_quality", ["low", "low", "medium", "high", "ultra"]),
    ("water_lighting_quality", ["low", "low", "medium", "high", "ultra"]),
    ("lens_flares_screen_res_div_exponent", ["4", "3", "2", "1", "0"]),
];

const SHADOWS_GROUP: &[TierRow] = &[
    ("directional_shadow_quality", ["low", "low", "medium", "high", "ultra"]),
    ("local_shadow_quality", ["low", "low", "medium", "high", "ultra"]),
    ("directional_screen_space_shadow_quality", ["0", "1", "1", "2", "3"]),
    ("world_height_shadow_quality", ["0", "1", "1", "2", "3"]),
    ("rt_directional_shadows", ["low", "low", "medium", "high", "ultra"]),
    ("rt_local_shadows", ["low", "low", "medium", "high", "ultra"]),
    ("rt_lod_light_shadows", ["off", "off", "off", "on", "on"]),
    ("rt_dynamic_shadows", ["off", "off", "on", "on", "on"]),
    ("bvh_quality", ["low", "low", "medium", "high", "ultra"]),
    ("shadow_alpha_shadow_quality", ["low", "low", "medium", "high", "ultra"]),
    ("shadow_alpha_tinted_shadows", ["off", "off", "off", "on", "on"]),
    ("shadow_grass_shadows", ["low", "low", "medium", "high", "ultra"]),
    ("shadow_long_shadows", ["off", "off", "off", "on", "on"]),
    ("shadow_particle_shadows", ["off", "off", "off", "on", "on"]),
    ("shadow_soft_shadows", ["low", "low", "medium", "high", "ultra"]),
];

const REFLECTIONS_GROUP: &[TierRow] = &[
    ("reflection_quality", ["low", "low", "medium", "high", "ultra"]),
    ("mirror_quality", ["low", "low", "medium", "high", "ultra"]),
    ("ssro_sample_count", ["1", "1", "2", "4", "8"]),
    ("water_reflection_ssr", ["off", "off", "on", "on", "on"]),
    ("water_reflection_res_x", ["256", "512", "512", "1024", "2048"]),
    ("water_reflection_res_y", ["128", "256", "256", "512", "1024"]),
];

const WATER_VOLUMETRICS_GROUP: &[TierRow] = &[
    ("volumetrics_quality", ["low", "low", "medium", "high", "ultra"]),
    ("volumetrics_lighting_quality", ["low", "low", "medium", "high", "ultra"]),
    ("volumetrics_raymarch_resolution_unclamped", ["off", "off", "off", "off", "on"]),
    ("water_quality", ["low", "low", "medium", "high", "ultra"]),
    ("water_lighting_quality", ["low", "low", "medium", "high", "ultra"]),
    ("water_simulation_quality", ["low", "low", "medium", "high", "ultra"]),
    ("water_surface_wave_sim_quality", ["low", "low", "medium", "high", "ultra"]),
    ("water_tessellation_quality", ["low", "low", "medium", "high", "ultra"]),
    ("water_reflection_ssr", ["off", "off", "on", "on", "on"]),
    ("water_reflection_res_x", ["256", "512", "512", "1024", "2048"]),
    ("water_reflection_res_y", ["128", "256", "256", "512", "1024"]),
];

const TEXTURES_GROUP: &[TierRow] = &[
    ("texture_detail", ["2 levels down", "1 level down", "full", "full", "full"]),
    ("texture_quality", ["low", "low", "medium", "high", "ultra"]),
    ("texture_streaming_quality", ["low", "low", "medium", "high", "ultra"]),
    ("people_texture_limit", ["low", "low", "medium", "high", "ultra"]),
    ("people_props_texture_limit", ["low", "low", "medium", "high", "ultra"]),
    ("vehicle_texture_limit", ["low", "low", "medium", "high", "ultra"]),
    ("weapon_texture_limit", ["low", "low", "medium", "high", "ultra"]),
    ("decoration_texture_shift", ["3", "2", "1", "0", "0"]),
];

const WORLD_GROUP: &[TierRow] = &[
    ("particle_quality", ["low", "low", "medium", "high", "ultra"]),
    ("tessellation", ["low", "low", "medium", "high", "ultra"]),
    ("decal_quality", ["low", "low", "medium", "high", "ultra"]),
    ("deepsurface_quality", ["low", "low", "medium", "high", "ultra"]),
    ("pom_quality", ["low", "low", "medium", "high", "ultra"]),
    ("tree_quality", ["low", "low", "medium", "high", "ultra"]),
    ("tree_tessellation_enabled", ["off", "off", "off", "on", "on"]),
    ("imposter_quality", ["low", "low", "medium", "high", "ultra"]),
    ("fur_display_quality", ["low", "low", "medium", "high", "ultra"]),
    ("hair_simulation_quality", ["low", "low", "medium", "high", "ultra"]),
    ("hair_gpu_memory_budget", ["low", "low", "medium", "high", "ultra"]),
    ("grass_lod", ["0.25", "0.5", "1", "1.5", "2"]),
    ("object_detail_distance", ["0.5", "0.75", "1", "1.5", "2"]),
    ("vehicle_hd_count", ["1", "2", "3", "6", "8"]),
    ("small_cull_threshold", ["2", "1", "1", "0.5", "0"]),
];

fn group_rows(key: &str) -> Option<&'static [TierRow]> {
    match key {
        "group_lighting" => Some(LIGHTING_GROUP),
        "group_shadows" => Some(SHADOWS_GROUP),
        "group_reflections" => Some(REFLECTIONS_GROUP),
        "group_water_volumetrics" => Some(WATER_VOLUMETRICS_GROUP),
        "group_textures" => Some(TEXTURES_GROUP),
        "group_world" => Some(WORLD_GROUP),
        _ => None,
    }
}

fn all_preset_rows() -> Vec<TierRow> {
    let mut seen = Vec::new();
    let sources = [
        UPSCALE_PRESET_ROWS,
        LIGHTING_GROUP,
        SHADOWS_GROUP,
        REFLECTIONS_GROUP,
        WATER_VOLUMETRICS_GROUP,
        TEXTURES_GROUP,
        WORLD_GROUP,
    ];
    for group in sources {
        for &row in group {
            if !seen.iter().any(|&(k, _)| k == row.0) {
                seen.push(row);
            }
        }
    }
    seen
}

const PERFORMANCE_BACKUP_MARKER: &str = "performance_preset_backup";

fn performance_backup_key(key: &str) -> String {
    format!("{PERFORMANCE_BACKUP_MARKER}_{key}")
}

pub(super) fn performance_backup_available(s: &State) -> bool {
    menu::value(s, PERFORMANCE_BACKUP_MARKER).as_deref() == Some("1")
}

fn collect_tier_targets(s: &State, rows: &[TierRow], tier: usize) -> Vec<(usize, &'static str, super::Pick)> {
    rows.iter()
        .filter_map(|&(key, values)| {
            let index = s.opts.iter().position(|o| o.def.key == key)?;
            let opt = &s.opts[index];
            if opt.env.is_some() {
                return None;
            }
            Some((index, key, super::parse(opt.def, values[tier])?))
        })
        .collect()
}

fn group_current_index(s: &State, o: &Start, rows: &[TierRow]) -> usize {
    if !s.opts.is_empty() {
        let all_default = rows.iter().all(|&(key, _)| {
            s.opts.iter().find(|opt| opt.def.key == key).is_some_and(|opt| opt.wanted.is_none())
        });
        if all_default {
            return 0;
        }
        for tier in 0..5 {
            let matches_tier = rows.iter().all(|&(key, vals)| {
                s.opts
                    .iter()
                    .find(|opt| opt.def.key == key)
                    .is_some_and(|opt| opt.env.is_some() || super::parse(opt.def, vals[tier]) == Some(opt.wanted))
            });
            if matches_tier {
                return tier + 1;
            }
        }
    }
    menu::value(s, o.key)
        .and_then(|v| o.values.iter().position(|(k, _)| *k == v))
        .unwrap_or(0)
}

/// Apply one of the 5 graphics presets (`0..5`), saving a one-time snapshot
/// of prior user settings in `menu_style.ini` for later restore.
pub(super) fn apply_graphics_preset(s: &mut State, tier: usize) {
    let tier = tier.min(4);
    let rows = all_preset_rows();
    let targets = collect_tier_targets(s, &rows, tier);
    if targets.is_empty() {
        s.menu.note = Some(larp_core::i18n::text("look.preset.performance.fixed").to_owned());
        return;
    }

    if !performance_backup_available(s) {
        for &(index, key, _) in &targets {
            let opt = &s.opts[index];
            let previous = opt.wanted.map_or_else(|| "default".to_owned(), |i| opt.def.choices[i].text.to_owned());
            menu::set_value(s, &performance_backup_key(key), Some(&previous));
        }
        menu::set_value(s, PERFORMANCE_BACKUP_MARKER, Some("1"));
    }

    let changes: Vec<(usize, super::Pick)> = targets.iter().map(|&(i, _, pick)| (i, pick)).collect();
    menu::change_many(s, &changes);

    let tier_key = PRESET_TIERS[tier].0;
    menu::set_value(s, "graphics_preset", Some(tier_key));
    for s_opt in STARTS {
        if group_rows(s_opt.key).is_some() {
            menu::set_value(s, s_opt.key, Some(tier_key));
        }
    }

    let label = name(PRESET_TIERS[tier].1);
    s.menu.note = Some(larp_core::i18n::format("look.preset.applied", &[&label]));
}

/// Restore the exact values captured before the first preset application.
pub(super) fn restore_graphics_preset(s: &mut State) {
    if !performance_backup_available(s) {
        s.menu.note = Some(larp_core::i18n::text("look.preset.performance.no_backup").to_owned());
        return;
    }

    let rows = all_preset_rows();
    let previous: Vec<(usize, super::Pick)> = rows
        .iter()
        .filter_map(|&(key, _)| {
            let value = menu::value(s, &performance_backup_key(key))?;
            let index = s.opts.iter().position(|o| o.def.key == key)?;
            Some((index, super::parse(s.opts[index].def, &value)?))
        })
        .collect();

    menu::change_many(s, &previous);
    for &(key, _) in &rows {
        menu::set_value(s, &performance_backup_key(key), None);
    }
    menu::set_value(s, PERFORMANCE_BACKUP_MARKER, None);
    menu::set_value(s, "graphics_preset", None);
    for s_opt in STARTS {
        if group_rows(s_opt.key).is_some() {
            menu::set_value(s, s_opt.key, None);
        }
    }
    s.menu.note = Some(larp_core::i18n::text("look.preset.performance.restored").to_owned());
}

fn apply_group_tier(s: &mut State, o: &Start, rows: &[TierRow], to: usize) {
    let changes: Vec<(usize, super::Pick)> = if to == 0 {
        rows.iter()
            .filter_map(|&(key, _)| {
                let index = s.opts.iter().position(|opt| opt.def.key == key)?;
                (s.opts[index].env.is_none()).then_some((index, None))
            })
            .collect()
    } else {
        let tier = (to - 1).min(4);
        collect_tier_targets(s, rows, tier)
            .into_iter()
            .map(|(index, _, pick)| (index, pick))
            .collect()
    };

    if changes.is_empty() {
        s.menu.note = Some(larp_core::i18n::text("look.preset.performance.fixed").to_owned());
        return;
    }

    menu::change_many(s, &changes);
    menu::set_value(s, o.key, (to != 0).then_some(o.values[to].0));
    menu::set_value(s, "graphics_preset", None);
    let group_key = format!("look.start.{}.label", o.key);
    let group_label = larp_core::i18n::text(&group_key);
    let tier_label = name(o.values[to].1);
    s.menu.note = Some(larp_core::i18n::format("look.group.applied", &[&group_label, &tier_label]));
}

// ---------------------------------------------------------------- restart

/// Starts larp again with the same command line and ends this run. The
/// variables `larp run` set from the menu's file are left out, so the new
/// run reads that file again. False if the new run could not be started.
pub(super) fn restart() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(std::env::args_os().skip(1));
    for var in SET_BY_MENU.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        cmd.env_remove(var);
    }
    match cmd.spawn() {
        Ok(_) => {
            println!("settings       menu: restarting");
            crate::modules::gameinput::shutdown();
            std::process::exit(0);
        }
        Err(e) => {
            println!("settings       menu: restart not started ({e})");
            false
        }
    }
}

// ------------------------------------------------------------ shader heap

/// NVIDIA's shader heap for larp.exe as read at the start: none if it
/// could not be read (no NVIDIA driver), else the profile's size in MiB
/// (none: the driver's default, 512).
static HEAP: Mutex<Option<Option<u32>>> = Mutex::new(None);

/// The shader heap as `larp run` read it at the start; said in the log, as
/// device-removed reports need it (the driver's 512 MiB default is a known
/// cause of 0x887A0005, #2925).
pub fn shader_heap_is(read: Option<Option<u32>>) {
    if let Some(line) = heap_line(read) {
        println!("nvidia         {line}");
    }
    *HEAP.lock().unwrap_or_else(|e| e.into_inner()) = read;
}

/// The log's line for the heap read at the start (`None`: no NVIDIA driver,
/// nothing to say).
fn heap_line(read: Option<Option<u32>>) -> Option<String> {
    Some(match read? {
        None => "shader heap: 512 MiB, the driver's default".to_owned(),
        Some(mb) => format!("shader heap: {mb} MiB, from the driver profile"),
    })
}

pub(super) fn heap() -> Option<Option<u32>> {
    *HEAP.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sizes `larp nv-profile` sets.
pub(super) const HEAPS: [u32; 2] = [1024, 2048];

/// The heap's size asked of `larp nv-profile` in this run, if any.
static ASKED: Mutex<Option<u32>> = Mutex::new(None);

pub(super) fn asked() -> Option<u32> {
    *ASKED.lock().unwrap_or_else(|e| e.into_inner())
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: *mut std::ffi::c_void,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

/// Runs `larp nv-profile --mb <mb>` as Administrator (Windows asks first)
/// for larp.exe and the title's executable. True if it was started.
pub(super) fn set_heap(mb: u32) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut params = format!("nv-profile --mb {mb}");
    // `larp run <title exe> ...`: the title's executable by its name.
    if let Some(title) = std::env::args().nth(2).as_deref().and_then(|a| std::path::Path::new(a).file_name().map(|n| n.to_string_lossy().into_owned()))
        && title.to_ascii_lowercase().ends_with(".exe")
    {
        params.push_str(&format!(" --exe \"{title}\""));
    }
    let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file, params) = (wide("runas"), wide(&exe.to_string_lossy()), wide(&params));
    // SAFETY: zero-ended strings that live through the call; no window.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), 0) };
    let started = r > 32;
    if started {
        *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(mb);
    }
    println!("settings       menu: shader heap {mb} MiB {}", if started { "asked as Administrator" } else { "not asked (refused)" });
    started
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty or blank variable chooses nothing, as its readers take it:
    /// the menu's choice is used at the start and the row is not shown as
    /// fixed by the environment.
    #[test]
    fn a_blank_variable_leaves_the_choice_to_the_menu() {
        use std::ffi::OsStr;
        for value in [None, Some(""), Some(" "), Some("\t"), Some(" \r")] {
            assert!(!env_chooses(value.map(OsStr::new)), "{value:?}");
        }
        for value in ["pad", " mnk ", "0"] {
            assert!(env_chooses(Some(OsStr::new(value))), "{value:?}");
        }
    }

    /// The heap's size reaches the log at the start (#2925), and nothing is
    /// said without an NVIDIA driver.
    #[test]
    fn heap_line_says_the_size_and_nothing_without_an_nvidia_driver() {
        assert_eq!(heap_line(None), None);
        assert_eq!(
            heap_line(Some(None)).as_deref(),
            Some("shader heap: 512 MiB, the driver's default")
        );
        assert_eq!(heap_line(Some(Some(2048))).as_deref(), Some("shader heap: 2048 MiB, from the driver profile"));
    }

    /// A start option toggled in a UTF-16 controls.ini (PowerShell 5's `>`)
    /// changes its line and keeps the others, instead of writing a file of
    /// that one line.
    #[test]
    fn a_toggle_in_a_utf16_controls_ini_keeps_its_other_lines() {
        let dir = std::env::temp_dir().join(format!("larp-extra-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let path = dir.join("controls.ini");
        let text = "jump = E\r\nkeyboard_driving = 0\r\nsensitivity = 2\r\n";
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(&path, bytes).expect("the file written");
        set_controls_value_at(&path, "keyboard_driving", "1").expect("written");
        let after = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            after,
            "jump = E\r\nkeyboard_driving = 1\r\nsensitivity = 2\r\n"
        );
    }

    /// A start option's row reads a UTF-16 controls.ini, and a first key
    /// after a UTF-8 byte order mark, as the game does: the value in the
    /// file, not the default.
    #[test]
    fn a_row_reads_its_value_from_a_utf16_or_bom_controls_ini() {
        let dir = std::env::temp_dir().join(format!("larp-extra-read16-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let wide = dir.join("wide.ini");
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend("jump = E\r\nsensitivity = 2\r\n".encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(&wide, bytes).expect("the file written");
        let bom = dir.join("bom.ini");
        std::fs::write(&bom, "\u{FEFF}sensitivity = 1.5\r\njump = E\r\n").expect("the file written");
        let (from_wide, from_bom) = (controls_value_at(&wide, "sensitivity"), controls_value_at(&bom, "sensitivity"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(from_wide.as_deref(), Some("2"));
        assert_eq!(from_bom.as_deref(), Some("1.5"));
    }

    /// A key on the first line of a controls.ini saved as UTF-8 with a byte
    /// order mark is changed in place, not written a second time at the end.
    #[test]
    fn a_toggle_of_the_first_key_after_a_bom_changes_that_line() {
        let dir = std::env::temp_dir().join(format!("larp-extra-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let path = dir.join("controls.ini");
        std::fs::write(&path, "\u{FEFF}sensitivity = 2\r\njump = E\r\n").expect("the file written");
        set_controls_value_at(&path, "sensitivity", "3").expect("written");
        let after = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(after, "\u{FEFF}sensitivity = 3\r\njump = E\r\n");
    }

    /// A missing controls.ini is made with the one line; one that is there
    /// but cannot be read (here a folder by that name) is not written over.
    #[test]
    fn a_controls_ini_that_cannot_be_read_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("larp-extra-unread-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.ini")).expect("a scratch folder");
        let missing = dir.join("missing.ini");
        set_controls_value_at(&missing, "keyboard_driving", "1").expect("made");
        let made = std::fs::read_to_string(&missing).unwrap_or_default();
        let refused = set_controls_value_at(&dir.join("folder.ini"), "keyboard_driving", "1");
        let still_a_folder = dir.join("folder.ini").is_dir();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(made, "keyboard_driving = 1\r\n");
        assert!(refused.is_err());
        assert!(still_a_folder);
    }

    #[test]
    fn graphics_presets_and_groups_only_use_valid_settings() {
        let rows = all_preset_rows();
        assert!(rows.len() > 30, "expected full multi-group preset table");
        for (key, values) in rows {
            let setting = larp_game::settings::SETTINGS
                .iter()
                .find(|setting| setting.key == key)
                .unwrap_or_else(|| panic!("unknown preset key {key}"));
            for (tier, value) in values.iter().enumerate() {
                assert!(
                    super::super::parse(setting, value).is_some(),
                    "{key} tier {tier} invalid value {value}"
                );
            }
        }
        for s_opt in STARTS {
            if let Some(group) = group_rows(s_opt.key) {
                for &(key, _) in group {
                    assert!(
                        larp_game::settings::SETTINGS.iter().any(|s| s.key == key),
                        "{}: unknown key {key}",
                        s_opt.key
                    );
                }
            }
        }
    }

    #[test]
    fn graphics_preset_apply_and_restore_roundtrip() {
        let dir = std::env::temp_dir().join(format!("larp-extra-preset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let mut opts: Vec<super::super::Opt> = larp_game::settings::SETTINGS
            .iter()
            .map(|def| super::super::Opt {
                def,
                wanted: None,
                running: None,
                queued: None,
                title: None,
                env: None,
            })
            .collect();
        // Seed one non-default setting so restore verifies exact value restoration.
        let lighting_idx = opts.iter().position(|o| o.def.key == "lighting_quality").unwrap();
        opts[lighting_idx].wanted = super::super::parse(opts[lighting_idx].def, "medium").unwrap();

        let mut s = State {
            path: dir.join("settings.ini"),
            file: super::super::file::File::parse("lighting_quality = medium\n"),
            opts,
            menu: super::super::menu::Menu::default(),
            manager: None,
            live: false,
            applied: false,
        };

        apply_graphics_preset(&mut s, 0); // Ultra Low
        assert!(performance_backup_available(&s));
        assert_eq!(s.opts[lighting_idx].text(s.opts[lighting_idx].wanted), "low");

        apply_graphics_preset(&mut s, 4); // Ultra
        assert_eq!(s.opts[lighting_idx].text(s.opts[lighting_idx].wanted), "ultra");

        restore_graphics_preset(&mut s);
        assert!(!performance_backup_available(&s));
        assert_eq!(s.opts[lighting_idx].text(s.opts[lighting_idx].wanted), "medium");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Alt+Enter keeps the mode it switched to in the menu's file, the way
    /// the menu's row does: borderless written, windowed (the default) taken
    /// out, and a switch to what is already kept writes nothing.
    #[test]
    fn alt_enter_keeps_the_display_mode_for_the_next_start() {
        if fixed(STARTS.iter().position(|o| o.key == "display_mode").expect("display_mode")) {
            return; // LARP_DISPLAY_MODE set where the tests run: the option is fixed
        }
        let dir = std::env::temp_dir().join(format!("larp-extra-alt-enter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let mut s = State {
            path: dir.join("settings.ini"),
            file: super::super::file::File::parse(""),
            opts: Vec::new(),
            menu: super::super::menu::Menu::default(),
            manager: None,
            live: false,
            applied: false,
        };
        let kept = |s: &State| menu::value(s, "display_mode");
        alt_enter_switched(&mut s, true);
        let after_on = kept(&s);
        let file_on = std::fs::read_to_string(dir.join("menu_style.ini")).unwrap_or_default();
        alt_enter_switched(&mut s, true);
        let after_again = kept(&s);
        alt_enter_switched(&mut s, false);
        let after_off = kept(&s);
        let file_off = std::fs::read_to_string(dir.join("menu_style.ini")).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(after_on.as_deref(), Some("borderless"));
        assert!(file_on.contains("display_mode = borderless"), "{file_on:?}");
        assert_eq!(after_again.as_deref(), Some("borderless"));
        assert_eq!(after_off, None);
        assert!(!file_off.contains("display_mode"), "{file_off:?}");
    }

    #[test]
    fn a_controls_row_shows_the_value_the_game_reads() {
        // `crate::modules::gameinput::mouse` takes a key's last line, skips
        // empty values and a byte order mark; the row must show the same.
        let text = "\u{FEFF}sensitivity = 2\ninvert_y = 1\nINVERT_Y = 0\nwheel_invert = 1\nwheel_invert =\n";
        assert_eq!(controls_value_in(text, "sensitivity").as_deref(), Some("2"));
        assert_eq!(controls_value_in(text, "invert_y").as_deref(), Some("0"));
        assert_eq!(controls_value_in(text, "wheel_invert").as_deref(), Some("1"));
        assert_eq!(controls_value_in(text, "vehicle_auto_center"), None);
    }

    #[test]
    fn every_start_option_has_a_default_first_and_distinct_values() {
        for o in STARTS {
            let mut seen: Vec<&str> = Vec::new();
            for (v, _) in o.values {
                assert!(!seen.contains(v), "{}: {v} twice", o.key);
                seen.push(v);
            }
        }
    }

    #[test]
    fn store_controls_matches_numeric_sensitivity_and_updates_live_store() {
        let sens_idx = start("sensitivity").expect("sensitivity start");
        let inv_idx = start("invert_y").expect("invert_y start");
        let wheel_idx = start("wheel_invert").expect("wheel_invert start");
        let ac_idx = start("vehicle_auto_center").expect("vehicle_auto_center start");

        // `1.50` written by `mouse::set_sensitivity` must match `"1.5"` in STARTS.
        assert_eq!(
            STARTS[sens_idx].values[sensitivity_value_index(STARTS[sens_idx].values, 1.50)].0,
            "1.5"
        );
        assert_eq!(
            STARTS[sens_idx].values[sensitivity_value_index(STARTS[sens_idx].values, 1.00)].0,
            "1"
        );

        let _guard = mouse::isolate_store_for_test("extra-live");
        let mut s = State {
            path: std::env::temp_dir().join("larp-extra-live-dummy.ini"),
            file: super::super::file::File::parse(""),
            opts: Vec::new(),
            menu: super::super::menu::Menu::default(),
            manager: None,
            live: false,
            applied: false,
        };

        let pick_15 = STARTS[sens_idx].values.iter().position(|(v, _)| *v == "1.5").unwrap();
        set(&mut s, sens_idx, pick_15);
        assert!((mouse::look_sensitivity() - 1.5).abs() < 1e-4);
        assert_eq!(current(&s, sens_idx), pick_15);

        set(&mut s, inv_idx, 1);
        assert!(mouse::look_invert_y());
        assert_eq!(current(&s, inv_idx), 1);

        set(&mut s, wheel_idx, 1);
        assert!(mouse::wheel_invert());
        assert_eq!(current(&s, wheel_idx), 1);

        let pick_auto = STARTS[ac_idx].values.iter().position(|(v, _)| *v == "auto").unwrap();
        set(&mut s, ac_idx, pick_auto);
        assert_eq!(mouse::vehicle_auto_center_mode(), mouse::AutoCenterMode::Auto);
        assert_eq!(current(&s, ac_idx), pick_auto);
    }
}

//! The settings menu's new look, as Darner's F1 menu draws it: the whole
//! picture in a plum gradient, the tabs along the top, the rows of the tab
//! on the left and what the row picked does on the right. The rows, their
//! values and what changing them does are the menu's (`super::menu`); this
//! file says which tab and section a row is in and how it all looks.
//!
//! Painted on the processor with GDI (Bahnschrift and Verdana) into a
//! picture the size of the output only when something changes, and blended
//! over the game by each pixel's alpha (`larp_gpu::overlay`): the
//! background 20% see-through, the text and the controls solid. The layout
//! is that of a 1920 x 1080 reference, scaled and kept in a 16:9 area in
//! the middle. M switches to the classic panel; if the picture cannot be
//! painted the classic panel is shown instead.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;

use larp_game::settings::{Page, When};

use crate::modules::gameinput::mouse;

use super::State;
use super::menu::{self, BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RESET, RESET_ALL, RIGHT, UP};

/// Where the cursor is in the new look.
#[derive(Default)]
pub(super) struct Place {
    tab: usize,
    /// Per tab: the row picked (an index into the tab's rows).
    row: Vec<usize>,
    /// Active slot (`0` or `1`) on the `Keybinds` tab, toggled with Left/Right.
    pub(super) keybind_slot: usize,
    /// Live filter text on the `Keybinds` tab.
    pub(super) keybind_search: String,
    /// Whether keyboard typing is currently directed into the keybind search box.
    pub(super) keybind_searching: bool,
    /// Asking whether to reset the tab's options to their defaults.
    ask_reset: bool,
    /// Choosing a value of the row from its list (Enter opened it): the
    /// value the cursor is on.
    pub(super) choosing: Option<usize>,
    /// The last input came from a pad: its buttons are shown at the foot.
    pub(super) pad: bool,
}

/// A row of a tab: an option (an index into the state's) or the menu's style.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Opt(usize),
    Style,
    Console,
    See,
    /// The size of the new look's text.
    Text,
    /// NVIDIA's shader heap.
    Heap,
    /// One of `super::extra::STARTS`.
    Start(usize),
    /// Writes every F10 setting to a shareable `.ini` (`super::share`).
    Export,
    /// Reads such a file, chosen in a dialog, and applies it.
    Import,
    /// The recommended settings for this PC, reviewed before anything changes
    /// (`super::recommend`).
    Recommend,
    /// Starts the game again (two presses).
    Restart,
    /// Keyboard driving.
    KeyboardDriving,
    /// Search filter row on the `Keybinds` tab.
    KeybindSearch,
    /// One named binding in `crate::keymap::bindings()` by index.
    Keybind(usize),
    /// Resets every `crate::keymap` binding back to defaults (two presses).
    KeybindResetAll,
}

struct Section {
    title: &'static str,
    items: Vec<Item>,
}

struct Tab {
    name: &'static str,
    sections: Vec<Section>,
}

/// The tested options' places: tab, then its sections and their keys. A
/// key that is not an option is passed over; `*style` is the menu's style.
const LAYOUT: &[(&str, &[(&str, &[&str])])] = &[
    (
        "look.tab.display",
        &[
            ("look.section.output", &["*console", "+display_mode", "resolution", "frame_rate", "sync_interval"]),
            ("look.section.image", &["gamma", "exposure"]),
            ("look.section.hdr", &["hdr", "hdr_paper_white", "hdr_peak_nits"]),
            ("look.section.effects", &["vignette", "film_grain", "lens_flares"]),
            ("look.section.fov", &["fov_third_on_foot", "fov_third_vehicle", "fov_first_on_foot", "fov_first_vehicle"]),
            ("look.section.language", &["language"]),
            ("look.section.weather", &["weather_fix"]),
            ("look.section.output", &["+stretch"]),
            ("look.section.menu", &["*style", "*see", "*text", "*export", "*import", "*recommend", "*restart"]),
        ],
    ),
    (
        "look.tab.controls",
        &[
            ("look.section.mouse", &["+sensitivity", "+invert_y", "+wheel_invert"]),
            ("look.section.camera", &["first_person", "+vehicle_auto_center"]),
            ("look.section.vehicle", &["*keyboard_driving"]),
            ("look.section.pad", &["+controls", "+prompts", "+ds_triggers", "+ds_trigger_strength", "+ds_lightbar", "+ds_haptics", "+haptics_gain"]),
        ],
    ),
    (
        "look.tab.hud",
        &[
            ("look.section.indicators", &["+advisor"]),
            (
                "look.section.panels",
                &["+panel_shown", "+perf_overlay", "+panel_corner", "+panel_scale", "+panel_opacity", "+panel_color"],
            ),
            ("look.section.panel_small", &["+panel_small_detail"]),
        ],
    ),
    (
        "look.tab.memory",
        &[("look.section.memory", &["+stream_budget", "+card_budget", "*heap", "nvapi_cvv"])],
    ),
    (
        "look.tab.upscaling",
        &[
            ("look.section.upscaler", &["upscaler", "scaling_mode", "upscaler_mode", "upscaler_sharpening"]),
            ("look.section.detail", &["taa", "texture_detail", "+graphics_preset"]),
        ],
    ),
    (
        "look.tab.frames",
        &[
            ("look.section.generation", &["frame_generation", "frame_generator", "+fg_backend"]),
            ("look.section.compat", &["+mfg_unlocker"]),
            ("look.section.latency", &["reflex", "antilag2"]),
            ("look.section.blur", &["motion_blur", "motion_blur_limit", "motion_blur_scale"]),
        ],
    ),
];

/// The untested options' tabs, by their keys.
const UNTESTED_TABS: [&str; 4] = ["look.tab.quality", "look.tab.shadows", "look.tab.textures", "look.tab.water"];

/// Grouped sections inside each of the four graphics tabs (`UNTESTED_TABS`).
/// `+key` pulls a `super::extra::STARTS` control; remaining `Page::Untested`
/// keys matching `untested_tab` fall through to the last section of that tab.
const UNTESTED_SECTIONS: &[&[(&str, &[&str])]; 4] = &[
    &[
        ("look.section.presets", &["+graphics_preset"]),
        (
            "look.section.groups",
            &[
                "+group_lighting",
                "+group_shadows",
                "+group_reflections",
                "+group_water_volumetrics",
                "+group_textures",
                "+group_world",
            ],
        ),
        (
            "look.section.lighting",
            &[
                "lighting_quality",
                "global_illumination_quality",
                "alpha_transmission",
                "subsurface_scatter_quality",
                "timecycle_quality",
                "lens_flares_screen_res_div_exponent",
            ],
        ),
        ("look.section.reflections", &["reflection_quality", "mirror_quality", "ssro_sample_count"]),
        (
            "look.section.world",
            &[
                "particle_quality",
                "tessellation",
                "decal_quality",
                "deepsurface_quality",
                "pom_quality",
                "tree_quality",
                "tree_tessellation_enabled",
                "imposter_quality",
                "fur_display_quality",
                "hair_simulation_quality",
                "hair_gpu_memory_budget",
                "damage_models_enabled",
            ],
        ),
        (
            "look.section.advanced",
            &[
                "async_compute_enabled",
                "transfer_queues_enabled",
                "vrs_enabled",
                "map_msaa",
                "desired_fps",
                "graphics_quality_preset",
                "sharpen_intensity",
            ],
        ),
    ],
    &[
        ("look.section.groups", &["+group_shadows"]),
        (
            "look.section.ray_tracing",
            &["bvh_quality", "rt_directional_shadows", "rt_local_shadows", "rt_lod_light_shadows", "rt_dynamic_shadows"],
        ),
        (
            "look.section.shadows",
            &[
                "directional_shadow_quality",
                "local_shadow_quality",
                "directional_screen_space_shadow_quality",
                "world_height_shadow_quality",
                "shadow_soft_shadows",
                "shadow_alpha_shadow_quality",
                "shadow_alpha_tinted_shadows",
                "shadow_grass_shadows",
                "shadow_long_shadows",
                "shadow_particle_shadows",
            ],
        ),
    ],
    &[
        ("look.section.groups", &["+group_textures"]),
        (
            "look.section.texture_limits",
            &[
                "texture_quality",
                "texture_streaming_quality",
                "texture_upgrades_a_frame",
                "texture_level_bias",
                "decoration_texture_shift",
                "people_texture_limit",
                "people_props_texture_limit",
                "vehicle_texture_limit",
                "weapon_texture_limit",
            ],
        ),
        (
            "look.section.lod_distances",
            &["object_detail_distance", "grass_lod", "vehicle_lod_bias", "vehicle_hd_count", "small_cull_threshold"],
        ),
    ],
    &[
        ("look.section.groups", &["+group_water_volumetrics"]),
        (
            "look.section.volumetrics",
            &["volumetrics_quality", "volumetrics_lighting_quality", "volumetrics_raymarch_resolution_unclamped"],
        ),
        (
            "look.section.water",
            &[
                "water_quality",
                "water_lighting_quality",
                "water_simulation_quality",
                "water_surface_wave_sim_quality",
                "water_tessellation_quality",
                "water_reflection_ssr",
                "water_reflection_res_x",
                "water_reflection_res_y",
            ],
        ),
    ],
];

fn untested_tab(key: &str) -> usize {
    if key.contains("shadow") || key.starts_with("rt_") {
        1
    } else if key.contains("reflection") || key == "mirror_quality" || key == "ssro_sample_count" {
        if key.starts_with("water") { 3 } else { 0 }
    } else if key.starts_with("water") || key.starts_with("volumetrics") {
        3
    } else if key.starts_with("tex_")
        || key.contains("lod")
        || key.contains("texture")
        || key.contains("mip")
        || key.contains("cull")
        || key.contains("decoration")
        || key == "object_detail_distance"
        || key == "vehicle_hd_count"
    {
        2
    } else {
        0
    }
}

/// Resolves one `LAYOUT` / `UNTESTED_SECTIONS` key into a `Tab` item.
fn resolve_item(s: &State, placed: &mut [bool], k: &str, page: Page) -> Option<Item> {
    if k == "*style" {
        return Some(Item::Style);
    }
    if k == "*see" {
        return Some(Item::See);
    }
    if k == "*text" {
        return Some(Item::Text);
    }
    if k == "*heap" {
        return Some(Item::Heap);
    }
    if k == "*recommend" {
        return Some(Item::Recommend);
    }
    if k == "*restart" {
        return Some(Item::Restart);
    }
    if k == "*export" {
        return Some(Item::Export);
    }
    if k == "*import" {
        return Some(Item::Import);
    }
    if k == "*keyboard_driving" {
        return Some(Item::KeyboardDriving);
    }
    if let Some(key) = k.strip_prefix('+') {
        return super::extra::start(key).map(Item::Start);
    }
    if k == "*console" {
        return Some(Item::Console);
    }
    let o = s.opts.iter().position(|o| o.def.key == k && o.def.page == page)?;
    placed[o] = true;
    Some(Item::Opt(o))
}

fn keybind_group_title(group: &str) -> &'static str {
    match group {
        "OnFoot" | "PrecisionAimContext" => "look.keybind.group.onfoot",
        "InVehicle" => "look.keybind.group.invehicle",
        "InteractionLockOn" => "look.keybind.group.interaction",
        "map" => "look.keybind.group.map",
        _ => "look.keybind.group.other",
    }
}

/// Lower case, without the accents of the Latin letters (`Veículo` -> `veiculo`).
fn fold_search(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'ď' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
            'ğ' => 'g',
            'ì' | 'í' | 'î' | 'ï' | 'ı' | 'ī' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
            'ř' => 'r',
            'ś' | 'š' | 'ş' => 's',
            'ť' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            'ё' => 'е',
            other => other,
        })
        .collect()
}

fn matches_keybind_search(b: &crate::keymap::Binding, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let pretty = crate::keymap::pretty_action(&b.id);
    let group_label = t(keybind_group_title(&b.group));
    let k0 = b.keys[0].map(crate::keymap::pretty_key).unwrap_or_default();
    let k1 = b.keys[1].map(crate::keymap::pretty_key).unwrap_or_default();
    let haystack = fold_search(&format!("{pretty} {} {} {group_label} {k0} {k1}", b.id, b.group));
    query.split_whitespace().all(|tok| haystack.contains(&fold_search(tok)))
}

fn keybinds_tab(query: &str) -> Tab {
    let bindings = crate::keymap::bindings();
    let mut mgmt = vec![Item::KeybindSearch];
    if query.trim().is_empty() {
        mgmt.push(Item::KeybindResetAll);
    }
    let mut sections: Vec<Section> = vec![Section {
        title: "look.section.keybind_actions",
        items: mgmt,
    }];
    let mut by_title: Vec<(&'static str, Vec<Item>)> = Vec::new();
    for (idx, b) in bindings.iter().enumerate() {
        if b.id.starts_with("0x") || (b.keys[0].is_none() && b.keys[1].is_none() && !b.differs()) {
            continue;
        }
        if !matches_keybind_search(b, query) {
            continue;
        }
        let title = keybind_group_title(&b.group);
        if let Some((_, items)) = by_title.iter_mut().find(|(t, _)| *t == title) {
            items.push(Item::Keybind(idx));
        } else {
            by_title.push((title, vec![Item::Keybind(idx)]));
        }
    }
    for (title, items) in by_title {
        sections.push(Section { title, items });
    }
    Tab { name: "look.tab.keybinds", sections }
}

/// Processes keyboard input for live keybind action search when active (or activated via `/` or `Ctrl+F`).
pub(super) fn handle_search_keys(s: &mut State, fresh_vks: &[u8], held_vks: &[u8]) -> bool {
    let tabs = tabs(s);
    let n = tabs.len();
    if n == 0 {
        s.menu.look.keybind_searching = false;
        return false;
    }
    let tab = s.menu.look.tab.min(n - 1);
    if tabs[tab].name != "look.tab.keybinds" {
        s.menu.look.keybind_searching = false;
        return false;
    }
    s.menu.look.row.resize(n, 0);
    if !s.menu.look.keybind_searching {
        let ctrl_held = held_vks.iter().any(|&vk| matches!(vk, 0x11 | 0xA2 | 0xA3));
        // `/` of the US layout (`0xBF`), of ABNT2 (`0xC1`) and the numpad's (`0x6F`).
        let slash = fresh_vks.iter().any(|vk| matches!(vk, 0xBF | 0xC1 | 0x6F));
        let start_search = slash || (ctrl_held && fresh_vks.contains(&0x46));
        if start_search {
            s.menu.look.keybind_searching = true;
            s.menu.look.row[tab] = 0;
            return true;
        }
        return false;
    }
    for &vk in fresh_vks {
        match vk {
            0x1B => {
                if !s.menu.look.keybind_search.is_empty() {
                    s.menu.look.keybind_search.clear();
                }
                s.menu.look.keybind_searching = false;
                s.menu.look.row[tab] = 0;
            }
            0x0D | 0x28 => {
                s.menu.look.keybind_searching = false;
                let filtered = rows(&keybinds_tab(&s.menu.look.keybind_search));
                let first_match = filtered
                    .iter()
                    .position(|i| matches!(i, Item::Keybind(_)))
                    .unwrap_or(0);
                s.menu.look.row[tab] = first_match;
            }
            0x08 => {
                s.menu.look.keybind_search.pop();
                s.menu.look.row[tab] = 0;
            }
            0x2E => {
                s.menu.look.keybind_search.clear();
                s.menu.look.row[tab] = 0;
            }
            0x41..=0x5A => {
                if s.menu.look.keybind_search.len() < 32 {
                    s.menu.look.keybind_search.push(((vk - 0x41) + b'a') as char);
                    s.menu.look.row[tab] = 0;
                }
            }
            0x30..=0x39 => {
                if s.menu.look.keybind_search.len() < 32 {
                    s.menu.look.keybind_search.push(((vk - 0x30) + b'0') as char);
                    s.menu.look.row[tab] = 0;
                }
            }
            0x60..=0x69 => {
                if s.menu.look.keybind_search.len() < 32 {
                    s.menu.look.keybind_search.push(((vk - 0x60) + b'0') as char);
                    s.menu.look.row[tab] = 0;
                }
            }
            0x20 | 0xBD => {
                if s.menu.look.keybind_search.len() < 32
                    && !s.menu.look.keybind_search.is_empty()
                    && !s.menu.look.keybind_search.ends_with(' ')
                {
                    s.menu.look.keybind_search.push(' ');
                    s.menu.look.row[tab] = 0;
                }
            }
            _ => {}
        }
    }
    true
}

/// The tabs with the options there are, every option in one of them.
fn tabs(s: &State) -> Vec<Tab> {
    let mut placed = vec![false; s.opts.len()];
    let mut tabs: Vec<Tab> = Vec::new();
    for (name, sections) in LAYOUT {
        tabs.push(Tab {
            name,
            sections: sections
                .iter()
                .map(|(title, keys)| Section {
                    title,
                    items: keys.iter().filter_map(|&k| resolve_item(s, &mut placed, k, Page::Picture)).collect(),
                })
                .collect(),
        });
        if *name == "look.tab.controls" {
            tabs.push(keybinds_tab(&s.menu.look.keybind_search));
        }
    }
    // Tested options this layout does not name: under "Other" in the first tab.
    let other: Vec<Item> = (0..s.opts.len())
        .filter(|&o| !placed[o] && s.opts[o].def.page == Page::Picture)
        .map(Item::Opt)
        .collect();
    tabs[0].sections.push(Section { title: "look.section.other", items: other });

    let mut graphics_tabs: Vec<Tab> = UNTESTED_TABS
        .iter()
        .zip(UNTESTED_SECTIONS.iter())
        .map(|(name, sections)| Tab {
            name,
            sections: sections
                .iter()
                .map(|(title, keys)| Section {
                    title,
                    items: keys.iter().filter_map(|&k| resolve_item(s, &mut placed, k, Page::Untested)).collect(),
                })
                .collect(),
        })
        .collect();

    for (o, opt) in s.opts.iter().enumerate() {
        if opt.def.page == Page::Untested && !placed[o] {
            let tab_idx = untested_tab(opt.def.key);
            if let Some(last) = graphics_tabs[tab_idx].sections.last_mut() {
                last.items.push(Item::Opt(o));
            }
            placed[o] = true;
        }
    }
    tabs.extend(graphics_tabs);
    for t in &mut tabs {
        t.sections.retain(|s| !s.items.is_empty());
    }
    tabs.retain(|t| !t.sections.is_empty());
    tabs
}

fn rows(tab: &Tab) -> Vec<Item> {
    tab.sections.iter().flat_map(|s| s.items.iter().copied()).collect()
}

fn t(key: &str) -> &str {
    larp_core::i18n::text(key)
}

/// The new look's share of a press: `act`, the actions pressed or repeating.
/// How many values a row has and the index of the one it has, in the order
/// the help lists them; none for a row whose value is not chosen here.
fn values_of(s: &State, item: &Item) -> Option<(usize, usize)> {
    match *item {
        Item::Opt(o) if s.opts[o].env.is_none() => Some((s.opts[o].def.choices.len() + 1, menu::index(s.opts[o].wanted))),
        Item::Style => Some((2, usize::from(menu::classic(s)))),
        Item::Text => Some((TEXTS.len(), TEXTS.iter().position(|t| t.0 == text_size(s).0).unwrap_or(0))),
        Item::Heap => {
            let now = super::extra::asked().or(super::extra::heap().flatten());
            Some((super::extra::HEAPS.len(), super::extra::HEAPS.iter().position(|&mb| Some(mb) == now).unwrap_or(0)))
        }
        Item::Start(i) if !super::extra::fixed(i) => Some((super::extra::STARTS[i].values.len(), super::extra::current(s, i))),
        Item::See => Some((menu::SEES.len(), menu::SEES.iter().position(|&v| v == menu::see(s)).unwrap_or(0))),
        Item::Console if !menu::console_fixed() => Some((2, usize::from(menu::series_s(s)))),
        Item::KeyboardDriving => Some((2, usize::from(mouse::keyboard_driving_wanted()))),
        _ => None,
    }
}

/// The row given its value `to`, an index as [`values_of`] counts.
fn set_to(s: &mut State, item: Item, to: usize) {
    match item {
        Item::Opt(o) => {
            if menu::index(s.opts[o].wanted) != to {
                menu::change(s, o, menu::pick(to));
            }
        }
        Item::Style => {
            if (to == 1) != menu::classic(s) {
                menu::switch_style(s);
            }
        }
        Item::Text => menu::set_value(s, "text", (to != 0).then_some(TEXTS[to].0)),
        Item::Heap => {
            let mb = super::extra::HEAPS[to];
            let now = super::extra::asked().or(super::extra::heap().flatten());
            if Some(mb) != now && !super::extra::set_heap(mb) {
                s.menu.note = Some(t("look.heap.refused").to_owned());
            }
        }
        Item::Start(i) => {
            if super::extra::current(s, i) != to {
                super::extra::set(s, i, to);
            }
        }
        Item::See => menu::set_see(s, menu::SEES[to]),
        Item::Console => {
            if (to == 1) != menu::series_s(s) {
                menu::switch_console(s);
            }
        }
        Item::KeyboardDriving => menu::set_keyboard_driving(s, to != 0),
        Item::Restart | Item::Export | Item::Import | Item::Recommend | Item::KeybindSearch | Item::Keybind(_) | Item::KeybindResetAll => {}
    }
}

/// The new look's share of a press: `act`, the actions pressed or repeating.
pub(super) fn act_on(s: &mut State, act: u32) {
    let tabs = tabs(s);
    let n = tabs.len();
    s.menu.look.row.resize(n, 0);
    s.menu.look.tab = s.menu.look.tab.min(n - 1);
    let tab = s.menu.look.tab;
    let list = rows(&tabs[tab]);
    let at = s.menu.look.row[tab].min(list.len().saturating_sub(1));
    let armed = s.menu.note.as_deref() == Some(t("look.restart.again"));
    let armed_keybind_reset = s.menu.note.as_deref() == Some(t("look.keybinds.reset_all.again"));
    s.menu.note = None;
    // Reset the tab? Yes or no, nothing else.
    if s.menu.look.ask_reset {
        if act & CONFIRM != 0 {
            for item in &list {
                if let Item::Opt(o) = *item
                    && s.opts[o].env.is_none()
                {
                    menu::change(s, o, None);
                }
            }
            s.menu.look.ask_reset = false;
        } else if act & BACK != 0 {
            s.menu.look.ask_reset = false;
        }
        return;
    }
    // Choosing from the row's list: up and down move, Enter takes, back leaves.
    if let Some(k) = s.menu.look.choosing {
        let Some((n, _)) = list.get(at).and_then(|i| values_of(s, i)) else {
            s.menu.look.choosing = None;
            return;
        };
        if act & UP != 0 {
            s.menu.look.choosing = Some((k + n - 1) % n);
        } else if act & DOWN != 0 {
            s.menu.look.choosing = Some((k + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.look.choosing = None;
            set_to(s, list[at], k);
        } else if act & BACK != 0 {
            s.menu.look.choosing = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.look.row[tab] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.look.row[tab] = (at + 1) % list.len();
    } else if act & PREV_PAGE != 0 {
        s.menu.look.keybind_searching = false;
        s.menu.look.tab = (tab + n - 1) % n;
    } else if act & NEXT_PAGE != 0 {
        s.menu.look.keybind_searching = false;
        s.menu.look.tab = (tab + 1) % n;
    } else if act & RESET_ALL != 0 {
        if list.iter().any(|i| matches!(i, Item::Opt(_))) {
            s.menu.look.ask_reset = true;
        }
    } else if act & CONFIRM != 0
        && let Some((n, now)) = list.get(at).and_then(|i| values_of(s, i))
        && n > 2
    {
        s.menu.look.choosing = Some(now);
    } else if act & (LEFT | RIGHT | CONFIRM | RESET) != 0 {
        let back = act & LEFT != 0;
        match list.get(at) {
            Some(Item::Export) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some(super::share::export(s));
                }
            }
            Some(Item::Import) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some(super::share::start_import(s));
                }
            }
            Some(Item::Recommend) => {
                if act & CONFIRM != 0 {
                    super::recommend::open(s, false);
                }
            }
            Some(Item::Restart) => {
                if act & CONFIRM != 0 {
                    if !armed {
                        s.menu.note = Some(t("look.restart.again").to_owned());
                    } else if !super::extra::restart() {
                        s.menu.note = Some(t("look.restart.failed").to_owned());
                    }
                }
            }
            Some(Item::KeybindSearch) => {
                if act & CONFIRM != 0 {
                    s.menu.look.keybind_searching = true;
                } else if act & RESET != 0 {
                    s.menu.look.keybind_search.clear();
                    s.menu.look.keybind_searching = false;
                }
            }
            Some(Item::KeybindResetAll) => {
                if act & CONFIRM != 0 {
                    if !armed_keybind_reset {
                        s.menu.note = Some(t("look.keybinds.reset_all.again").to_owned());
                    } else {
                        crate::keymap::reset_all();
                        let _ = crate::keymap::apply();
                        let _ = crate::keymap::save();
                        s.menu.note = Some(t("look.keybinds.reset_all.done").to_owned());
                    }
                }
            }
            Some(&Item::Keybind(idx)) => {
                let bindings = crate::keymap::bindings();
                if let Some(b) = bindings.get(idx) {
                    if act & (LEFT | RIGHT) != 0 {
                        s.menu.look.keybind_slot = 1 - (s.menu.look.keybind_slot & 1);
                    } else if act & RESET != 0 {
                        if let Ok(()) = crate::keymap::reset(&b.id) {
                            let _ = crate::keymap::apply();
                            let _ = crate::keymap::save();
                            s.menu.note = Some(larp_core::i18n::format(
                                "look.keybinds.note.reset_one",
                                &[&crate::keymap::pretty_action(&b.id)],
                            ));
                        }
                    } else if act & CONFIRM != 0 {
                        let slot = s.menu.look.keybind_slot & 1;
                        menu::start_keymap_rebind(s, b.id.clone(), crate::keymap::pretty_action(&b.id), slot);
                    }
                }
            }
            Some(Item::Style) => {
                if act & RESET == 0 || menu::classic(s) {
                    menu::switch_style(s);
                }
            }
            Some(Item::Text) => {
                let now = TEXTS.iter().position(|t| t.0 == text_size(s).0).unwrap_or(0);
                let n = TEXTS.len();
                let to = if act & RESET != 0 { 0 } else if back { (now + n - 1) % n } else { (now + 1) % n };
                menu::set_value(s, "text", (to != 0).then_some(TEXTS[to].0));
            }
            Some(Item::Heap) => {
                if act & RESET == 0 {
                    let now = super::extra::asked().or(super::extra::heap().flatten());
                    let to = match now {
                        Some(1024) if !back => 2048,
                        Some(2048) if back => 1024,
                        Some(mb @ (1024 | 2048)) => mb,
                        _ => if back { 2048 } else { 1024 },
                    };
                    if Some(to) != now && !super::extra::set_heap(to) {
                        s.menu.note = Some(t("look.heap.refused").to_owned());
                    }
                }
            }
            Some(&Item::Start(i)) if super::extra::fixed(i) => {
                s.menu.note = Some(t("look.start.fixed").to_owned());
            }
            Some(&Item::Start(i)) => {
                let n = super::extra::STARTS[i].values.len();
                let now = super::extra::current(s, i);
                let reset_to = if super::extra::STARTS[i].key == "graphics_preset" { 5 } else { 0 };
                let to = if act & RESET != 0 { reset_to } else if back { (now + n - 1) % n } else { (now + 1) % n };
                super::extra::set(s, i, to);
            }
            Some(Item::See) => {
                let now = menu::SEES.iter().position(|&v| v == menu::see(s)).unwrap_or(2);
                let count = menu::SEES.len();
                let to = if act & RESET != 0 {
                    menu::SEE_DEFAULT
                } else {
                    menu::SEES[if back { (now + count - 1) % count } else { (now + 1) % count }]
                };
                menu::set_see(s, to);
            }
            Some(Item::Console) if menu::console_fixed() => {
                s.menu.note = Some(t("look.console.cli").to_owned());
            }
            Some(Item::Console) => {
                if act & RESET == 0 || menu::series_s(s) {
                    menu::switch_console(s);
                }
            }
            Some(Item::KeyboardDriving) => {
                let now = usize::from(mouse::keyboard_driving_wanted());
                let to = if act & RESET != 0 { 0 } else { 1 - now };
                if to != now {
                    menu::set_keyboard_driving(s, to != 0);
                }
            }
            Some(&Item::Opt(o)) => match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
                Some(var) => s.menu.note = Some(larp_core::i18n::format("menu.note.fixed_by_env", &[&var])),
                None if act & RESET != 0 => menu::change(s, o, None),
                None => {
                    let count = s.opts[o].def.choices.len() + 1;
                    let now = menu::index(s.opts[o].wanted);
                    let next = if back { (now + count - 1) % count } else { (now + 1) % count };
                    menu::change(s, o, menu::pick(next));
                }
            },
            None => {}
        }
    } else if act & BACK != 0 {
        menu::close(s);
    }
}

/// A row's control at the right of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Control {
    /// Off or on, as a switch.
    Switch(bool),
    /// One of a list: the value, its place ("2 / 5") and both arrows.
    Choice,
    /// Direct trigger button (`Export`, `Import`, `Restart`, `Reset All`).
    Action,
    /// Search input bar on the `Keybinds` tab.
    Search { active: bool },
    /// Two keybind slots rendered as keycaps; `active_slot` is 0 or 1, `capturing` highlights live capture.
    Keypair { active_slot: usize, capturing: Option<usize> },
}

/// A line of the list as it is laid out.
#[derive(Clone)]
enum Line {
    Heading(String),
    Row {
        label: String,
        value: String,
        secondary: String,
        values: Vec<String>,
        control: Control,
        dim: bool,
        pending: bool,
    },
}

/// What the picture shows, read from the state under its lock, so that the
/// painting (at the present) needs nothing of it.
#[derive(Clone)]
struct View {
    chinese: bool,
    title: String,
    tab_groups: Vec<(String, String)>,
    tabs: Vec<String>,
    tab: usize,
    lines: Vec<Line>,
    picked: usize,
    help_title: String,
    help_text: String,
    options: Vec<(String, bool)>,
    /// The option the cursor is on while a value is chosen from the list.
    pub(super) choosing: Option<usize>,
    notes: Vec<String>,
    foot_note: Option<String>,
    pad: bool,
    ask_reset: bool,
    see: u8,
    /// The text's own scale (letters and button prompts, not the layout).
    text: f32,
    hdr_active: bool,
    capturing: bool,
    words: Words,
}

/// The look's own words in the language shown.
#[derive(Clone)]
struct Words {
    options: String,
    buttons: [(String, char); 5],
    reset_title: String,
    reset_text: String,
    yes: String,
    no: String,
}

fn upper(text: &str, chinese: bool) -> String {
    if chinese { text.to_owned() } else { text.to_uppercase() }
}

/// The sizes of the new look's text: kept value, message key, scale (as Darner's).
const TEXTS: [(&str, &str, f32); 4] =
    [("small", "look.text.small", 1.0), ("medium", "look.text.medium", 1.12), ("large", "look.text.large", 1.25), ("xlarge", "look.text.xlarge", 1.4)];

fn text_size(s: &State) -> (&'static str, &'static str, f32) {
    let kept = menu::value(s, "text");
    TEXTS.iter().copied().find(|t| Some(t.0) == kept.as_deref()).unwrap_or(TEXTS[0])
}

/// The text size kept in the menu's file, by its name (`small` when none).
pub(super) fn text_name(s: &State) -> &'static str {
    text_size(s).0
}

/// The names of the text sizes, the default first.
pub(super) fn text_names() -> Vec<&'static str> {
    TEXTS.iter().map(|t| t.0).collect()
}

fn heap_name(mb: Option<u32>) -> String {
    match mb {
        Some(mb) => format!("{mb} MiB"),
        None => format!("512 MiB ({})", t("look.heap.driver_default")),
    }
}

fn console_name(series_s: bool) -> &'static str {
    if series_s { "Xbox Series S" } else { "Xbox Series X" }
}

fn view(s: &State) -> View {
    let chinese = larp_core::i18n::language().starts_with("zh");
    let tabs = tabs(s);
    let tab = s.menu.look.tab.min(tabs.len() - 1);
    let list = rows(&tabs[tab]);
    let at = s.menu.look.row.get(tab).copied().unwrap_or(0).min(list.len().saturating_sub(1));
    let style_words = [t("look.menu_style.new").to_owned(), t("look.menu_style.classic").to_owned()];
    let console_words = [console_name(false).to_owned(), console_name(true).to_owned()];
    let all_bindings = crate::keymap::bindings();
    let rebinding = menu::rebinding_keymap(s).map(|(id, slot)| (id.to_owned(), slot));
    let keybind_slot = s.menu.look.keybind_slot & 1;
    let mut lines = Vec::new();
    let mut picked = 0;
    let mut n = 0;
    let mut pending_any = false;
    let empty_row = |label: String, value: String, values: Vec<String>, control: Control, dim: bool, pending: bool| Line::Row {
        label,
        value,
        secondary: String::new(),
        values,
        control,
        dim,
        pending,
    };
    for section in &tabs[tab].sections {
        lines.push(Line::Heading(upper(t(section.title), chinese)));
        for item in &section.items {
            if n == at {
                picked = lines.len();
            }
            n += 1;
            lines.push(match *item {
                Item::Style => empty_row(
                    t("look.menu_style.label").to_owned(),
                    style_words[usize::from(menu::classic(s))].clone(),
                    style_words.to_vec(),
                    Control::Choice,
                    false,
                    false,
                ),
                Item::Export => empty_row(
                    t("look.share.export.label").to_owned(),
                    t("look.share.export.value").to_owned(),
                    vec![t("look.share.export.value").to_owned()],
                    Control::Action,
                    false,
                    false,
                ),
                Item::Import => empty_row(
                    t("look.share.import.label").to_owned(),
                    t("look.share.import.value").to_owned(),
                    vec![t("look.share.import.value").to_owned()],
                    Control::Action,
                    false,
                    false,
                ),
                Item::Recommend => empty_row(
                    t("recommend.row.label").to_owned(),
                    t("recommend.row.value").to_owned(),
                    vec![t("recommend.row.value").to_owned()],
                    Control::Action,
                    false,
                    false,
                ),
                Item::Restart => empty_row(
                    t("look.restart.label").to_owned(),
                    t("look.restart.value").to_owned(),
                    vec![t("look.restart.value").to_owned()],
                    Control::Action,
                    false,
                    false,
                ),
                Item::KeybindSearch => {
                    let query = s.menu.look.keybind_search.trim();
                    let active = s.menu.look.keybind_searching;
                    let shown = if active {
                        format!("{}|", s.menu.look.keybind_search)
                    } else if query.is_empty() {
                        t("look.keybinds.search.placeholder").to_owned()
                    } else {
                        s.menu.look.keybind_search.clone()
                    };
                    let match_count = if query.is_empty() {
                        String::new()
                    } else {
                        list.iter().filter(|i| matches!(i, Item::Keybind(_))).count().to_string()
                    };
                    Line::Row {
                        label: t("look.keybinds.search.label").to_owned(),
                        value: shown,
                        secondary: match_count,
                        values: Vec::new(),
                        control: Control::Search { active },
                        dim: !active && query.is_empty(),
                        pending: !query.is_empty(),
                    }
                }
                Item::KeybindResetAll => empty_row(
                    t("look.keybinds.reset_all.label").to_owned(),
                    t("look.keybinds.reset_all.value").to_owned(),
                    vec![t("look.keybinds.reset_all.value").to_owned()],
                    Control::Action,
                    false,
                    false,
                ),
                Item::Keybind(idx) => {
                    if let Some(b) = all_bindings.get(idx) {
                        let slot_txt = |k: Option<u32>| k.map(crate::keymap::pretty_key).unwrap_or_else(|| "—".to_owned());
                        let cap = rebinding.as_ref().and_then(|(id, slot)| (*id == b.id).then_some(*slot));
                        Line::Row {
                            label: crate::keymap::pretty_action(&b.id),
                            value: slot_txt(b.keys[0]),
                            secondary: slot_txt(b.keys[1]),
                            values: Vec::new(),
                            control: Control::Keypair { active_slot: keybind_slot, capturing: cap },
                            dim: false,
                            pending: b.differs(),
                        }
                    } else {
                        empty_row(String::new(), "—".to_owned(), Vec::new(), Control::Action, true, false)
                    }
                }
                Item::KeyboardDriving => {
                    let on = mouse::keyboard_driving_wanted();
                    // (Never pending a restart: it applies at once, or this build does not have it.)
                    empty_row(
                        t("controls.keyboard_driving.label").to_owned(),
                        t(if on { "menu.choice.on" } else { "menu.choice.off" }).to_owned(),
                        vec![t("menu.choice.off").to_owned(), t("menu.choice.on").to_owned()],
                        Control::Switch(on),
                        false,
                        false,
                    )
                }
                Item::Text => empty_row(
                    t("look.text.label").to_owned(),
                    t(text_size(s).1).to_owned(),
                    TEXTS.iter().map(|x| t(x.1).to_owned()).collect(),
                    Control::Choice,
                    false,
                    false,
                ),
                Item::Heap => {
                    let read = super::extra::heap();
                    let pending = super::extra::asked().is_some_and(|a| Some(Some(a)) != read);
                    pending_any |= pending;
                    let shown = super::extra::asked().map(Some).or(read);
                    empty_row(
                        t("look.heap.label").to_owned(),
                        shown.map_or_else(|| t("look.heap.unknown").to_owned(), heap_name),
                        super::extra::HEAPS.iter().map(|&mb| heap_name(Some(mb))).collect(),
                        Control::Choice,
                        read.is_none(),
                        pending,
                    )
                }
                Item::Start(i) => {
                    let o = &super::extra::STARTS[i];
                    let at = super::extra::current(s, i);
                    let fixed = super::extra::fixed(i);
                    let values: Vec<String> = o.values.iter().map(|v| super::extra::name(v.1).to_owned()).collect();
                    let off_on = o.values.len() == 2 && o.values.iter().all(|v| v.1.starts_with("menu.choice.o"));
                    empty_row(
                        t(&format!("look.start.{}.label", o.key)).to_owned(),
                        values[at].clone(),
                        values,
                        if off_on { Control::Switch(o.values[at].0 == "1") } else { Control::Choice },
                        fixed,
                        false,
                    )
                }
                Item::See => empty_row(
                    t("look.see.label").to_owned(),
                    format!("{} %", menu::see(s)),
                    menu::SEES.iter().map(|v| format!("{v} %")).collect(),
                    Control::Choice,
                    false,
                    false,
                ),
                Item::Console => {
                    let chosen = menu::series_s(s);
                    let running = crate::console::current() == crate::console::Console::SeriesS;
                    let pending = !menu::console_fixed() && chosen != running;
                    pending_any |= pending;
                    empty_row(
                        t("look.console.label").to_owned(),
                        console_words[usize::from(chosen)].clone(),
                        console_words.to_vec(),
                        Control::Choice,
                        menu::console_fixed(),
                        pending,
                    )
                }
                Item::Opt(o) => {
                    let opt = &s.opts[o];
                    let label = menu::setting_label(opt.def).to_owned();
                    match &opt.env {
                        Some((text, _)) => empty_row(
                            label,
                            text.clone(),
                            vec![text.clone()],
                            Control::Choice,
                            true,
                            false,
                        ),
                        None => {
                            let values: Vec<String> = std::iter::once(opt.display_text(None))
                                .chain((0..opt.def.choices.len()).map(|i| opt.display_text(Some(i))))
                                .collect();
                            let texts: Vec<&str> = opt.def.choices.iter().map(|c| c.text).collect();
                            let control = match opt.wanted {
                                Some(i) if texts == ["off", "on"] => Control::Switch(i == 1),
                                _ => Control::Choice,
                            };
                            let pending = opt.wanted != opt.running && matches!(opt.when(s.live), When::Start(_));
                            pending_any |= pending;
                            let values: Vec<String> = values.into_iter().enumerate().map(|(j, v)| with_size(s, opt, j.checked_sub(1), v)).collect();
                            let value = with_size(s, opt, opt.wanted, opt.display_text(opt.wanted));
                            empty_row(label, value, values, control, unused(s, opt), pending)
                        }
                    }
                }
            });
        }
    }
    let (help_title, help_text, options, mut notes) = match list.get(at) {
        Some(Item::Style) => (
            t("look.menu_style.label").to_owned(),
            t("look.menu_style.about").to_owned(),
            vec![(style_words[0].clone(), !menu::classic(s)), (style_words[1].clone(), menu::classic(s))],
            Vec::new(),
        ),
        Some(Item::Export) => (
            t("look.share.export.label").to_owned(),
            larp_core::i18n::format("look.share.export.about", &[&super::share::FILE_NAME]),
            Vec::new(),
            vec![t("look.share.effect").to_owned()],
        ),
        Some(Item::Import) => (
            t("look.share.import.label").to_owned(),
            t("look.share.import.about").to_owned(),
            Vec::new(),
            vec![t("look.share.effect").to_owned()],
        ),
        Some(Item::Recommend) => (
            t("recommend.row.label").to_owned(),
            t("recommend.row.about").to_owned(),
            Vec::new(),
            Vec::new(),
        ),
        Some(Item::Restart) => (
            t("look.restart.label").to_owned(),
            t("look.restart.about").to_owned(),
            Vec::new(),
            Vec::new(),
        ),
        Some(Item::KeyboardDriving) => (
            t("controls.keyboard_driving.label").to_owned(),
            t("controls.about.keyboard_driving").to_owned(),
            vec![
                (t("menu.choice.off").to_owned(), !mouse::keyboard_driving_wanted()),
                (t("menu.choice.on").to_owned(), mouse::keyboard_driving_wanted()),
            ],
            Vec::new(),
        ),
        Some(Item::Text) => (
            t("look.text.label").to_owned(),
            t("look.text.about").to_owned(),
            TEXTS.iter().map(|x| (t(x.1).to_owned(), x.0 == text_size(s).0)).collect(),
            Vec::new(),
        ),
        Some(Item::Heap) => {
            let read = super::extra::heap();
            let mut notes = vec![t("look.heap.admin").to_owned()];
            if read.is_none() {
                notes.push(t("look.heap.unknown").to_owned());
            }
            if let Some(a) = super::extra::asked() {
                notes.push(format!("\t{}", larp_core::i18n::format("look.heap.asked", &[&heap_name(Some(a))])));
            }
            (
                t("look.heap.label").to_owned(),
                t("look.heap.about").to_owned(),
                super::extra::HEAPS.iter().map(|&mb| (heap_name(Some(mb)), read == Some(Some(mb)))).collect(),
                notes,
            )
        }
        Some(&Item::Start(i)) => {
            let o = &super::extra::STARTS[i];
            let at = super::extra::current(s, i);
            let mut notes = if matches!(
                o.key,
                "display_mode"
                    | "graphics_preset"
                    | "hdr_paper_white"
                    | "ds_trigger_strength"
                    | "ds_lightbar"
                    | "haptics_gain"
                    | "sensitivity"
                    | "invert_y"
                    | "wheel_invert"
            ) || o.key.starts_with("panel_")
                || o.key.starts_with("group_")
                || (o.key == "ds_haptics" && crate::modules::gameinput::dualsense_haptics_live())
                || (o.key == "vehicle_auto_center" && crate::vehicle::auto_center_hook_active())
            {
                Vec::new()
            } else {
                vec![t("look.console.next").to_owned()]
            };
            if super::extra::fixed(i) {
                notes.push(larp_core::i18n::format("look.start.fixed_by", &[&o.first.unwrap_or("")]));
            }
            (
                t(&format!("look.start.{}.label", o.key)).to_owned(),
                t(&format!("look.start.{}.about", o.key)).to_owned(),
                o.values.iter().enumerate().map(|(j, v)| (super::extra::name(v.1).to_owned(), j == at)).collect(),
                notes,
            )
        }
        Some(&Item::Keybind(idx)) => {
            if let Some(b) = all_bindings.get(idx) {
                let mut options = Vec::with_capacity(2);
                for slot in 0..2 {
                    let cur = b.keys[slot].map(crate::keymap::pretty_key).unwrap_or_else(|| t("look.keybinds.unbound").to_owned());
                    let def = b.defaults[slot].map(crate::keymap::pretty_key).unwrap_or_else(|| t("look.keybinds.unbound").to_owned());
                    let tag = larp_core::i18n::format(
                        if slot == 0 { "look.keybinds.slot_primary" } else { "look.keybinds.slot_secondary" },
                        &[&cur, &def],
                    );
                    options.push((tag, keybind_slot == slot));
                }
                let mut notes = Vec::new();
                if rebinding.as_ref().is_some_and(|(id, _)| *id == b.id) {
                    notes.push(t("look.keybinds.listening_hint").to_owned());
                } else {
                    notes.push(format!("\t{}", t("look.keybinds.usage_hint")));
                }
                for conflict in crate::keymap::conflicts() {
                    let other = if conflict.first == b.id {
                        Some(&conflict.second)
                    } else if conflict.second == b.id {
                        Some(&conflict.first)
                    } else {
                        None
                    };
                    if let Some(other) = other {
                        let key_name = conflict.key.strip_prefix("KEY_").unwrap_or(&conflict.key).replace('_', " ");
                        let other_label = crate::keymap::pretty_action(other);
                        notes.push(larp_core::i18n::format("look.keybinds.conflict_note", &[&key_name, &other_label]));
                    }
                }
                (
                    crate::keymap::pretty_action(&b.id),
                    t("look.keybinds.item_about").to_owned(),
                    options,
                    notes,
                )
            } else {
                (String::new(), String::new(), Vec::new(), Vec::new())
            }
        }
        Some(Item::KeybindSearch) => {
            let mut notes = Vec::new();
            if s.menu.look.keybind_searching {
                notes.push(t("look.keybinds.search.typing_hint").to_owned());
            } else {
                notes.push(format!("\t{}", t("look.keybinds.search.usage_hint")));
            }
            (
                t("look.keybinds.search.label").to_owned(),
                t("look.keybinds.search.about").to_owned(),
                Vec::new(),
                notes,
            )
        }
        Some(Item::KeybindResetAll) => (
            t("look.keybinds.reset_all.label").to_owned(),
            t("look.keybinds.reset_all.about").to_owned(),
            Vec::new(),
            vec![format!("\t{}", t("look.keybinds.reset_all.note"))],
        ),
        Some(Item::See) => (
            t("look.see.label").to_owned(),
            t("look.see.about").to_owned(),
            menu::SEES.iter().map(|&v| (format!("{v} %"), v == menu::see(s))).collect(),
            Vec::new(),
        ),
        Some(Item::Console) => {
            let chosen = menu::series_s(s);
            let running = crate::console::current() == crate::console::Console::SeriesS;
            let mut notes = vec![t("look.console.next").to_owned()];
            if menu::console_fixed() {
                notes.push(t("look.console.cli").to_owned());
            }
            notes.push(format!("\t{}", larp_core::i18n::format("menu.status.this_run", &[&console_name(running)])));
            (
                t("look.console.label").to_owned(),
                t("look.console.about").to_owned(),
                vec![(console_words[0].clone(), !chosen), (console_words[1].clone(), chosen)],
                notes,
            )
        }
        Some(&Item::Opt(o)) => {
            let opt = &s.opts[o];
            // The default named for whose it is: the game's or the layer's.
            let layer = opt.def.target.layer_default().is_some();
            let short = larp_core::i18n::text(if layer { "menu.value.default" } else { "menu.value.title" });
            let shown = opt.display_text(None);
            let whose = t(if layer { "look.default.layer_name" } else { "look.default.title_name" });
            // "Default (Larp): DLSS ...", the value known after a colon.
            let detail = shown.strip_prefix(short).map(str::trim).and_then(|d| d.strip_prefix('(')).and_then(|d| d.strip_suffix(')'));
            let default_text = match detail {
                Some(d) if !d.is_empty() => format!("{whose}: {d}"),
                _ => whose.to_owned(),
            };
            let mut options = vec![(with_size(s, opt, None, default_text), opt.wanted.is_none())];
            options.extend((0..opt.def.choices.len()).map(|i| (with_size(s, opt, Some(i), opt.display_text(Some(i))), opt.wanted == Some(i))));
            let mut notes = Vec::new();
            if matches!(opt.def.key, "scaling_mode" | "upscaler_mode") {
                let (w, h) = output_size(s);
                notes.push(larp_core::i18n::format("look.res.output", &[&format!("{w} × {h}")]));
                if unused(s, opt) {
                    notes.push(t(if opt.def.key == "scaling_mode" { "look.res.unused_upscaler" } else { "look.res.needs_upscaler" }).to_owned());
                }
            }
            match (&opt.env, opt.def.env) {
                (Some((text, _)), Some(var)) => notes.push(larp_core::i18n::format("menu.effect.env", &[&var, text])),
                _ => {
                    let when = opt.when(s.live);
                    let soon = matches!(when, When::Now | When::Reset);
                    let running = if opt.wanted != opt.running && !soon {
                        larp_core::i18n::format("menu.status.this_run", &[&opt.display_text(opt.running)])
                    } else {
                        super::ours_status(opt.def.target)
                    };
                    // A line after a tab: plain help under the pink note, in white.
                    notes.push(format!("{}\t{running}", super::file::when_localized(when)));
                }
            }
            if opt.env.is_none() {
                // What the first value, the default, is.
                let key = if opt.def.target.layer_default().is_some() { "look.default.layer" } else { "look.default.title" };
                notes.push(format!("	{}", t(key)));
            }
            if s.manager.is_none() && opt.def.target.in_block() {
                notes.push(t("menu.status.no_hooks").to_owned());
            }
            (menu::setting_label(opt.def).to_owned(), menu::setting_about(opt.def).to_owned(), options, notes)
        }
        None => (String::new(), String::new(), Vec::new(), Vec::new()),
    };
    if tabs[tab].sections.iter().any(|s| s.title == "look.section.untested") {
        notes.push(format!("\t{}", t("menu.page_about.untested")));
    }
    let foot_note = match &s.menu.note {
        Some(note) => Some(note.clone()),
        None if s.menu.look.keybind_searching => Some(t("look.keybinds.search.typing_hint").to_owned()),
        None if pending_any => Some(t("look.pending_restart").to_owned()),
        None => None,
    };
    let tab_groups = tabs
        .iter()
        .map(|t_| {
            let group_key = match t_.name {
                "look.tab.display" | "look.tab.hud" | "look.tab.memory" => "look.side.system",
                "look.tab.controls" | "look.tab.keybinds" => "look.side.input",
                _ => "look.side.graphics",
            };
            (upper(t(group_key), chinese), upper(t(t_.name), chinese))
        })
        .collect();
    View {
        chinese,
        title: t("look.title").to_owned(),
        tab_groups,
        tabs: tabs.iter().map(|t_| upper(t(t_.name), chinese)).collect(),
        tab,
        lines,
        picked,
        help_title: upper(&help_title, chinese),
        help_text,
        options,
        choosing: s.menu.look.choosing,
        notes,
        foot_note,
        pad: s.menu.look.pad,
        ask_reset: s.menu.look.ask_reset,
        see: menu::see(s),
        text: text_size(s).2,
        hdr_active: larp_gpu::hdr::hdr_active(),
        capturing: rebinding.is_some() || s.menu.look.keybind_searching,
        words: Words {
            options: t("look.options").to_owned(),
            buttons: [
                (upper(t("look.foot.reset_all"), chinese), 'Y'),
                (upper(t("look.foot.reset_default"), chinese), 'X'),
                (upper(t("look.foot.switch_tab"), chinese), 'T'),
                (upper(t("look.foot.select"), chinese), 'A'),
                (upper(t("look.foot.back"), chinese), 'B'),
            ],
            reset_title: upper(t("look.reset.title"), chinese),
            reset_text: t("look.reset.text").to_owned(),
            yes: upper(t("look.reset.yes"), chinese),
            no: upper(t("look.reset.no"), chinese),
        },
    }
}

fn opt_of<'a>(s: &'a State, key: &str) -> Option<&'a super::Opt> {
    s.opts.iter().find(|o| o.def.key == key)
}

/// The value an option has in the file (the environment's first), if any.
fn value_of(opt: &super::Opt) -> Option<f64> {
    match &opt.env {
        Some((_, v)) => Some(*v),
        None => opt.wanted.map(|i| opt.def.choices[i].value),
    }
}

/// The output size chosen (at the next start), else the console's default.
fn output_size(s: &State) -> (u32, u32) {
    match opt_of(s, "resolution").and_then(value_of) {
        Some(v) => larp_game::settings::size_of(v),
        None if crate::console::current() == crate::console::Console::SeriesS => (1920, 1080),
        None => (3840, 2160),
    }
}

/// Whether DLSS or FSR upscales (the default is the layer's DLSS or FSR).
fn upscaler_on(s: &State) -> bool {
    opt_of(s, "upscaler").and_then(value_of).is_none_or(|v| v != 0.0)
}

/// Whether the option does nothing as the others stand.
fn unused(s: &State, opt: &super::Opt) -> bool {
    match opt.def.key {
        "scaling_mode" => upscaler_on(s),
        "upscaler_mode" => !upscaler_on(s),
        _ => false,
    }
}

/// The render size of a value of the render scale or of the upscaler's mode,
/// after its name: "2/3 · 1280 × 720".
fn with_size(s: &State, opt: &super::Opt, pick: Option<usize>, text: String) -> String {
    let (w, h) = output_size(s);
    let size = match opt.def.key {
        "scaling_mode" => {
            let i = match pick {
                Some(i) => Some(i),
                None => opt.title.map(|v| v as usize),
            };
            i.and_then(|i| opt.def.choices.get(i)).and_then(|c| {
                let (a, b) = c.text.split_once('/')?;
                let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
                Some(((w as f64 * a / b).round() as u32, (h as f64 * a / b).round() as u32))
            })
        }
        "upscaler_mode" => {
            let r = match &opt.env {
                Some((_, v)) => *v,
                None => pick.map_or(0.5, |i| opt.def.choices[i].value),
            };
            let side = |x: u32| (((x as f64 * r) / 16.0).round() as u32 * 16).max(16);
            Some((side(w), side(h)))
        }
        _ => None,
    };
    match size {
        Some((a, b)) => format!("{text} · {a} × {b}"),
        None => text,
    }
}

/// Shows the menu as it stands in the new look, from the next present on.
/// False if it cannot be (the caller shows the classic panel).
pub(super) fn show(s: &State) -> bool {
    if s.opts.is_empty() {
        return false;
    }
    let v = view(s);
    // A first painting here, small, tells whether GDI paints at all.
    if paint(&v, 320, 180).is_none() {
        return false;
    }
    larp_gpu::overlay::show_painted(Arc::new(move |w, h| paint(&v, w, h)));
    true
}

// ---------------------------------------------------------------- painting

type Rgb = (u8, u8, u8);

const BG_TL: Rgb = (0x0B, 0x0F, 0x17);
const BG_BL: Rgb = (0x07, 0x0A, 0x10);
const BG_TR: Rgb = (0x10, 0x18, 0x24);
const BG_BR: Rgb = (0x09, 0x0D, 0x15);
const PANEL_BG: Rgb = (0x10, 0x15, 0x20);
const PANEL_BORDER: Rgb = (0x22, 0x2C, 0x3C);
const CARD_BG: Rgb = (0x13, 0x19, 0x25);
const CARD_BORDER: Rgb = (0x20, 0x2A, 0x3A);
const CARD_PICKED: Rgb = (0x15, 0x26, 0x38);
const CHIP_BG: Rgb = (0x1A, 0x22, 0x30);
const CHIP_BORDER: Rgb = (0x30, 0x3E, 0x52);
const CYAN: Rgb = (0x22, 0xD3, 0xEE);
const CYAN_SOFT: Rgb = (0x67, 0xE8, 0xF9);
const CYAN_DARK: Rgb = (0x10, 0x3B, 0x4A);
const AMBER: Rgb = (0xFB, 0x92, 0x3C);
const AMBER_DARK: Rgb = (0x45, 0x22, 0x0C);
const WHITE: Rgb = (0xF1, 0xF5, 0xF9);
const PURE_WHITE: Rgb = (0xFF, 0xFF, 0xFF);
const MUTED: Rgb = (0x94, 0xA3, 0xB8);
const DIM: Rgb = (0x64, 0x74, 0x8B);
const INK: Rgb = (0x08, 0x10, 0x18);

const TITLE_FACE: &str = "Segoe UI";
const HEAD_FACE: &str = "Segoe UI";
const BODY_FACE: &str = "Segoe UI";
const CHINESE_FACE: &str = "Microsoft YaHei UI";

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
struct GdiSize {
    cx: i32,
    cy: i32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut c_void,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, object: *mut c_void) -> *mut c_void;
    fn DeleteObject(object: *mut c_void) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> *mut c_void;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn TextOutW(hdc: *mut c_void, x: i32, y: i32, text: *const u16, count: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: *mut c_void, text: *const u16, count: i32, size: *mut GdiSize) -> i32;
    fn GdiFlush() -> i32;
}

const TRANSPARENT: i32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const DEFAULT_CHARSET: u32 = 1;

type Font = (&'static str, u32, i32);

/// A DIB section to paint on: shapes into its pixels, text with GDI as it
/// comes (GDI leaves the alpha byte of the pixels it touched at 0, which
/// [`Canvas::finish`] makes solid).
struct Canvas {
    dc: *mut c_void,
    bitmap: *mut c_void,
    old: *mut c_void,
    bits: *mut u8,
    w: i32,
    h: i32,
    fonts: HashMap<Font, *mut c_void>,
    chinese: bool,
}

impl Canvas {
    fn new(w: u32, h: u32, chinese: bool) -> Option<Canvas> {
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: size_of::<BitmapInfoHeader>() as u32,
                width: w as i32,
                height: -(h as i32),
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };
        // SAFETY: a DC and a DIB section of our own, released in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT);
            Some(Canvas { dc, bitmap, old, bits: bits.cast(), w: w as i32, h: h as i32, fonts: HashMap::new(), chinese })
        }
    }

    fn px(&mut self) -> &mut [u8] {
        // SAFETY: the DIB section's pixels, 4 bytes each, ours while the canvas lives; GDI's
        // drawing so far is finished first.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn font(&mut self, (face, px, weight): Font) -> *mut c_void {
        let face = if self.chinese { CHINESE_FACE } else { face };
        *self.fonts.entry((face, px, weight)).or_insert_with(|| {
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // SAFETY: a font of our own, deleted in `drop`.
            unsafe { CreateFontW(-(px as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, name.as_ptr()) }
        })
    }

    fn width(&mut self, text: &str, font: Font) -> f32 {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = GdiSize { cx: 0, cy: 0 };
        // SAFETY: our DC and font; the text and size are ours.
        unsafe {
            SelectObject(self.dc, f);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
        }
        size.cx as f32
    }

    /// Text at `x` with its middle at `mid`.
    fn text(&mut self, x: f32, mid: f32, text: &str, font: Font, (r, g, b): Rgb) {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let top = mid - font.1 as f32 * 0.67;
        // SAFETY: our DC and font; the text is ours.
        unsafe {
            SelectObject(self.dc, f);
            SetTextColor(self.dc, u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
            TextOutW(self.dc, x.round() as i32, top.round() as i32, wide.as_ptr(), wide.len() as i32);
        }
    }

    fn text_right(&mut self, right: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.width(text, font);
        self.text(right - w, mid, text, font, rgb);
    }

    /// `text` cut with "…" to fit `room`.
    fn fitted(&mut self, text: &str, font: Font, room: f32) -> String {
        if self.width(text, font) <= room {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        for n in (0..chars.len()).rev() {
            let cut = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
            if self.width(&cut, font) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// `text` broken into lines no wider than `room`.
    fn wrap(&mut self, text: &str, font: Font, room: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        let cjk = text.chars().any(|c| larp_core::i18n::char_width(c) > 1);
        let pieces: Vec<String> =
            if cjk { text.chars().map(String::from).collect() } else { text.split_whitespace().map(|w| format!("{w} ")).collect() };
        for p in pieces {
            let next = format!("{line}{p}");
            if !line.is_empty() && self.width(next.trim_end(), font) > room {
                lines.push(line.trim_end().to_owned());
                line = p;
            } else {
                line = next;
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        lines
    }

    /// `rgb` over pixel `(x, y)` by `a`; `solid`: the pixel becomes as solid as that much of it.
    fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, (r, g, b): Rgb, a: f32, solid: bool) {
        if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (y * w + x) as usize * 4;
        let p = &mut px[i..i + 4];
        p[0] = mix(p[0], b, a);
        p[1] = mix(p[1], g, a);
        p[2] = mix(p[2], r, a);
        if solid {
            let old = if p[3] == 0 { 255.0 } else { f32::from(p[3]) };
            p[3] = (old + (255.0 - old) * a).round().clamp(1.0, 255.0) as u8;
        }
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: Rgb, a: f32, solid: bool) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, a * cx * cy, solid);
            }
        }
    }

    fn gradient(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, left: Rgb, right: Rgb) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let span = (x1 - x0).max(1.0);
        for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
            let t = ((x as f32 + 0.5 - x0) / span).clamp(0.0, 1.0);
            let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
            let c = mix_rgb(left, right, t);
            for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
                let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, c, cx * cy, true);
            }
        }
    }

    /// A shape by its signed distance (negative inside) over its box, smoothed at the edge.
    fn shape(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a: f32, solid: bool, d: impl Fn(f32, f32) -> f32) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let cover = (0.5 - d(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    Self::put(px, w, h, x, y, rgb, a * cover, solid);
                }
            }
        }
    }

    fn capsule(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: Rgb) {
        let r = h / 2.0;
        let (ax, bx, cy) = (x + r, x + w - r, y + r);
        self.shape((x, y, x + w, y + h), rgb, 1.0, true, |px, py| {
            let qx = px.clamp(ax, bx);
            ((px - qx).powi(2) + (py - cy).powi(2)).sqrt() - r
        });
    }

    fn rounded_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, rgb: Rgb, a: f32, solid: bool) {
        let r = r.min((x1 - x0) * 0.5).min((y1 - y0) * 0.5).max(0.0);
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let (hx, hy) = ((x1 - x0) * 0.5 - r, (y1 - y0) * 0.5 - r);
        self.shape((x0, y0, x1, y1), rgb, a, solid, |px, py| {
            let dx = (px - cx).abs() - hx;
            let dy = (py - cy).abs() - hy;
            dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
        });
    }

    fn rounded_outline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, t: f32, rgb: Rgb, a: f32) {
        let r = r.min((x1 - x0) * 0.5).min((y1 - y0) * 0.5).max(0.0);
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let (hx, hy) = ((x1 - x0) * 0.5 - r, (y1 - y0) * 0.5 - r);
        let half_t = t * 0.5;
        self.shape((x0 - half_t, y0 - half_t, x1 + half_t, y1 + half_t), rgb, a, true, |px, py| {
            let dx = (px - cx).abs() - hx;
            let dy = (py - cy).abs() - hy;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            dist.abs() - half_t
        });
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: Rgb) {
        self.shape((cx - r, cy - r, cx + r, cy + r), rgb, 1.0, true, |px, py| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r);
    }

    fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, rgb: Rgb) {
        self.shape((cx - r - t, cy - r - t, cx + r + t, cy + r + t), rgb, 1.0, true, |px, py| {
            (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs() - t / 2.0
        });
    }

    fn line(&mut self, (ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32, rgb: Rgb) {
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r = t / 2.0;
        let b = (ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r);
        self.shape(b, rgb, 1.0, true, |px, py| {
            let s = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
            ((px - ax - s * dx).powi(2) + (py - ay - s * dy).powi(2)).sqrt() - r
        });
    }

    /// A chevron pointing left or right, its middle at `(x, y)`, `h` high.
    fn chevron(&mut self, x: f32, y: f32, h: f32, right: bool, rgb: Rgb) {
        let w = h * 0.45 * if right { 1.0 } else { -1.0 };
        let t = (h * 0.13).max(1.4);
        self.line((x - w / 2.0, y - h / 2.0), (x + w / 2.0, y), t, rgb);
        self.line((x + w / 2.0, y), (x - w / 2.0, y + h / 2.0), t, rgb);
    }

    /// The picture as RGBA: GDI's letters (alpha left at 0) made solid.
    fn finish(mut self) -> Vec<[u8; 4]> {
        self.px().chunks_exact(4).map(|p| [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }]).collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: objects created by `new` and `font`, deselected before deletion.
        unsafe {
            SelectObject(self.dc, self.old);
            for &f in self.fonts.values() {
                DeleteObject(f);
            }
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn mix(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round().clamp(0.0, 255.0) as u8
}

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}

/// The reference's measures scaled into the picture: `k` reference pixels to one, and the
/// 16:9 area's corner.
#[derive(Clone, Copy)]
struct Geo {
    k: f32,
    ox: f32,
    oy: f32,
    /// The text's own scale ([`TEXTS`]).
    text: f32,
}

impl Geo {
    fn x(&self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    fn y(&self, v: f32) -> f32 {
        self.oy + v * self.k
    }
    fn s(&self, v: f32) -> f32 {
        v * self.k
    }
    fn px(&self, v: f32) -> u32 {
        (v * self.k * self.text).round().max(8.0) as u32
    }
}

/// A row's control at the right of the card, ending at `right_edge`.
#[allow(clippy::too_many_arguments)]
fn draw_control(
    c: &mut Canvas,
    geo: Geo,
    control: Control,
    value: &str,
    secondary: &str,
    values: &[String],
    mid: f32,
    right_edge: f32,
    picked: bool,
    dim: bool,
    font: Font,
    label_end: f32,
    yes_no: (&str, &str),
) {
    let ink = if picked { PURE_WHITE } else if dim { DIM } else { WHITE };
    let chevron_h = geo.s(15.0);
    match control {
        Control::Switch(on) => {
            let (wd, ht) = (geo.s(54.0), geo.s(26.0));
            let x = right_edge - wd;
            let track = if on { CYAN } else { CHIP_BG };
            c.capsule(x, mid - ht / 2.0, wd, ht, track);
            if !on {
                c.rounded_outline(x, mid - ht / 2.0, x + wd, mid + ht / 2.0, ht / 2.0, geo.s(1.4).max(1.0), CHIP_BORDER, 1.0);
            }
            let r = ht / 2.0 - geo.s(3.5);
            let cx = if on { x + wd - ht / 2.0 } else { x + ht / 2.0 };
            c.disc(cx, mid, r, if on { INK } else { PURE_WHITE });
            c.text_right(x - geo.s(14.0), mid, if on { yes_no.0 } else { yes_no.1 }, font, if on { CYAN_SOFT } else { MUTED });
        }
        Control::Choice => {
            let right_x = right_edge - geo.s(8.0);
            let left_x = right_edge - geo.s(34.0);
            let mut end = if values.len() > 1 { right_edge - geo.s(52.0) } else { right_edge };
            let at = values.iter().position(|v| v == value);
            if let (Some(i), true) = (at, values.len() > 1) {
                let count = format!("{}/{}", i + 1, values.len());
                let cf = (BODY_FACE, geo.px(17.0), 400);
                c.text_right(end, mid, &count, cf, MUTED);
                end -= c.width(&count, cf) + geo.s(14.0);
            }
            let room = (end - label_end - geo.s(28.0)).max(geo.s(160.0));
            let shown = c.fitted(value, font, room);
            c.text_right(end, mid, &shown, font, if picked { CYAN_SOFT } else { ink });
            if values.len() > 1 {
                let ch_col = if picked { CYAN } else { MUTED };
                c.chevron(left_x, mid, chevron_h, false, ch_col);
                c.chevron(right_x, mid, chevron_h, true, ch_col);
            }
        }
        Control::Action => {
            let pad_x = geo.s(18.0);
            let tw = c.width(value, font).min(geo.s(210.0));
            let bw = tw + pad_x * 2.0;
            let bh = geo.s(32.0);
            let bx0 = right_edge - bw;
            let fill = if picked { CYAN_DARK } else { CHIP_BG };
            let border = if picked { CYAN } else { CHIP_BORDER };
            c.rounded_rect(bx0, mid - bh / 2.0, right_edge, mid + bh / 2.0, geo.s(8.0), fill, 1.0, true);
            c.rounded_outline(bx0, mid - bh / 2.0, right_edge, mid + bh / 2.0, geo.s(8.0), geo.s(1.4).max(1.0), border, 1.0);
            let shown = c.fitted(value, font, tw);
            let sw = c.width(&shown, font);
            c.text(bx0 + (bw - sw) / 2.0, mid, &shown, font, if picked { PURE_WHITE } else { WHITE });
        }
        Control::Search { active } => {
            let bw = geo.s(380.0);
            let bh = geo.s(34.0);
            let bx0 = right_edge - bw;
            let (by0, by1) = (mid - bh / 2.0, mid + bh / 2.0);
            let (fill, border, text_col) = if active {
                (AMBER_DARK, AMBER, PURE_WHITE)
            } else if picked {
                (CYAN_DARK, CYAN, if dim { MUTED } else { PURE_WHITE })
            } else {
                (CHIP_BG, CHIP_BORDER, if dim { DIM } else { WHITE })
            };
            c.rounded_rect(bx0, by0, right_edge, by1, geo.s(8.0), fill, 1.0, true);
            c.rounded_outline(
                bx0,
                by0,
                right_edge,
                by1,
                geo.s(8.0),
                geo.s(if active || picked { 1.7 } else { 1.2 }).max(1.0),
                border,
                1.0,
            );
            let mut text_room = bw - geo.s(24.0);
            if !secondary.is_empty() {
                let cf = (BODY_FACE, geo.px(15.0), 700);
                let cw = (c.width(secondary, cf) + geo.s(16.0)).max(geo.s(28.0));
                let cx1 = right_edge - geo.s(6.0);
                let cx0 = cx1 - cw;
                let ch = geo.s(22.0);
                c.rounded_rect(cx0, mid - ch / 2.0, cx1, mid + ch / 2.0, geo.s(6.0), PANEL_BG, 0.95, true);
                let sw = c.width(secondary, cf);
                c.text(cx0 + (cw - sw) / 2.0, mid, secondary, cf, if active { AMBER } else { CYAN_SOFT });
                text_room = (cx0 - bx0 - geo.s(20.0)).max(geo.s(80.0));
            }
            let shown = c.fitted(value, font, text_room);
            c.text(bx0 + geo.s(12.0), mid, &shown, font, text_col);
        }
        Control::Keypair { active_slot, capturing } => {
            let kf = (BODY_FACE, geo.px(18.0), 600);
            let chip_h = geo.s(32.0);
            let gap = geo.s(10.0);
            let slots = [(0usize, value), (1usize, secondary)];
            let widths: [f32; 2] = slots.map(|(_, txt)| (c.width(txt, kf) + geo.s(24.0)).clamp(geo.s(92.0), geo.s(176.0)));
            let xs = [right_edge - widths[1] - gap - widths[0], right_edge - widths[1]];
            for ((slot, txt), (x0, wd)) in slots.into_iter().zip(xs.into_iter().zip(widths)) {
                let x1 = x0 + wd;
                let y0 = mid - chip_h / 2.0;
                let y1 = mid + chip_h / 2.0;
                let is_capturing = capturing == Some(slot);
                let is_active = picked && active_slot == slot;
                let (fill, border, text_col) = if is_capturing {
                    (AMBER_DARK, AMBER, AMBER)
                } else if is_active {
                    (CYAN_DARK, CYAN, PURE_WHITE)
                } else if picked {
                    (CHIP_BG, CHIP_BORDER, WHITE)
                } else {
                    (CHIP_BG, CARD_BORDER, if dim { DIM } else { MUTED })
                };
                c.rounded_rect(x0, y0, x1, y1, geo.s(7.0), fill, 1.0, true);
                c.rounded_outline(x0, y0, x1, y1, geo.s(7.0), geo.s(if is_active || is_capturing { 1.8 } else { 1.2 }).max(1.0), border, 1.0);
                let shown = c.fitted(txt, kf, wd - geo.s(14.0));
                let tw = c.width(&shown, kf);
                c.text(x0 + (wd - tw) / 2.0, mid, &shown, kf, text_col);
            }
        }
    }
}

/// A button's word and its key badge at the foot, ending at `right`. Returns left x.
#[allow(clippy::too_many_arguments)]
fn foot_button(c: &mut Canvas, geo: Geo, right: f32, mid: f32, word: &str, key: char, pad: bool, px: u32) -> f32 {
    let r = geo.s(15.0) * geo.text;
    let gap = geo.s(10.0) * geo.text;
    let key_font = (HEAD_FACE, geo.px(16.0), 700);
    let boxed = |c: &mut Canvas, k: &str| {
        let kw = c.width(k, key_font);
        let key_w = (kw + geo.s(20.0)).max(geo.s(32.0));
        let (x0, y0, x1, y1) = (right - key_w, mid - r, right, mid + r);
        c.rounded_rect(x0, y0, x1, y1, geo.s(6.0), CHIP_BG, 1.0, true);
        c.rounded_outline(x0, y0, x1, y1, geo.s(6.0), geo.s(1.3).max(1.0), CHIP_BORDER, 1.0);
        c.text(x0 + (key_w - kw) / 2.0, mid, k, key_font, CYAN_SOFT);
        key_w
    };
    let key_w = if key == 'T' {
        boxed(c, if pad { "LB / RB" } else { "Q / E" })
    } else if pad {
        let cx = right - r;
        c.disc(cx, mid, r, CHIP_BG);
        c.ring(cx, mid, r - geo.s(1.0), geo.s(1.6), CHIP_BORDER);
        let k = key.to_string();
        let kf = (HEAD_FACE, geo.px(17.0), 700);
        let kw = c.width(&k, kf);
        c.text(cx - kw / 2.0, mid, &k, kf, CYAN_SOFT);
        2.0 * r
    } else {
        boxed(
            c,
            match key {
                'A' => "ENTER",
                'X' => "SPACE",
                'Y' => "F",
                _ => "ESC",
            },
        )
    };
    let font = (HEAD_FACE, px, 600);
    let ww = c.width(word, font);
    let x = right - key_w - gap - ww;
    c.text(x, mid, word, font, MUTED);
    x
}

/// The picture of `v` for an output `w` x `h` in Obsidian Dark Glass + Electric Cyan.
fn paint(v: &View, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if w < 64 || h < 36 {
        return None;
    }
    let mut c = Canvas::new(w, h, v.chinese)?;
    let k = (w as f32 / 1920.0).min(h as f32 / 1080.0);
    let geo = Geo { k, ox: (w as f32 - 1920.0 * k) / 2.0, oy: (h as f32 - 1080.0 * k) / 2.0, text: v.text };

    // Obsidian translucent backdrop (preserves configurable transparency `v.see`).
    {
        let alpha = (255.0 * (1.0 - f32::from(v.see) / 100.0)).round() as u8;
        let (fw, fh) = ((w.max(2) - 1) as f32, (h.max(2) - 1) as f32);
        let px = c.px();
        for y in 0..h as usize {
            let t = y as f32 / fh;
            let (l, r) = (mix_rgb(BG_TL, BG_BL, t), mix_rgb(BG_TR, BG_BR, t));
            for x in 0..w as usize {
                let col = mix_rgb(l, r, x as f32 / fw);
                let i = (y * w as usize + x) * 4;
                px[i..i + 4].copy_from_slice(&[col.2, col.1, col.0, alpha]);
            }
        }
    }

    let line_t = geo.s(1.3).max(1.0);
    let radius_panel = geo.s(14.0);
    let radius_card = geo.s(10.0);
    let title_font = (TITLE_FACE, geo.px(25.0), 700);
    let page_title_font = (TITLE_FACE, geo.px(28.0), 700);
    let group_font = (HEAD_FACE, geo.px(14.0), 700);
    let tab_font = (HEAD_FACE, geo.px(19.0), 600);
    let heading_font = (HEAD_FACE, geo.px(16.0), 700);
    let label_font = (BODY_FACE, geo.px(20.0), 600);
    let value_font = (BODY_FACE, geo.px(19.0), 400);
    let help_title_font = (HEAD_FACE, geo.px(24.0), 700);
    let help_font = (BODY_FACE, geo.px(20.0), 400);
    let help_strong = (BODY_FACE, geo.px(20.0), 600);

    // 1. Left Sidebar (x: 36..296, y: 36..960)
    let (sb_x0, sb_y0, sb_x1, sb_y1) = (geo.x(36.0), geo.y(36.0), geo.x(296.0), geo.y(960.0));
    c.rounded_rect(sb_x0, sb_y0, sb_x1, sb_y1, radius_panel, PANEL_BG, 0.96, true);
    c.rounded_outline(sb_x0, sb_y0, sb_x1, sb_y1, radius_panel, line_t, PANEL_BORDER, 1.0);

    // Brand header + optional HDR10 badge
    c.rounded_rect(geo.x(54.0), geo.y(60.0), geo.x(59.0), geo.y(86.0), geo.s(2.5), CYAN, 1.0, true);
    let title_fit = c.fitted(&v.title, title_font, geo.s(if v.hdr_active { 150.0 } else { 215.0 }));
    c.text(geo.x(68.0), geo.y(73.0), &title_fit, title_font, PURE_WHITE);
    if v.hdr_active {
        let bf = (HEAD_FACE, geo.px(13.0), 700);
        let (bx0, by0, bx1, by1) = (geo.x(222.0), geo.y(61.0), geo.x(278.0), geo.y(85.0));
        c.rounded_rect(bx0, by0, bx1, by1, geo.s(6.0), CYAN_DARK, 1.0, true);
        c.rounded_outline(bx0, by0, bx1, by1, geo.s(6.0), line_t, CYAN, 0.8);
        let tw = c.width("HDR10", bf);
        c.text(bx0 + (bx1 - bx0 - tw) / 2.0, (by0 + by1) / 2.0, "HDR10", bf, CYAN_SOFT);
    }
    c.rect(geo.x(52.0), geo.y(106.0), geo.x(280.0), geo.y(106.0) + line_t, PANEL_BORDER, 0.9, true);

    // Grouped vertical tabs
    let mut sy = 122.0_f32;
    let mut last_group = String::new();
    let sidebar_tabs: Vec<(String, String)> = if v.tab_groups.len() == v.tabs.len() {
        v.tab_groups.clone()
    } else {
        v.tabs.iter().map(|n| (String::new(), n.clone())).collect()
    };
    for (i, (grp, name)) in sidebar_tabs.iter().enumerate() {
        if !grp.is_empty() && *grp != last_group {
            if !last_group.is_empty() {
                sy += 12.0;
            }
            if sy + 24.0 < 905.0 {
                c.text(geo.x(56.0), geo.y(sy + 10.0), grp, group_font, DIM);
            }
            sy += 26.0;
            last_group = grp.clone();
        }
        let active = i == v.tab;
        let (tx0, tx1) = (geo.x(48.0), geo.x(284.0));
        let (ty0, ty1) = (geo.y(sy), geo.y(sy + 38.0));
        if sy + 38.0 <= 905.0 {
            if active {
                c.rounded_rect(tx0, ty0, tx1, ty1, geo.s(8.0), CYAN_DARK, 1.0, true);
                c.rounded_outline(tx0, ty0, tx1, ty1, geo.s(8.0), line_t, CYAN, 0.7);
                c.rounded_rect(tx0 + geo.s(4.0), ty0 + geo.s(7.0), tx0 + geo.s(8.0), ty1 - geo.s(7.0), geo.s(2.0), CYAN, 1.0, true);
            }
            let shown = c.fitted(name, tab_font, geo.s(202.0));
            c.text(geo.x(64.0), (ty0 + ty1) / 2.0, &shown, tab_font, if active { PURE_WHITE } else { MUTED });
        }
        sy += 42.0;
    }

    // Sidebar tab-switch keycap hint at bottom
    {
        let hint_mid = geo.y(930.0);
        let kf = (HEAD_FACE, geo.px(14.0), 700);
        let keys = if v.pad { "LB / RB" } else { "Q / E" };
        let kw = c.width(keys, kf);
        let bw = kw + geo.s(18.0);
        let (kx0, ky0, kx1, ky1) = (geo.x(54.0), hint_mid - geo.s(13.0), geo.x(54.0) + bw, hint_mid + geo.s(13.0));
        c.rounded_rect(kx0, ky0, kx1, ky1, geo.s(5.0), CHIP_BG, 1.0, true);
        c.rounded_outline(kx0, ky0, kx1, ky1, geo.s(5.0), line_t, CHIP_BORDER, 1.0);
        c.text(kx0 + geo.s(9.0), hint_mid, keys, kf, CYAN_SOFT);
        let word = c.fitted(&v.words.buttons[2].0, (BODY_FACE, geo.px(16.0), 600), geo.x(278.0) - kx1 - geo.s(10.0));
        c.text(kx1 + geo.s(10.0), hint_mid, &word, (BODY_FACE, geo.px(16.0), 600), DIM);
    }

    // 2. Center Header & Setting Cards (x: 320..1262, y: 36..960)
    let (cx0, cx1) = (geo.x(320.0), geo.x(1262.0));
    let active_tab_name = v.tabs.get(v.tab).map(String::as_str).unwrap_or("");
    let tab_title = c.fitted(active_tab_name, page_title_font, geo.s(720.0));
    c.text(cx0 + geo.s(6.0), geo.y(64.0), &tab_title, page_title_font, PURE_WHITE);
    c.rect(cx0, geo.y(96.0), cx1, geo.y(96.0) + line_t, PANEL_BORDER, 0.9, true);

    let (top, bottom): (f32, f32) = (112.0, 956.0);
    let mut ys: Vec<(f32, f32)> = Vec::with_capacity(v.lines.len());
    let mut y = top;
    for (i, l) in v.lines.iter().enumerate() {
        let h_item = match l {
            Line::Heading(_) => {
                if i > 0 {
                    y += 14.0;
                }
                38.0
            }
            Line::Row { .. } => 56.0,
        };
        ys.push((y, y + h_item));
        y += h_item;
    }
    let content_end = y;
    let mut scroll: f32 = 0.0;
    if let Some(&(_, end)) = ys.get(v.picked) {
        let at = v.picked;
        let first = if at > 0 && matches!(v.lines[at - 1], Line::Heading(_)) { at - 1 } else { at };
        if end > bottom {
            scroll = end - bottom;
        }
        if ys[first].0 - scroll < top {
            scroll = ys[first].0 - top;
        }
    }
    scroll = scroll.clamp(0.0, (content_end - bottom).max(0.0));

    let yes_no = (t("menu.choice.on"), t("menu.choice.off"));
    let mut counter = (0, 0);
    for (i, (l, &(y0, y1))) in v.lines.iter().zip(&ys).enumerate() {
        if matches!(l, Line::Row { .. }) {
            counter.1 += 1;
            if i == v.picked {
                counter.0 = counter.1;
            }
        }
        let (y0, y1) = (y0 - scroll, y1 - scroll);
        if y0 < top - 0.5 || y1 > bottom + 0.5 {
            continue;
        }
        if matches!(l, Line::Heading(_)) && ys.get(i + 1).is_some_and(|&(_, next)| next - scroll > bottom + 0.5) {
            continue;
        }
        let mid = geo.y((y0 + y1) / 2.0);
        match l {
            Line::Heading(title) => {
                c.text(cx0 + geo.s(6.0), mid + geo.s(2.0), title, heading_font, CYAN_SOFT);
            }
            Line::Row { label, value, secondary, values, control, dim, pending } => {
                let picked = i == v.picked;
                let (cy0, cy1) = (geo.y(y0 + 3.0), geo.y(y1 - 3.0));
                if picked {
                    c.rounded_rect(cx0, cy0, cx1 - geo.s(12.0), cy1, radius_card, CARD_PICKED, 1.0, true);
                    c.rounded_outline(cx0, cy0, cx1 - geo.s(12.0), cy1, radius_card, geo.s(1.5).max(1.0), CYAN, 0.85);
                    c.rounded_rect(
                        cx0 + geo.s(5.0),
                        cy0 + geo.s(10.0),
                        cx0 + geo.s(9.0),
                        cy1 - geo.s(10.0),
                        geo.s(2.0),
                        CYAN,
                        1.0,
                        true,
                    );
                } else {
                    c.rounded_rect(cx0, cy0, cx1 - geo.s(12.0), cy1, radius_card, CARD_BG, 0.92, true);
                    c.rounded_outline(cx0, cy0, cx1 - geo.s(12.0), cy1, radius_card, line_t, CARD_BORDER, 0.9);
                }
                if *pending {
                    c.disc(cx0 + geo.s(19.0), mid, geo.s(3.5), AMBER);
                }
                let max_label_w = match control {
                    Control::Keypair { .. } => geo.s(410.0),
                    Control::Search { .. } => geo.s(430.0),
                    _ => geo.s(470.0),
                };
                let label_txt = c.fitted(label, label_font, max_label_w);
                let ink = if picked { PURE_WHITE } else if *dim { DIM } else { WHITE };
                c.text(cx0 + geo.s(30.0), mid, &label_txt, label_font, ink);
                let label_end = cx0 + geo.s(30.0) + c.width(&label_txt, label_font);
                draw_control(
                    &mut c,
                    geo,
                    *control,
                    value,
                    secondary,
                    values,
                    mid,
                    cx1 - geo.s(30.0),
                    picked,
                    *dim,
                    value_font,
                    label_end,
                    yes_no,
                );
            }
        }
    }

    // Counter pill at top-right of center header ("2 / 24")
    if counter.0 > 0 {
        let cf = (BODY_FACE, geo.px(18.0), 600);
        let txt = format!("{} / {}", counter.0, counter.1);
        let tw = c.width(&txt, cf);
        let (px0, py0, px1, py1) = (cx1 - tw - geo.s(26.0), geo.y(48.0), cx1, geo.y(78.0));
        c.rounded_rect(px0, py0, px1, py1, geo.s(7.0), CHIP_BG, 1.0, true);
        c.rounded_outline(px0, py0, px1, py1, geo.s(7.0), line_t, CHIP_BORDER, 1.0);
        c.text(px0 + geo.s(13.0), (py0 + py1) / 2.0, &txt, cf, MUTED);
    }

    // Scrollbar
    let total = content_end - top;
    if total > bottom - top + 0.5 {
        let (bx0, bx1) = (geo.x(1258.0), geo.x(1263.0));
        let shown = (bottom - top) / total;
        let t0 = top + (bottom - top) * (scroll / total);
        let t1 = (t0 + (bottom - top) * shown).min(bottom);
        c.rounded_rect(bx0, geo.y(top), bx1, geo.y(bottom), geo.s(2.5), CARD_BG, 0.7, true);
        c.rounded_rect(bx0, geo.y(t0), bx1, geo.y(t1), geo.s(2.5), CYAN, 0.75, true);
    }

    // 3. Right Inspector Card (x: 1292..1884, y: 36..960)
    let (ix0, iy0, ix1, iy1) = (geo.x(1292.0), geo.y(36.0), geo.x(1884.0), geo.y(960.0));
    c.rounded_rect(ix0, iy0, ix1, iy1, radius_panel, PANEL_BG, 0.96, true);
    c.rounded_outline(ix0, iy0, ix1, iy1, radius_panel, line_t, PANEL_BORDER, 1.0);

    let (hx0, hx1): (f32, f32) = (1324.0, 1852.0);
    let mut hy = 66.0_f32;
    for l in c.wrap(&v.help_title, help_title_font, geo.s(hx1 - hx0)) {
        if hy > 140.0 {
            break;
        }
        c.text(geo.x(hx0), geo.y(hy), &l, help_title_font, PURE_WHITE);
        hy += 30.0;
    }
    hy += 8.0;
    c.gradient(geo.x(hx0), geo.y(hy), geo.x(hx1), geo.y(hy) + geo.s(2.0).max(1.0), CYAN, PANEL_BORDER);
    hy += 34.0;
    let step = 30.0;
    for l in c.wrap(&v.help_text, help_font, geo.s(hx1 - hx0)) {
        if hy > 860.0 {
            break;
        }
        c.text(geo.x(hx0), geo.y(hy), &l, help_font, MUTED);
        hy += step;
    }
    if v.options.len() > 1 {
        hy += 16.0;
        c.text(geo.x(hx0), geo.y(hy), &v.words.options, heading_font, CYAN_SOFT);
        hy += 32.0;
        for (n, (o, current)) in v.options.iter().enumerate() {
            if hy > 880.0 {
                break;
            }
            let (ox0, oy0, ox1, oy1) = (geo.x(hx0), geo.y(hy - 18.0), geo.x(hx1), geo.y(hy + 18.0));
            if v.choosing == Some(n) {
                c.rounded_rect(ox0, oy0, ox1, oy1, geo.s(7.0), CYAN_DARK, 1.0, true);
                c.rounded_outline(ox0, oy0, ox1, oy1, geo.s(7.0), line_t, CYAN, 0.9);
            } else if *current {
                c.rounded_rect(ox0, oy0, ox1, oy1, geo.s(7.0), CHIP_BG, 0.95, true);
            }
            if *current {
                c.disc(geo.x(hx0 + 16.0), geo.y(hy), geo.s(4.0), CYAN);
            }
            let opt_fit = c.fitted(o, if *current { help_strong } else { help_font }, geo.s(hx1 - hx0 - 44.0));
            c.text(
                geo.x(hx0 + 32.0),
                geo.y(hy),
                &opt_fit,
                if *current { help_strong } else { help_font },
                if *current || v.choosing == Some(n) { PURE_WHITE } else { MUTED },
            );
            hy += 40.0;
        }
    }
    if !v.notes.is_empty() {
        hy += 18.0;
        for note in &v.notes {
            let (warn, plain) = note.split_once('\t').unwrap_or((note.as_str(), ""));
            for (part, ink, f) in [(warn, AMBER, (BODY_FACE, geo.px(19.0), 600)), (plain, WHITE, help_font)] {
                for l in c.wrap(part, f, geo.s(hx1 - hx0)) {
                    if hy > 930.0 {
                        break;
                    }
                    c.text(geo.x(hx0), geo.y(hy), &l, f, ink);
                    hy += step;
                }
            }
        }
    }

    // 4. Footer Bar (y: 980..1058)
    c.rect(geo.x(36.0), geo.y(978.0), geo.x(1884.0), geo.y(978.0) + line_t, PANEL_BORDER, 0.9, true);
    let foot_mid = geo.y(1022.0);
    let foot_px = geo.px(21.0);
    let mut right = geo.x(1884.0);
    for (word, key) in v.words.buttons.iter().rev() {
        right = foot_button(&mut c, geo, right, foot_mid, word, *key, v.pad, foot_px);
        right -= geo.s(26.0);
    }
    if let Some(note) = &v.foot_note {
        let f = (BODY_FACE, geo.px(20.0), 600);
        let beside = (right - geo.x(48.0)).max(geo.s(200.0));
        let note = c.fitted(note, f, beside);
        c.text(geo.x(36.0), foot_mid, &note, f, if v.capturing { CYAN_SOFT } else { AMBER });
    }

    // 5. Modal Reset Dialog (`v.ask_reset`)
    if v.ask_reset {
        c.rect(0.0, 0.0, w as f32, h as f32, (0x04, 0x07, 0x0D), 0.86, true);
        let (mx0, my0, mx1, my1) = (geo.x(540.0), geo.y(330.0), geo.x(1380.0), geo.y(720.0));
        c.rounded_rect(mx0, my0, mx1, my1, geo.s(16.0), PANEL_BG, 1.0, true);
        c.rounded_outline(mx0, my0, mx1, my1, geo.s(16.0), geo.s(1.6).max(1.0), CYAN, 0.75);
        c.rounded_rect(geo.x(584.0), geo.y(378.0), geo.x(590.0), geo.y(430.0), geo.s(3.0), AMBER, 1.0, true);

        let big = (HEAD_FACE, geo.px(42.0), 700);
        let mut yy = 402.0;
        for l in c.wrap(&v.words.reset_title, big, geo.s(710.0)) {
            c.text(geo.x(606.0), geo.y(yy), &l, big, PURE_WHITE);
            yy += 52.0;
        }
        let ly = yy + 10.0;
        c.gradient(geo.x(584.0), geo.y(ly), geo.x(1336.0), geo.y(ly) + geo.s(2.0).max(1.0), CYAN, PANEL_BORDER);
        let mut ty = ly + 38.0;
        for l in c.wrap(&v.words.reset_text, help_font, geo.s(740.0)) {
            c.text(geo.x(584.0), geo.y(ty), &l, help_font, MUTED);
            ty += 34.0;
        }
        let btn_mid = geo.y(668.0);
        let mut right = geo.x(1336.0);
        right = foot_button(&mut c, geo, right, btn_mid, &v.words.no, 'B', v.pad, foot_px);
        right -= geo.s(28.0);
        foot_button(&mut c, geo, right, btn_mid, &v.words.yes, 'A', v.pad, foot_px);
    }
    Some((w, h, c.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untested_tabs() {
        assert_eq!(untested_tab("shadow_soft_shadows"), 1);
        assert_eq!(untested_tab("rt_local_shadows"), 1);
        assert_eq!(untested_tab("water_quality"), 3);
        assert_eq!(untested_tab("texture_distance_hd_models"), 2);
        assert_eq!(untested_tab("object_detail_distance"), 2);
        assert_eq!(untested_tab("lighting_quality"), 0);
    }

    #[test]
    fn all_settings_are_placed_into_grouped_tabs() {
        let opts: Vec<super::super::Opt> = larp_game::settings::SETTINGS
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
        let s = State {
            path: std::path::PathBuf::from("settings.ini"),
            file: super::super::file::File::parse(""),
            opts,
            menu: super::super::menu::Menu::default(),
            manager: None,
            live: false,
            applied: false,
        };
        let built = tabs(&s);
        let mut seen = vec![0usize; s.opts.len()];
        for tab in &built {
            for sec in &tab.sections {
                for item in &sec.items {
                    if let Item::Opt(o) = *item {
                        seen[o] += 1;
                    }
                }
            }
        }
        for (idx, count) in seen.iter().enumerate() {
            assert_eq!(*count, 1, "option {} must appear once across tabs", s.opts[idx].def.key);
        }
    }

    #[test]
    fn the_display_tab_has_the_hdr_and_screen_effect_rows_and_each_is_an_option() {
        let display = LAYOUT.iter().find(|(tab, _)| *tab == "look.tab.display").expect("display tab");
        let section = |title: &str| display.1.iter().find(|(t, _)| *t == title).map(|(_, keys)| *keys);
        assert_eq!(section("look.section.hdr"), Some(&["hdr", "hdr_paper_white", "hdr_peak_nits"][..]));
        assert_eq!(section("look.section.effects"), Some(&["vignette", "film_grain", "lens_flares"][..]));
        for key in ["hdr", "hdr_paper_white", "hdr_peak_nits", "vignette", "film_grain", "lens_flares", "motion_blur"] {
            assert!(larp_game::settings::SETTINGS.iter().any(|s| s.key == key), "{key} is no option");
            assert!(
                LAYOUT.iter().flat_map(|(_, sections)| sections.iter()).any(|(_, keys)| keys.contains(&key)),
                "{key} has no row"
            );
        }
    }

    #[test]
    fn the_display_tab_has_the_weather_fix_row_and_it_is_an_option() {
        let display = LAYOUT.iter().find(|(tab, _)| *tab == "look.tab.display").expect("display tab");
        let section = display.1.iter().find(|(title, _)| *title == "look.section.weather").map(|(_, keys)| *keys);
        assert_eq!(section, Some(&["weather_fix"][..]));
        assert!(larp_game::settings::SETTINGS.iter().any(|s| s.key == "weather_fix"), "weather_fix is no option");
        // Its strings are in the catalog (every locale has every English key: `larp_core::i18n`).
        for key in ["look.section.weather", "setting.weather_fix.label", "setting.weather_fix.about"] {
            assert_ne!(larp_core::i18n::text(key), key, "{key} has no text");
        }
    }

    #[test]
    fn controls_tab_includes_keyboard_driving_toggle() {
        let controls = LAYOUT
            .iter()
            .find(|(tab, _)| *tab == "look.tab.controls")
            .expect("controls tab");
        assert!(
            controls
                .1
                .iter()
                .any(|(_, items)| items.contains(&"*keyboard_driving"))
        );
    }

    #[test]
    fn search_folds_accents_and_case() {
        assert_eq!(fold_search("Veículo Ação ÇÜ"), "veiculo acao cu");
        assert_eq!(fold_search("LMB"), "lmb");
    }

    #[test]
    fn keybind_search_filters_by_action_and_bound_key() {
        let unfiltered = rows(&keybinds_tab(""));
        let all_count = unfiltered.iter().filter(|i| matches!(i, Item::Keybind(_))).count();
        assert!(all_count > 10, "expected named keybinds in default table");

        let by_action = rows(&keybinds_tab("grapple"));
        assert!(matches!(by_action.first(), Some(Item::KeybindSearch)));
        assert!(
            !by_action.contains(&Item::KeybindResetAll),
            "filtered view keeps reset row out of the way"
        );
        let filtered_count = by_action.iter().filter(|i| matches!(i, Item::Keybind(_))).count();
        assert!(filtered_count > 0 && filtered_count < all_count);

        let by_mouse = rows(&keybinds_tab("lmb"));
        assert!(
            by_mouse.iter().any(|i| matches!(i, Item::Keybind(_))),
            "searching by displayed key name (e.g. LMB) should match bound actions"
        );
    }

    fn sample(ask_reset: bool) -> View {
        let row = |label: &str, value: &str, secondary: &str, control| Line::Row {
            label: label.into(),
            value: value.into(),
            secondary: secondary.into(),
            values: vec!["a".into(), "b".into()],
            control,
            dim: false,
            pending: true,
        };
        let tabs: Vec<String> = (0..7).map(|i| format!("TAB NUMBER {i}")).collect();
        let tab_groups = tabs
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let g = match i {
                    0..=1 => "SYSTEM",
                    2..=3 => "INPUT",
                    _ => "GRAPHICS",
                };
                (g.into(), n.clone())
            })
            .collect();
        View {
            chinese: false,
            title: "LARP".into(),
            tab_groups,
            tabs,
            tab: 5,
            lines: vec![
                Line::Heading("SECTION".into()),
                row("Search Action", "melee|", "2", Control::Search { active: true }),
                row("Upscaler Quality", "b", "", Control::Choice),
                row("Keyboard Driving", "b", "", Control::Switch(true)),
                row("Melee Attack", "LMB", "Unbound", Control::Keypair { active_slot: 0, capturing: None }),
                row("Melee Grapple", "R", "Press a key...", Control::Keypair { active_slot: 1, capturing: Some(1) }),
                row("Export Settings", "Export", "", Control::Action),
            ],
            picked: 4,
            help_title: "MELEE ATTACK".into(),
            help_text: "Bind keys or mouse buttons for this action. Changes apply immediately and save to keymappings.xml.".into(),
            options: vec![("Primary Slot: LMB (Default: LMB)".into(), true), ("Secondary Slot: Unbound".into(), false)],
            choosing: None,
            notes: vec!["Left/Right switches slot • Enter remaps • X clears".into()],
            foot_note: Some("Press any key or mouse button... (Esc cancels)".into()),
            pad: false,
            ask_reset,
            see: 20,
            text: 1.0,
            hdr_active: true,
            capturing: true,
            words: Words {
                options: "SLOTS".into(),
                buttons: [('Y', "RESET ALL"), ('X', "RESET"), ('T', "TAB"), ('A', "SELECT"), ('B', "BACK")].map(|(k, w)| (w.to_owned(), k)),
                reset_title: "RESET TAB TO DEFAULTS?".into(),
                reset_text: "Every setting on this tab will return to its default value.".into(),
                yes: "YES".into(),
                no: "NO".into(),
            },
        }
    }

    #[test]
    fn paints() {
        for ask in [false, true] {
            let (w, h, px) = paint(&sample(ask), 1280, 720).expect("painted");
            assert_eq!(px.len(), (w * h) as usize);
            assert!(px.iter().any(|p| p[3] == 255));
        }
        // The background is see-through.
        let (_, _, px) = paint(&sample(false), 1280, 720).unwrap();
        assert!(px.iter().any(|p| p[3] == 204));
    }

    /// A picture of the look in `LARP_MENU_SHOT` (a .ppm file).
    #[test]
    #[ignore = "writes a picture; run with LARP_MENU_SHOT"]
    fn look_picture() {
        let Some(path) = std::env::var_os("LARP_MENU_SHOT") else { return };
        let (w, h, px) = paint(&sample(false), 1920, 1080).unwrap();
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in px {
            ppm.extend_from_slice(&p[..3]);
        }
        std::fs::write(path, ppm).unwrap();
    }
}

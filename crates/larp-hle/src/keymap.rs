//! The keyboard (and mouse buttons) by ACTION in the title's own input
//! mapper, as on the default PC layout
//! (build 1.0.2.1). Off by default: `LARP_NATIVE_KEYMAP=1`, with the engine's
//! keyboard+mouse device attached to the mapper (`LARP_NATIVE_KBM=1`,
//! `crate::nativekbm`).
//!
//! - The default table is data: `keymap_default.tsv` (made from the title's control data and the
//!   default PC QWERTY layout (common PC conventions for third-person action games)): per binding a group (the context it shows under),
//!   an id (`INPUT_JUMP`; `INPUT_MOVE_UD:UP` = the key pushes the stick up;
//!   `0x1234ABCD` = an action of the title without a name), two keys
//!   (`KEY_*`/`MOUSE_*`, the engine's names), where it came from (`title` our
//!   choice, `pcref`, `stick`, `role` = the key of the named actions on the
//!   same pad button in the same group, `-` none), the pad source and the
//!   contexts the action is on in.
//! - The user's file (`keymappings.xml`, `LARP_KEYMAP_FILE`) holds only the
//!   bindings that differ, in the default PC layout's `KeyMappings` layout (`<CustomMappings>
//!   <Actions><Item key="INPUT_SPRINT"><Item><Item>KEY_RSHIFT</Item></Item>
//!   <Item /></Item></Actions></CustomMappings>`: per action, two slots).
//! - Each binding slot is a named source of ours (`larp_kn_<id>_<slot>` ->
//!   `{key, INVALID_SOURCE}`) compiled as a source (`larp_ks_<id>_<slot>`),
//!   and a mapping `{action, sequence, source}` in our set `larp_keys`, put
//!   in after each compile of the title's control data by
//!   `crate::menumappings` (the mechanism of the `INPUT_CURSOR_*`). The
//!   sequence is the one(s) the title's own pad mapping of the action uses
//!   (hold, double press...). A stick direction gets the flags that make the
//!   key give what the stick gives that way with the pad mapping active now
//!   (the title's invert/southpaw sets; the engine's sticks are +1 right and
//!   down: `FRONTEND_NAV_DOWN` is the positive half of `PAD_LY`).
//! - The context is not written anywhere: the engine only lets an action be
//!   on where its context allows it (`E` can be `INPUT_INTERACT_LOCKON_ROB`
//!   locked on a person and the horn in a car). One exception, asked by the
//!   user: Esc. In menus it goes back one screen (`INPUT_FRONTEND_CANCEL`,
//!   `INPUT_GAME_MENU_CANCEL`), in the game it opens the pause
//!   (`INPUT_FRONTEND_PAUSE`, which the pause menu also takes as "close
//!   all"). So the pause bindings of `KEY_ESCAPE` get the unused key 0xE8,
//!   and `crate::nativekbm` sends Esc as 0xE8 while no menu context (with the
//!   cursor actions, `crate::contextprobe`) is on.
//! - A slot without a key (or a mouse key without the device's mouse,
//!   `LARP_NATIVE_KBM_MOUSE=1`) gets no mapping (a binding on
//!   `INVALID_SOURCE` is never updated and kept a stale "live" state); a
//!   rebind needs no layout switch, only a compile (`apply`).
//!
//! N5: once the keys reach the title's mapper (the device attached, our
//! mappings in), the virtual pad stops pressing anything for the keyboard
//! (`gameinput::mouse::mnk_pad`); it stays for the player's identity and the
//! physical pad. `LARP_LEGACY_PAD_KEYS=1` keeps the old binds (emergency).
//!
//! Routes by context (as on the classic PC layout, Q is the radio only in
//! a vehicle; on foot Q is only cover): a binding may carry a route (column
//! 15 (route): context hashes, any on, or `!` none on). Each (key, route) gets
//! an alias, a virtual key of [`ALIAS_CODES`] (Windows assigns none of
//! them, no keyboard sends one, the title's key table names none), as the
//! pause's Esc is 0xE8: the routed slot is mapped on the alias, an unrouted
//! slot of that key on the key AND on every alias of it. At the key's press
//! `crate::nativekbm` sends the alias of the first route that holds with the
//! contexts on now ([`route_param`]), else the key, and the release goes
//! where the press went ([`RouteMemory`]). The remapping screen and the
//! prompts still show the key (`larp_game::prompts::set_key_alias`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::namehash::joaat;
use crate::inputnames;

const DEFAULT_TSV: &str = include_str!("keymap_default.tsv");

pub(crate) const KEY_ESCAPE: u32 = 0x1b;
/// The key Esc is sent as outside the menus (VK 0xE8 is unassigned).
pub(crate) const KEY_ESC_GAME: u32 = 0xe8;
const INVALID_SOURCE: u32 = 0xf000;
const SEQ_DIRECT: u32 = 0x96d0_4da8;
const MOUSE_FIRST: u32 = 0x1000;
const MOUSE_END: u32 = 0x100a;
/// The mouse's buttons (left, right, middle, 4, 5): they can be routed (the
/// right button is "interact" with `INTERACT_LOCKON_VEH`'s prompt on screen).
const MOUSE_BUTTONS_END: u32 = 0x1005;
/// The pause actions: Esc there is "only outside the menus".
const PAUSE_ACTIONS: [u32; 2] = [joaat("INPUT_FRONTEND_PAUSE"), joaat("INPUT_FRONTEND_PAUSE_ALTERNATE")];
/// The aliases of the routes, in the order given: virtual keys Windows
/// assigns to no key (0x97..=0x9F "Unassigned", the first nine as before;
/// 0x3A..=0x40 "Undefined"; 0x0E..=0x0F "Unassigned": no keyboard or
/// driver sends them; the title's key table, `crate::inputnames`, names
/// none of them; test `aliases_are_no_real_key`). The list is
/// `larp_game::prompts`' (the icon of each alias shows its key).
pub(crate) const ALIAS_CODES: [u32; 18] =
    [0x97, 0x98, 0x99, 0x9A, 0x9B, 0x9C, 0x9D, 0x9E, 0x9F, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x0E, 0x0F];

/// `param` is one of the aliases.
pub(crate) fn is_alias(param: u32) -> bool {
    ALIAS_CODES.contains(&param)
}

/// Which way a binding moves its action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// A button (the key's value, 0 or 1).
    Button,
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    /// The stick's value that way: the engine's sticks are +1 right and down.
    fn stick_value(self) -> i32 {
        match self {
            Dir::Right | Dir::Down => 1,
            Dir::Left | Dir::Up => -1,
            Dir::Button => 1,
        }
    }
}

/// Where a binding's keys are live (column 15 (route)): with any of these
/// contexts of the title on, or (`not`) with none of them on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub not: bool,
    pub contexts: Vec<u32>,
}

impl Route {
    /// `579FFAC8`, `!579FFAC8`, `A,B` (hashes in hex); `None` for empty or
    /// malformed.
    fn parse(text: &str) -> Option<Route> {
        let (not, contexts) = parse_contexts(text.trim());
        (!contexts.is_empty()).then_some(Route { not, contexts })
    }

    /// Whether the route holds with these contexts on (none known: none on,
    /// so a `!` route holds and a plain one does not).
    pub(crate) fn holds(&self, on: &[u32]) -> bool {
        self.contexts.iter().any(|c| on.contains(c)) != self.not
    }

    pub(crate) fn text(&self) -> String {
        let list = self.contexts.iter().map(|c| format!("{c:08X}")).collect::<Vec<_>>().join(",");
        if self.not { format!("!{list}") } else { list }
    }
}

/// `579FFAC8`, `!579FFAC8`, `A,B`: (`!`, the hashes).
fn parse_contexts(text: &str) -> (bool, Vec<u32>) {
    let t = text.trim();
    let (not, rest) = match t.strip_prefix('!') {
        Some(r) => (true, r),
        None => (false, t),
    };
    (not, rest.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect())
}

/// One binding: an action (or a direction of an axis action) and two keys.
#[derive(Clone, Debug)]
pub struct Binding {
    /// The group it shows under (the context: `OnFoot`, `FrontendMenu`...).
    pub group: String,
    /// `INPUT_JUMP`, `INPUT_MOVE_UD:UP`, `0x1234ABCD`.
    pub id: String,
    /// `INPUT_JUMP` or `0x1234ABCD` (no name).
    pub action: String,
    /// The joaat of the lower-case name: what the control data holds.
    pub action_hash: u32,
    pub dir: Dir,
    /// The stick (`PAD_LX`...) of a direction, 0 for a button.
    pub axis: u32,
    /// Its flags in the default table (used while the title's are not known).
    pub default_flags: u8,
    /// The pad source in the title's data (`PAD_RDOWN`, `PAD_LY/2`).
    pub pad: String,
    /// Where the action is on (the groups of the table).
    pub contexts: Vec<String>,
    /// `title`, `classic`, `pcref`, `stick`, `role`, `-`.
    pub origin: String,
    pub note: String,
    /// The key follows the default PC layout (two such bindings on one key is what the default PC layout does):
    /// every key of the binding is the default PC layout's.
    pub pcref_like: bool,
    /// Where each key (slot order) comes from (column 9):
    /// `r` the default PC layout gives the action this key, `g` the classic PC layout's list does, `b`
    /// both, `0` another source. Two bindings share a key without a conflict
    /// only when it comes from the same layout in both (measured: the classic
    /// layout's F to enter and the default PC layout's F of the melee attack punched the car).
    pub key_from: [u8; 2],
    /// The title's contexts that have the action as their own (hash): two
    /// bindings are on together only if they share one.
    pub own_contexts: Vec<u32>,
    /// The pad sources of the action in the reference sets (hash of the
    /// mapping's source): "same pad button" only between bindings that
    /// share one of them.
    pub sources: Vec<u32>,
    /// The pad's digital buttons of all the action's sources, no axes
    /// (`botoes`, 14th column, optional): two bindings sharing one are the
    /// same pad button (the LB fires `TAB_LEFT` and `TAB_LEFT_ALT`).
    pub buttons: Vec<String>,
    /// The route of the binding's keys (column 15 (route)); `None`: everywhere.
    pub route: Option<Route>,
    /// The text the title drew with the action in a prompt (12th column): the display name of an action
    /// without an `INPUT_*` name; empty if none.
    pub prompt_name: String,
    /// The display label of an action without a name and without a prompt text
    /// (13th column).
    /// Display order: `prompt_name`, the `INPUT_*` name, then this.
    pub label: String,
    /// The table's keys and the keys in use (after the user's file).
    pub defaults: [Option<u32>; 2],
    pub keys: [Option<u32>; 2],
}

/// A key on two bindings that are on together.
#[derive(Clone, Debug)]
pub struct Conflict {
    pub key: String,
    pub first: String,
    pub second: String,
    pub group: String,
}

struct Table {
    bindings: Vec<Binding>,
    by_id: HashMap<String, usize>,
    /// The bindings whose mappings went into the resolver (only grows).
    mapped: Vec<bool>,
    path: Option<PathBuf>,
}

/// `LARP_NATIVE_KEYMAP=1` with `LARP_NATIVE_KBM=1` (the keys reach the
/// mapper by the engine's keyboard device; `crate::input_gates` warns).
static ON: LazyLock<bool> = LazyLock::new(|| crate::input_gates::gates().keymap);
static LEGACY: LazyLock<bool> =
    LazyLock::new(|| larp_core::switch::on("LARP_LEGACY_PAD_KEYS"));
static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(|| Mutex::new(load()));
/// Our mappings went into a resolver at least once.
static INJECTED: AtomicBool = AtomicBool::new(false);
static PAD_KEYS_OFF_LOGGED: AtomicBool = AtomicBool::new(false);

/// `LARP_NATIVE_KEYMAP=1` (with `LARP_NATIVE_KBM=1`).
pub fn requested() -> bool {
    *ON
}

/// `LARP_LEGACY_PAD_KEYS=1`: the virtual pad keeps its keyboard binds.
pub fn legacy_pad_keys() -> bool {
    *LEGACY
}

/// The keys go to the title's mapper by action now (device attached, our
/// mappings in).
pub(crate) fn live() -> bool {
    *ON && INJECTED.load(Ordering::Relaxed) && crate::input_state::keyboard_attached()
}

/// N5: the virtual pad presses nothing for the keyboard (logged once when
/// it starts).
pub(crate) fn pad_keys_off() -> bool {
    let off = crate::input_gates::pad_keys_off(
        *ON,
        INJECTED.load(Ordering::Relaxed),
        crate::input_state::keyboard_attached(),
        *LEGACY,
    );
    if off && !PAD_KEYS_OFF_LOGGED.swap(true, Ordering::Relaxed) {
        tracing::info!(
            frame = larp_gpu::frame::current(),
            mouse_buttons_native = crate::input_state::delivers_mouse(),
            "keymap: the virtual pad's keyboard binds are off from now on: every key reaches the title's mapper by action only (LARP_LEGACY_PAD_KEYS=1 brings the old binds back)"
        );
    }
    off
}

pub(crate) fn note_injected() {
    INJECTED.store(true, Ordering::Relaxed);
}

fn table() -> std::sync::MutexGuard<'static, Table> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------
// Routes by context: the aliases.
// ---------------------------------------------------------------------------

/// The aliases given so far: (key, route, alias), in the order given.
static ALIASES: Mutex<Vec<(u32, Route, u32)>> = Mutex::new(Vec::new());
static ALIASES_FULL_LOGGED: AtomicBool = AtomicBool::new(false);

/// The alias of `key` on `route`, given on the first ask; `None` when the
/// range is used up (the slot then stays on the key) or for the wheel, the
/// mouse's axes and Esc (a mouse button reaches the mapper as the alias, a key).
fn alias_for(key: u32, route: &Route) -> Option<u32> {
    if (key >= 0x100 && !(MOUSE_FIRST..MOUSE_BUTTONS_END).contains(&key)) || key == KEY_ESCAPE || key == KEY_ESC_GAME || is_alias(key) {
        return None;
    }
    let mut list = ALIASES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&(_, _, alias)) = list.iter().find(|(k, r, _)| *k == key && r == route) {
        return Some(alias);
    }
    let Some(&alias) = ALIAS_CODES.get(list.len()) else {
        if !ALIASES_FULL_LOGGED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                key = %key_name(key),
                route = %route.text(),
                aliases = ALIAS_CODES.len(),
                "keymap: route: no alias left (all used up): the key stays on its own parameter"
            );
        }
        return None;
    };
    list.push((key, route.clone(), alias));
    drop(list);
    tracing::info!(
        key = %key_name(key),
        route = %route.text(),
        alias = format_args!("{alias:#x}"),
        "keymap: route by context: the key reaches the mapper as this alias while the route holds"
    );
    Some(alias)
}

/// Gives the aliases of every routed key of `bindings` (before planning or
/// checking: an unrouted binding of a routed key goes on its context
/// aliases too).
fn register_routes(bindings: &[Binding]) {
    for b in bindings {
        if let Some(r) = &b.route {
            for &k in b.keys.iter().flatten() {
                alias_for(k, r);
            }
        }
    }
}


/// The aliases of a key with their routes, in the order given (the first
/// route that holds wins at a press).
pub(crate) fn aliases_of_key(key: u32) -> Vec<(u32, Route)> {
    ALIASES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(k, _, _)| *k == key)
        .map(|(_, r, a)| (*a, r.clone()))
        .collect()
}

/// The key an alias stands for.
pub(crate) fn alias_key(param: u32) -> Option<u32> {
    ALIASES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(_, _, a)| *a == param).map(|(k, _, _)| *k)
}

/// Some route has this key.
pub(crate) fn has_routes(key: u32) -> bool {
    ALIASES.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(k, _, _)| *k == key)
}

/// The parameter a press of `key` goes to the mapper as: the alias of the
/// first of its context routes that holds with the contexts `on`, else the
/// key.
pub(crate) fn route_param(key: u32, on: &[u32]) -> u32 {
    aliases_of_key(key).into_iter().find(|(_, r)| r.holds(on)).map_or(key, |(alias, _)| alias)
}

/// The routed parameter of a binding's key (`None`: the key goes as itself):
/// by its route.
pub(crate) fn routed_param(b: &Binding, key: u32) -> Option<u32> {
    b.route.as_ref().and_then(|r| alias_for(key, r))
}

/// The parameter chosen at each key's press, for its release (as Esc's
/// route): a key held while the contexts change (into the car with Q held)
/// is released where it was pressed.
pub(crate) struct RouteMemory([AtomicU32; 0x100 + (MOUSE_BUTTONS_END - MOUSE_FIRST) as usize]);

impl RouteMemory {
    pub(crate) const fn new() -> Self {
        Self([const { AtomicU32::new(0) }; 0x100 + (MOUSE_BUTTONS_END - MOUSE_FIRST) as usize])
    }

    /// The parameter of this press (chosen now, kept) or release (the kept
    /// one; the key if no press was seen) of `key` (a key, or a mouse button
    /// after the 256 keys).
    pub(crate) fn param(&self, key: u32, pressed: bool, on: &[u32]) -> u32 {
        let index = match key {
            0..0x100 => key,
            MOUSE_FIRST..MOUSE_BUTTONS_END => 0x100 + (key - MOUSE_FIRST),
            _ => return key,
        };
        let Some(cell) = usize::try_from(index).ok().and_then(|i| self.0.get(i)) else {
            return key;
        };
        if pressed {
            let p = route_param(key, on);
            cell.store(p, Ordering::Relaxed);
            p
        } else {
            match cell.swap(0, Ordering::Relaxed) {
                0 => key,
                p => p,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Names.
// ---------------------------------------------------------------------------

/// The key's name for files and logs (`KEY_SPACE`, `MOUSE_LEFT`).
pub fn key_name(param: u32) -> String {
    if param == KEY_ESC_GAME {
        return "KEY_ESC_GAME(0xe8)".to_owned();
    }
    if is_alias(param)
        && let Some((key, route)) = ALIASES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(_, _, a)| *a == param)
            .map(|(k, r, _)| (*k, r.clone()))
    {
        return format!("{}@{}({param:#x})", key_name(key), route.text());
    }
    inputnames::first_name(param).map_or_else(|| format!("{param:#x}"), str::to_owned)
}

/// A key from a name: `KEY_SPACE`, `SPACE`, `Space`, `MOUSE_LEFT`, `W`.
pub fn parse_key(name: &str) -> Option<u32> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    let p = inputnames::param_by_name(n).or_else(|| inputnames::param_by_name(&format!("KEY_{n}")))?;
    (p < 0x100 || (MOUSE_FIRST..MOUSE_END).contains(&p)).then_some(p)
}

/// The keys a binding can take (the remapping screen's list).
pub fn bindable_keys() -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = (0u32..0x100)
        .chain(MOUSE_FIRST..MOUSE_END)
        .filter(|&p| p != KEY_ESC_GAME && !is_alias(p))
        .filter_map(|p| inputnames::first_name(p).map(|n| (p, n.to_owned())))
        .collect();
    out.dedup_by_key(|(p, _)| *p);
    out
}

// ---------------------------------------------------------------------------
// The default table and the user's file.
// ---------------------------------------------------------------------------

fn parse_default(text: &str) -> (Vec<Binding>, Vec<String>) {
    let mut out = Vec::new();
    let mut bad = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 8 {
            bad.push(format!("line {}: {} columns", n + 1, f.len()));
            continue;
        }
        let id = f[1].trim();
        let (action, dir) = match id.split_once(':') {
            Some((a, "UP")) => (a, Dir::Up),
            Some((a, "DOWN")) => (a, Dir::Down),
            Some((a, "LEFT")) => (a, Dir::Left),
            Some((a, "RIGHT")) => (a, Dir::Right),
            Some(_) => {
                bad.push(format!("line {}: id {id}", n + 1));
                continue;
            }
            None => (id, Dir::Button),
        };
        let action_hash = match action.strip_prefix("0x") {
            Some(hex) => match u32::from_str_radix(hex, 16) {
                Ok(h) => h,
                Err(_) => {
                    bad.push(format!("line {}: hash {action}", n + 1));
                    continue;
                }
            },
            None => joaat(action),
        };
        let pad = f[5].trim().to_owned();
        let (axis, default_flags) = match pad.split_once('/') {
            Some((a, fl)) => (inputnames::param_by_name(a).unwrap_or(0), fl.parse::<u8>().unwrap_or(2)),
            None => (0, 0),
        };
        if dir != Dir::Button && !(0x3010..=0x3013).contains(&axis) {
            bad.push(format!("line {}: {id} has no stick ({pad})", n + 1));
            continue;
        }
        let mut key = |s: &str| -> Option<u32> {
            let s = s.trim();
            if s.is_empty() {
                return None;
            }
            let k = parse_key(s);
            if k.is_none() {
                bad.push(format!("line {}: key {s}", n + 1));
            }
            k
        };
        let defaults = [key(f[2]), key(f[3])];
        out.push(Binding {
            group: f[0].trim().to_owned(),
            id: id.to_owned(),
            action: action.to_owned(),
            action_hash,
            dir,
            axis: if dir == Dir::Button { 0 } else { axis },
            default_flags,
            pad,
            contexts: f[6].split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect(),
            origin: f[4].trim().to_owned(),
            note: f[7].trim().to_owned(),
            pcref_like: f.get(8).is_some_and(|v| {
                let v = v.trim();
                v == "1" || (!v.is_empty() && v.bytes().all(|c| c == b'r' || c == b'b'))
            }),
            key_from: f.get(8).map_or([b'0'; 2], |v| {
                let v = v.trim().as_bytes();
                if v == b"1" {
                    [b'r'; 2]
                } else {
                    [v.first().copied().unwrap_or(b'0'), v.get(1).copied().unwrap_or(b'0')]
                }
            }),
            own_contexts: f
                .get(9)
                .map(|v| v.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect())
                .unwrap_or_default(),
            prompt_name: f.get(11).map(|v| v.trim().to_owned()).unwrap_or_default(),
            label: f.get(12).map(|v| v.trim().to_owned()).unwrap_or_default(),
            sources: f
                .get(10)
                .map(|v| v.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect())
                .unwrap_or_default(),
            buttons: f
                .get(13)
                .map(|v| v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect())
                .unwrap_or_default(),
            route: f.get(14).and_then(|v| Route::parse(v)),
            defaults,
            keys: defaults,
        });
    }
    (out, bad)
}

/// Where the user's file is: `LARP_KEYMAP_FILE`, else `keymappings.xml` in
/// the larp folder (the one above `bin\`, where `controls.ini` goes).
fn user_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("LARP_KEYMAP_FILE") {
        let p = p.trim();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let exe = std::env::current_exe().ok()?;
    let root = exe.parent()?.parent()?;
    Some(root.join("keymappings.xml"))
}

/// The `<Item key="...">` entries of a `CustomMappings` file: id -> two slots.
fn parse_user(text: &str) -> Result<Vec<(String, [Option<String>; 2])>, String> {
    /// The tags and texts of the file (no entities, no comments: what a `CustomMappings` file holds).
    #[derive(Debug, PartialEq)]
    enum Tok {
        Open(String, Option<String>),
        Empty(String),
        Close(String),
        Text(String),
    }
    let mut toks = Vec::new();
    let mut rest = text;
    while let Some(lt) = rest.find('<') {
        let txt = rest[..lt].trim();
        if !txt.is_empty() {
            toks.push(Tok::Text(txt.to_owned()));
        }
        let gt = rest[lt..].find('>').ok_or("unterminated tag")? + lt;
        let tag = rest[lt + 1..gt].trim();
        rest = &rest[gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            toks.push(Tok::Close(name.trim().to_owned()));
            continue;
        }
        let (body, empty) = match tag.strip_suffix('/') {
            Some(b) => (b.trim(), true),
            None => (tag, false),
        };
        let name = body.split_whitespace().next().unwrap_or("").to_owned();
        let key = body
            .find("key=\"")
            .and_then(|at| body[at + 5..].split('"').next())
            .map(str::to_owned);
        toks.push(if empty { Tok::Empty(name) } else { Tok::Open(name, key) });
    }
    let start = toks
        .iter()
        .position(|t| matches!(t, Tok::Open(n, _) | Tok::Empty(n) if n == "Actions"))
        .ok_or("no <Actions>")?;
    if matches!(toks[start], Tok::Empty(_)) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut i = start + 1;
    let item = |t: Option<&Tok>| matches!(t, Some(Tok::Open(n, None)) if n == "Item");
    let close = |t: Option<&Tok>| matches!(t, Some(Tok::Close(n)) if n == "Item");
    while let Some(tok) = toks.get(i) {
        let id = match tok {
            Tok::Close(n) if n == "Actions" => break,
            Tok::Open(n, Some(key)) if n == "Item" => key.clone(),
            other => return Err(format!("unexpected {other:?} in <Actions>")),
        };
        i += 1;
        let mut slots: [Option<String>; 2] = [None, None];
        for slot in &mut slots {
            match toks.get(i) {
                Some(Tok::Empty(n)) if n == "Item" => i += 1,
                t if item(t) => {
                    i += 1;
                    // `<Item>KEY</Item>` entries; the first is the key (more = a chord).
                    while item(toks.get(i)) {
                        if let (Some(Tok::Text(k)), true) = (toks.get(i + 1), close(toks.get(i + 2))) {
                            if slot.is_none() {
                                *slot = Some(k.clone());
                            }
                            i += 3;
                        } else {
                            return Err(format!("{id}: a key is not <Item>KEY</Item>"));
                        }
                    }
                    if !close(toks.get(i)) {
                        return Err(format!("{id}: slot not closed"));
                    }
                    i += 1;
                }
                other => return Err(format!("{id}: slot is {other:?}")),
            }
        }
        if !close(toks.get(i)) {
            return Err(format!("{id}: not two slots"));
        }
        i += 1;
        out.push((id, slots));
    }
    Ok(out)
}

fn load() -> Table {
    let (bindings, bad) = parse_default(DEFAULT_TSV);
    if !bad.is_empty() {
        tracing::warn!(count = bad.len(), first = %bad.iter().take(6).cloned().collect::<Vec<_>>().join("; "), "keymap: lines of the default table not used");
    }
    let by_id: HashMap<String, usize> = bindings.iter().enumerate().map(|(i, b)| (b.id.clone(), i)).collect();
    let mut t = Table {
        mapped: vec![false; bindings.len()],
        bindings,
        by_id,
        path: user_path(),
    };
    let with_keys = t.bindings.iter().filter(|b| b.keys.iter().any(Option::is_some)).count();
    let mut origins: HashMap<&str, usize> = HashMap::new();
    for b in &t.bindings {
        *origins.entry(b.origin.as_str()).or_default() += 1;
    }
    let mut origins: Vec<String> = origins.into_iter().map(|(o, n)| format!("{o}={n}")).collect();
    origins.sort();
    tracing::info!(
        bindings = t.bindings.len(),
        with_keys,
        origins = %origins.join(","),
        "keymap: default table (keymap_default.tsv: the default PC layout keys by action, the title's choices, sticks, pad roles)"
    );
    if let Some(path) = t.path.clone() {
        match std::fs::read_to_string(&path) {
            Ok(text) => match parse_user(text.trim_start_matches('\u{feff}')) {
                Ok(entries) => {
                    let mut used = 0usize;
                    let mut unknown = Vec::new();
                    for (id, slots) in entries {
                        let Some(&i) = t.by_id.get(&id) else {
                            unknown.push(id);
                            continue;
                        };
                        let keys = slots.map(|s| s.and_then(|n| parse_key(&n)));
                        t.bindings[i].keys = keys;
                        used += 1;
                    }
                    tracing::info!(
                        path = %path.display(),
                        differences = used,
                        unknown = %unknown.join(","),
                        "keymap: user key mappings read (only what differs from the table)"
                    );
                }
                Err(why) => tracing::warn!(path = %path.display(), why, "keymap: the user key mappings file is not as the default PC layout's CustomMappings: not used"),
            },
            Err(_) => tracing::info!(path = %path.display(), "keymap: no user key mappings file (the table as is)"),
        }
    }
    register_routes(&t.bindings);
    let c = conflicts_of(&t.bindings);
    {
        tracing::info!(
            real_conflicts = c.len(),
            sample = %c.iter().take(12).map(|c| format!("{} {} x {} ({})", c.key, c.first, c.second, c.group)).collect::<Vec<_>>().join("; "),
            "keymap: REAL conflicts (keys on two actions a context of the title has together, different pad buttons, not the default PC layout's own sharing; 0 with the table as is)"
        );
    }
    t
}

// ---------------------------------------------------------------------------
// The API for the remapping screen.
// ---------------------------------------------------------------------------

/// The bindings, in the table's order (group by group).
pub fn bindings() -> Vec<Binding> {
    table().bindings.clone()
}

/// Not a player's action (scripts read the raw pad; minigames, replay,
/// multiplayer, touch, creator have contexts of their own).
fn not_player(name: &str) -> bool {
    [
        "SCRIPT", "REPLAY", "DEBUG", "_MP_", "MULTIPLAYER", "CREATOR", "TOUCH", "SPECTATE", "CHEAT", "DEPRECATED",
        "MINIGAME_", "HORSE", "CAMP_", "BENCHMARK", "LEADERBOARD", "PUSH_TO_TALK", "TEXT_CHAT",
        "ENDSCREEN", "CELLPHONE_CAMERA",
    ]
    .iter()
    .any(|w| name.contains(w))
}

/// The vehicle kind of a `INPUT_VEH_*` action (`""` = any vehicle), `None`
/// for the rest.
fn vehicle_kind(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("INPUT_VEH_")?;
    let kind = rest.split('_').next().unwrap_or("");
    Some(
        if ["CAR", "BOAT", "FLY", "PUSHBIKE", "SUB", "DRAFT", "HANDCART", "BIKE", "PASSENGER", "HELI", "PLANE"].contains(&kind) {
            kind
        } else {
            ""
        },
    )
}

/// The way a menu's list scroll goes (`UP`/`DOWN`), for the bindings that
/// scroll a menu's list or text: the wheel is on both, as the default PC layout scrolls
/// its menus by the wheel.
fn menu_scroll(id: &str) -> Option<&'static str> {
    match id {
        "INPUT_GAME_MENU_RIGHT_AXIS_Y:UP"
        | "INPUT_GAME_MENU_SCROLL_FORWARD"
        | "INPUT_FRONTEND_RIGHT_AXIS_Y:UP"
        | "INPUT_HUD_QUICK_SELECT_STICK_UP" => Some("UP"),
        "INPUT_GAME_MENU_RIGHT_AXIS_Y:DOWN"
        | "INPUT_GAME_MENU_SCROLL_BACKWARD"
        | "INPUT_FRONTEND_RIGHT_AXIS_Y:DOWN"
        | "INPUT_HUD_QUICK_SELECT_STICK_DOWN" => Some("DOWN"),
        _ => None,
    }
}

/// The sets of the title's contexts MEASURED on together (the slots' tops,
/// read from the logs of test runs): hashes per line, before the first tab.
const MEASURED_TSV: &str = include_str!("keymap_contexts.tsv");

fn measured_sets() -> &'static [Vec<u32>] {
    static SETS: std::sync::LazyLock<Vec<Vec<u32>>> = std::sync::LazyLock::new(|| {
        MEASURED_TSV
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                l.split('\t')
                    .next()
                    .unwrap_or("")
                    .split(',')
                    .filter_map(|h| u32::from_str_radix(h.trim(), 16).ok())
                    .collect()
            })
            .collect()
    });
    &SETS
}

/// The pairs of actions MEASURED on together (`keymap_pairs.tsv`, read from
/// test-run logs: one key's press gave both
/// `just_pressed` in the same frame): the direct proof, also where the
/// contexts on top do not show it (OnFoot inherits entering and the melee
/// attack from its children).
const PAIRS_TSV: &str = include_str!("keymap_pairs.tsv");

fn measured_pairs() -> &'static HashSet<(u32, u32)> {
    static PAIRS: std::sync::LazyLock<HashSet<(u32, u32)>> = std::sync::LazyLock::new(|| {
        PAIRS_TSV
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                let a = u32::from_str_radix(f.next()?.trim(), 16).ok()?;
                let b = u32::from_str_radix(f.next()?.trim(), 16).ok()?;
                Some(if a < b { (a, b) } else { (b, a) })
            })
            .collect()
    });
    &PAIRS
}

/// Where `key` comes from in a binding (its slot's `key_from`).
fn from_of(b: &Binding, key: u32) -> u8 {
    b.keys.iter().position(|&k| k == Some(key)).map_or(b'0', |i| b.key_from[i])
}

/// Whether two bindings are on AT THE SAME TIME: a context of the title both have as
/// their own, or one own context of each in a set measured on together.
/// Inheritance without a measurement does not count (planes, bikes,
/// parachute: to be measured).
fn on_together(a: &Binding, b: &Binding) -> bool {
    let pair = if a.action_hash < b.action_hash { (a.action_hash, b.action_hash) } else { (b.action_hash, a.action_hash) };
    if measured_pairs().contains(&pair) {
        return true;
    }
    if a.own_contexts.iter().any(|c| b.own_contexts.contains(c)) {
        return true;
    }
    measured_sets()
        .iter()
        .any(|set| a.own_contexts.iter().any(|c| set.contains(c)) && b.own_contexts.iter().any(|c| set.contains(c)))
}

/// Why two bindings on the same key are never on together (`None`: a real
/// conflict).
fn apparent(a: &Binding, b: &Binding, key: u32) -> Option<&'static str> {
    let pad = |x: &Binding| x.pad.split('/').next().unwrap_or("").to_owned();
    let (pa, pb) = (pad(a), pad(b));
    if !pa.is_empty() && pa == pb && a.sources.iter().any(|s| b.sources.contains(s)) {
        return Some("same pad button (the same named source of the pad)");
    }
    // The same digital button among the sources: the
    // pad fires both (LB: `TAB_LEFT` and `TAB_LEFT_ALT`), the key mirrors it.
    if a.buttons.iter().any(|x| b.buttons.contains(x)) {
        return Some("same pad button (a digital button both actions' sources have)");
    }
    if !on_together(a, b) {
        return Some("never on at the same time (own contexts, measured sets)");
    }
    if menu_scroll(&a.id).is_some() && menu_scroll(&a.id) == menu_scroll(&b.id) {
        return Some("the same menu scroll, same way (the wheel scrolls the list, as the default PC layout)");
    }
    match (vehicle_kind(&a.action), vehicle_kind(&b.action)) {
        (Some(x), Some(y)) if (!x.is_empty() || !y.is_empty()) && x != y => return Some("other vehicle kinds"),
        _ => {}
    }
    if a.action.contains("SCRIPTED_FLY") || b.action.contains("SCRIPTED_FLY") || not_player(&a.action) || not_player(&b.action) {
        return Some("script or minigame action");
    }
    // Sharing a key is proven only by the game the key comes from in BOTH.
    let (fa, fb) = (from_of(a, key), from_of(b, key));
    if matches!(fa, b'r' | b'b') && matches!(fb, b'r' | b'b') {
        return Some("The default PC layout has both on the key");
    }
    if matches!(fa, b'g' | b'b') && matches!(fb, b'g' | b'b') {
        return Some("the classic PC layout has both on the key");
    }
    let stick = |p: &str| p == "PAD_LX" || p == "PAD_LY";
    let trigger = |p: &str| p == "PAD_R2" || p == "PAD_L2";
    if (stick(&pa) && trigger(&pb)) || (stick(&pb) && trigger(&pa)) {
        return Some("walking stick and a trigger (W walks and accelerates, as on the classic PC layout)");
    }
    if (pa == "PAD_LX" || pa == "PAD_LY") && (pb == "PAD_LX" || pb == "PAD_LY") {
        return Some("the same way of the left stick (the pad moves both)");
    }
    if a.action.starts_with("0x") && b.action.starts_with("0x") && a.origin == "role" && b.origin == "role" {
        return Some("both by the pad button's role");
    }
    None
}

/// The classic PC layout: E is the
/// car's horn and "interact" on foot (the actions that had E before that
/// layout, out of the vehicles): never a conflict between the two.
fn horn_and_interact(a: &Binding, b: &Binding, key: u32) -> bool {
    const KEY_E: u32 = 0x45;
    let interact = |x: &Binding| x.origin != "classic" && !x.action.starts_with("INPUT_VEH_") && x.group != "InVehicle";
    key == KEY_E && ((a.action == "INPUT_VEH_HORN" && interact(b)) || (b.action == "INPUT_VEH_HORN" && interact(a)))
}

fn conflicts_of(bindings: &[Binding]) -> Vec<Conflict> {
    // By the key as it reaches the mapper (Esc of the game and of the menus
    // differ; a routed key: by its aliases, the unrouted bindings on all).
    register_routes(bindings);
    let mut by_key: HashMap<u32, Vec<&Binding>> = HashMap::new();
    for b in bindings {
        for &k in &b.keys {
            for p in slot_params(b, k, true) {
                by_key.entry(p).or_default().push(b);
            }
        }
    }
    let mut out = Vec::new();
    let mut keys: Vec<u32> = by_key.keys().copied().collect();
    keys.sort_unstable();
    for k in keys {
        let list = &by_key[&k];
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                // Esc of the game: every binding there opens the pause.
                let physical = if k == KEY_ESC_GAME { KEY_ESCAPE } else { alias_key(k).unwrap_or(k) };
                if k == KEY_ESC_GAME
                    || a.action_hash == b.action_hash
                    || apparent(a, b, physical).is_some()
                    || horn_and_interact(a, b, physical)
                {
                    continue;
                }
                out.push(Conflict {
                    key: key_name(k),
                    first: a.id.clone(),
                    second: b.id.clone(),
                    group: a.group.clone(),
                });
            }
        }
    }
    out
}

/// Real conflicts: keys on two bindings of different actions and pad
/// buttons that a context of the title has together, with none of the
/// reasons of [`apparent`].
pub fn conflicts() -> Vec<Conflict> {
    conflicts_of(&table().bindings)
}

// ---------------------------------------------------------------------------
// What `crate::menumappings` puts in the resolver.
// ---------------------------------------------------------------------------

/// One slot of ours: its named source and compiled source, the parameter
/// and the flags.
pub(crate) struct Slot {
    pub named: u32,
    pub source: u32,
    pub param: u32,
    pub flags: u8,
}

/// What goes in: the slots (named + compiled sources) and the mappings.
pub(crate) struct Plan {
    pub slots: Vec<Slot>,
    /// `{action, sequence, source}`, with the binding's index.
    pub mappings: Vec<(u32, u32, u32, usize)>,
    /// Per group: slots with a key, a sample.
    pub groups: Vec<(String, usize, String)>,
    pub with_key: usize,
    pub stick_flags_from_title: usize,
    pub esc_game: usize,
    /// The sign check of the sticks: `binding: pad flags -> key flags -> value`.
    pub stick_check: Vec<String>,
    /// Rows of the pad mirror (origin `mirror`) left out: no pad pair in the active resolver.
    pub mirror_without_pad: usize,
}

pub(crate) fn named_key(id: &str, slot: usize) -> u32 {
    joaat(&format!("larp_kn_{id}_{slot}"))
}
pub(crate) fn source_key(id: &str, slot: usize) -> u32 {
    joaat(&format!("larp_ks_{id}_{slot}"))
}

/// The flags that make a key (value 1) give what the stick gives at `dir`
/// with the pad mapping's flags `pad` (`0xee9030`: bit 0 inverts, then
/// without bit 1 `max(0, v)`).
fn key_flags(pad: u8, dir: Dir) -> u8 {
    let v = dir.stick_value();
    let v = if pad & 1 != 0 { -v } else { v };
    let v = if pad & 2 != 0 { v } else { v.max(0) };
    match v {
        1 => 0,
        -1 => 3,
        // A key that must give 0 (this way does not move the action now).
        _ => 1,
    }
}

/// The parameter a slot's key goes in as.
fn slot_param(b: &Binding, key: Option<u32>, mouse: bool) -> u32 {
    match key {
        None => INVALID_SOURCE,
        Some(k) if (MOUSE_FIRST..MOUSE_END).contains(&k) && !mouse => INVALID_SOURCE,
        Some(KEY_ESCAPE) if PAUSE_ACTIONS.contains(&b.action_hash) || b.pad == "PAD_START" => KEY_ESC_GAME,
        Some(k) => routed_param(b, k).unwrap_or(k),
    }
}

/// Every parameter a binding's key reaches the mapper as: its own (the
/// alias if routed) and, for an unrouted key that other bindings route,
/// each alias of that key (the key is live there too).
fn slot_params(b: &Binding, key: Option<u32>, mouse: bool) -> Vec<u32> {
    let p = slot_param(b, key, mouse);
    if p == INVALID_SOURCE {
        return Vec::new();
    }
    let mut out = vec![p];
    if b.route.is_none() && p < 0x100 {
        out.extend(aliases_of_key(p).into_iter().map(|(a, _)| a));
    }
    out
}

/// The slots and mappings for a resolver: `sequences(action)` are the
/// sequences of the title's own mappings of the action (none: `NONZERO`),
/// `stick(action, axis)` the flags of its active pad mapping on that stick.
pub(crate) fn plan(sequences: &dyn Fn(u32) -> Vec<u32>, stick: &dyn Fn(u32, u32) -> Option<u8>) -> Plan {
    let mouse = crate::input_gates::gates().kbm_mouse;
    let mut t = table();
    register_routes(&t.bindings);
    let mut plan = Plan {
        slots: Vec::new(),
        mappings: Vec::new(),
        groups: Vec::new(),
        with_key: 0,
        stick_flags_from_title: 0,
        esc_game: 0,
        stick_check: Vec::new(),
        mirror_without_pad: 0,
    };
    let mut groups: Vec<(String, usize, Vec<String>)> = Vec::new();
    let mut seq_cache: HashMap<u32, Vec<u32>> = HashMap::new();
    for i in 0..t.bindings.len() {
        if t.bindings[i].keys.iter().any(Option::is_some) {
            t.mapped[i] = true;
        }
        if !t.mapped[i] {
            continue;
        }
        let b = &t.bindings[i];
        let flags = if b.dir == Dir::Button {
            0
        } else {
            let pad = stick(b.action_hash, b.axis);
            if pad.is_some() {
                plan.stick_flags_from_title += 1;
            }
            let f = pad.unwrap_or(b.default_flags);
            let g = key_flags(f, b.dir);
            if matches!(b.id.as_str(), "INPUT_MOVE_UD:UP" | "INPUT_MOVE_UD:DOWN" | "INPUT_MOVE_LR:RIGHT" | "INPUT_MOVE_UP_ONLY" | "INPUT_FRONTEND_NAV_DOWN") {
                let v = if g & 1 != 0 { -1 } else { 1 };
                let v = if g & 2 != 0 { v } else { v.max(0) };
                plan.stick_check.push(format!(
                    "{}={}: pad flags {f} ({}) -> key flags {g} -> {v:+}",
                    b.id,
                    b.keys[0].map_or_else(|| "-".to_owned(), key_name),
                    if pad.is_some() { "the title's active mapping" } else { "table default" }
                ));
            }
            g
        };
        let mut seqs = seq_cache
            .entry(b.action_hash)
            .or_insert_with(|| {
                let mut s = sequences(b.action_hash);
                s.dedup();
                s
            })
            .clone();
        if seqs.is_empty() {
            // The pad mirror (origin "mirror"): the key only counts with the action's
            // pad pair in the ACTIVE resolver. Without it (the pad only in an option set that is
            // off: 0x744AEDD7 in a test run, M zoomed the camera) the row gets no mapping: no NONZERO
            // stand-in.
            if b.origin == "mirror" {
                plan.mirror_without_pad += 1;
                continue;
            }
            seqs.push(SEQ_DIRECT);
        }
        for slot in 0..2 {
            let params = slot_params(b, b.keys[slot], mouse);
            let param = params.first().copied().unwrap_or(INVALID_SOURCE);
            if param != INVALID_SOURCE {
                plan.with_key += 1;
                if param == KEY_ESC_GAME {
                    plan.esc_game += 1;
                }
                match groups.iter_mut().find(|g| g.0 == b.group) {
                    Some(g) => {
                        g.1 += 1;
                        if g.2.len() < 4 {
                            g.2.push(format!("{}={}", b.id, key_name(param)));
                        }
                    }
                    None => groups.push((b.group.clone(), 1, vec![format!("{}={}", b.id, key_name(param))])),
                }
            }
            // A slot without a key gets no mapping: an INVALID_SOURCE
            // binding is never updated by the mapper, so it stayed "live,
            // state 4" when the action's other bindings went off with their
            // context (measured in a test run: `INPUT_ENTER [2] none state=4` while
            // the pad's and E's were `not live, state 0`), and the title's
            // checks of an action's first binding (`0x50c3c0`: not live and
            // state < 4 = the action is off) could be given it. A rebind
            // compiles again (`apply`), so the slot comes back with its key.
            if param == INVALID_SOURCE {
                continue;
            }
            // The slot's own parameter, then (an unrouted key that other
            // bindings route) one more named source per alias of the key.
            for (n, &param) in params.iter().enumerate() {
                let (named, source) = if n == 0 {
                    (named_key(&b.id, slot), source_key(&b.id, slot))
                } else {
                    (
                        joaat(&format!("larp_kn_{}_{slot}_{param:x}", b.id)),
                        joaat(&format!("larp_ks_{}_{slot}_{param:x}", b.id)),
                    )
                };
                plan.slots.push(Slot {
                    named,
                    source,
                    param,
                    flags,
                });
                for &seq in &seqs {
                    plan.mappings.push((b.action_hash, seq, source, i));
                }
            }
        }
    }
    plan.groups = groups.into_iter().map(|(g, n, s)| (g, n, s.join(","))).collect();
    plan
}

/// The binding's id for a mapping's index (logs).
pub(crate) fn id_of(index: usize) -> String {
    table().bindings.get(index).map_or_else(String::new, |b| b.id.clone())
}

/// The bindings a key (as it reaches the mapper) is in, by id.
pub(crate) fn bindings_on(param: u32) -> Vec<String> {
    let mouse = crate::input_gates::gates().kbm_mouse;
    table()
        .bindings
        .iter()
        .filter(|b| b.keys.iter().any(|&k| k.is_some() && slot_params(b, k, mouse).contains(&param)))
        .map(|b| b.id.clone())
        .collect()
}

/// Some binding has this key (as it reaches the mapper).
pub(crate) fn has_binding(param: u32) -> bool {
    let mouse = crate::input_gates::gates().kbm_mouse;
    table().bindings.iter().any(|b| b.keys.iter().any(|&k| k.is_some() && slot_params(b, k, mouse).contains(&param)))
}

/// The actions Esc is a "back" of (rule R2, `crate::inputrules::esc_route`):
/// a binding with `KEY_ESCAPE` that does not reach the mapper as the
/// pause's 0xE8. From the keys in use, so a rebind follows.
pub(crate) fn esc_cancel_actions() -> Vec<u32> {
    esc_cancel_actions_of(&table().bindings)
}

fn esc_cancel_actions_of(bindings: &[Binding]) -> Vec<u32> {
    let mut out: Vec<u32> = bindings
        .iter()
        .filter(|b| b.keys.iter().any(|&k| k == Some(KEY_ESCAPE) && slot_param(b, k, true) == KEY_ESCAPE))
        .map(|b| b.action_hash)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The ids in the table (each once), for checks.
#[allow(dead_code)]
pub(crate) fn ids() -> HashSet<String> {
    table().bindings.iter().map(|b| b.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Esc actions of the default table (what rule R2 of
    /// `crate::inputrules` gets from this table).
    fn esc_cancel_actions_of_default() -> Vec<u32> {
        esc_cancel_actions_of(&parse_default(DEFAULT_TSV).0)
    }

    /// With `LARP_NATIVE_KEYMAP` off (unset in the tests, as on main) the keys
    /// never go to the mapper by action and the virtual pad keeps its keyboard
    /// binds (`gameinput::mouse::mnk_pad` as before).
    #[test]
    fn the_pad_keeps_its_keys_with_the_keymap_off() {
        assert!(!live());
        assert!(!pad_keys_off());
    }

    #[test]
    fn esc_actions_of_the_table_are_not_the_pause() {
        let esc = esc_cancel_actions_of_default();
        assert!(esc.contains(&joaat("INPUT_GAME_MENU_CANCEL")));
        assert!(esc.contains(&joaat("INPUT_FRONTEND_CANCEL")));
        assert!(!esc.contains(&joaat("INPUT_FRONTEND_PAUSE")));
        assert!(!esc.contains(&joaat("INPUT_FRONTEND_PAUSE_ALTERNATE")));
    }

    /// The rules' tests (`crate::inputrules`) use a copy of these actions:
    /// the copy is the table's.
    #[test]
    fn esc_actions_of_the_table_are_the_rules_fixture() {
        let mut fixture = crate::inputrules::tests::ESC_CANCEL_ACTIONS.to_vec();
        fixture.sort_unstable();
        assert_eq!(esc_cancel_actions_of_default(), fixture);
    }

    /// The default table has no real conflict by the runtime rule.
    #[test]
    fn default_table_has_no_real_conflict() {
        let (bindings, _) = parse_default(DEFAULT_TSV);
        let real = conflicts_of(&bindings);
        assert!(
            real.is_empty(),
            "real conflicts in the default table: {:?}",
            real.iter().map(|c| format!("{} {} x {}", c.key, c.first, c.second)).collect::<Vec<_>>()
        );
    }

    /// The pad mirror (origin `mirror`) only goes in with the action's pad pair
    /// in the active resolver: with no pairs its rows get no mapping (no NONZERO
    /// stand-in, the 0x744AEDD7 case of a test run); with a pair they go in.
    #[test]
    fn mirror_rows_need_the_pad_pair() {
        let mirrored = |t: &Table| -> Vec<u32> {
            t.bindings
                .iter()
                .filter(|b| b.origin == "mirror" && b.keys.iter().any(Option::is_some))
                .map(|b| b.action_hash)
                .collect()
        };
        let without = plan(&|_| Vec::new(), &|_, _| None);
        let ours = mirrored(&table());
        assert!(!ours.is_empty(), "the default table has mirror rows");
        assert_eq!(without.mirror_without_pad, ours.len());
        let other_rows = |h: u32| table().bindings.iter().any(|b| b.action_hash == h && b.origin != "mirror");
        for m in &without.mappings {
            assert!(!ours.contains(&m.0) || other_rows(m.0), "mirror action {:#x} mapped without a pad pair", m.0);
        }
        let with = plan(&|_| vec![SEQ_DIRECT], &|_, _| None);
        assert_eq!(with.mirror_without_pad, 0);
        // (mouse keys go in only with LARP_NATIVE_KBM_MOUSE: count the keyboard ones)
        assert!(with.mappings.iter().filter(|m| ours.contains(&m.0)).count() > 0);
    }

    /// The 13th column (`rotulo`): the label of an action without a name and
    /// without a prompt text; empty for a named one.
    #[test]
    fn label_column_is_read() {
        let row = "InVehicle\t0x16C4FD80\t\t\t-\tPAD_R2\tInVehicle\t\t0\t\t\t\tRT action in the driver's seat\n";
        let (bindings, bad) = parse_default(row);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(bindings[0].label, "RT action in the driver's seat");
        let (table, bad) = parse_default(DEFAULT_TSV);
        assert!(bad.is_empty(), "{bad:?}");
        let named = table.iter().find(|b| b.id == "INPUT_JUMP").expect("INPUT_JUMP");
        assert!(named.label.is_empty());
    }

    const KEY_Q: u32 = 0x51;
    const KEY_F: u32 = 0x46;
    const IN_VEHICLE: u32 = 0x579f_fac8;
    const ON_FOOT: u32 = 0xf5a6_38b9;

    /// Routes by context: Q of the car's radio reaches the mapper as
    /// one alias in a vehicle, the cover's Q as another one elsewhere; an
    /// unrouted Q binding is on both; a key without routes stays itself.
    #[test]
    fn route_chosen_by_context() {
        let (bindings, bad) = parse_default(DEFAULT_TSV);
        assert!(bad.is_empty(), "{bad:?}");
        register_routes(&bindings);
        let find = |id: &str| bindings.iter().find(|b| b.id == id).unwrap_or_else(|| panic!("{id} in the table"));
        let radio = find("INPUT_VEH_OPEN_VEHICLE_MENU");
        let cover = find("INPUT_COVER");
        assert_eq!(radio.route.as_ref().map(Route::text).as_deref(), Some("579FFAC8"));
        assert_eq!(cover.route.as_ref().map(Route::text).as_deref(), Some("!579FFAC8"));
        let in_car = slot_param(radio, Some(KEY_Q), true);
        let on_foot = slot_param(cover, Some(KEY_Q), true);
        assert!(is_alias(in_car), "{in_car:#x}");
        assert!(is_alias(on_foot), "{on_foot:#x}");
        assert_ne!(in_car, on_foot);
        assert_eq!(route_param(KEY_Q, &[IN_VEHICLE]), in_car);
        assert_eq!(route_param(KEY_Q, &[ON_FOOT]), on_foot);
        assert_eq!(route_param(KEY_Q, &[]), on_foot, "contexts not known: not in a vehicle");
        assert_eq!(route_param(KEY_F, &[IN_VEHICLE]), KEY_F);
        // An unrouted binding of Q (the parachute's brake) is on the key and both aliases.
        if let Some(brake) = bindings.iter().find(|b| b.route.is_none() && b.keys.contains(&Some(KEY_Q))) {
            let params = slot_params(brake, Some(KEY_Q), true);
            assert!(params.contains(&KEY_Q) && params.contains(&in_car) && params.contains(&on_foot), "{}: {params:x?}", brake.id);
        }
        assert_eq!(alias_key(in_car), Some(KEY_Q));
    }

    /// The release goes where the press went, whatever the contexts then.
    #[test]
    fn release_goes_where_the_press_went() {
        let (bindings, _) = parse_default(DEFAULT_TSV);
        register_routes(&bindings);
        let memory = RouteMemory::new();
        let in_car = memory.param(KEY_Q, true, &[IN_VEHICLE]);
        assert_ne!(in_car, KEY_Q);
        assert_eq!(memory.param(KEY_Q, false, &[ON_FOOT]), in_car, "out of the car with Q held");
        let on_foot = memory.param(KEY_Q, true, &[ON_FOOT]);
        assert_ne!(on_foot, in_car);
        assert_eq!(memory.param(KEY_Q, false, &[IN_VEHICLE]), on_foot, "into the car with Q held");
        assert_eq!(memory.param(KEY_Q, false, &[IN_VEHICLE]), KEY_Q, "a release with no press kept: the key");
        assert_eq!(memory.param(KEY_F, true, &[IN_VEHICLE]), KEY_F);
        assert_eq!(memory.param(KEY_F, false, &[]), KEY_F);
    }

    /// The routes of column 15 name only contexts of `crate::inputrules`'
    /// table: a route on a context the rules do not know would never hold.
    #[test]
    fn routes_name_known_contexts() {
        let (bindings, bad) = parse_default(DEFAULT_TSV);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(bindings.iter().any(|b| b.route.is_some()), "no route read");
        let unknown: Vec<String> = bindings
            .iter()
            .filter_map(|b| b.route.as_ref().map(|r| (b, r)))
            .flat_map(|(b, r)| r.contexts.iter().map(move |&h| (b, h)))
            .filter(|&(_, h)| crate::inputrules::context(h).is_none())
            .map(|(b, h)| format!("{} {h:08X}", b.id))
            .collect();
        assert!(unknown.is_empty(), "{unknown:?}");
    }

    /// No alias is a key a keyboard sends or the remapping screen offers:
    /// the title's key table names none of them, none is a key Windows
    /// gives a meaning (the ranges kept out, each with why), no row of the
    /// default table uses one, and the nine first are the old 0x97..=0x9F
    /// (the aliases given before keep their value).
    #[test]
    fn aliases_are_no_real_key() {
        // Kept out (learn.microsoft.com "Virtual-Key Codes"):
        let kept_out: [(std::ops::RangeInclusive<u32>, &str); 6] = [
            (0x88..=0x8F, "Reserved (the UI navigation keys of newer SDKs, from the pad)"),
            (0xC1..=0xC2, "Reserved: VK_ABNT_C1/C2 of the Brazilian ABNT2 keyboard"),
            (0xC3..=0xDA, "VK_GAMEPAD_*: the pad's buttons"),
            (0x92..=0x96, "OEM specific (0x92 = KEY_NUMPADEQUALS in the title's table)"),
            (0xE8..=0xE8, "KEY_ESC_GAME: the pause's Esc"),
            (0x00..=0x07, "the mouse's virtual keys and VK_CANCEL"),
        ];
        assert_eq!(ALIAS_CODES[..9], [0x97, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x9e, 0x9f]);
        for (i, &p) in ALIAS_CODES.iter().enumerate() {
            assert!(p < 0x100 && p != KEY_ESCAPE && p != KEY_ESC_GAME, "{p:#x}");
            assert!(!ALIAS_CODES[..i].contains(&p), "{p:#x} twice");
            assert!(
                (0x97..=0x9F).contains(&p) || (0x3A..=0x40).contains(&p) || (0x0E..=0x0F).contains(&p),
                "{p:#x}: not in a range Windows leaves unassigned or undefined"
            );
            if let Some((_, why)) = kept_out.iter().find(|(r, _)| r.contains(&p)) {
                panic!("{p:#x} is kept out: {why}");
            }
            assert!(inputnames::first_name(p).is_none(), "{p:#x} has a name in the title's key table");
        }
        assert!(bindable_keys().iter().all(|(p, _)| !is_alias(*p)));
        let (bindings, _) = parse_default(DEFAULT_TSV);
        assert!(
            bindings.iter().all(|b| b.keys.iter().flatten().all(|k| !is_alias(*k))),
            "a key of the table is an alias"
        );
    }

    /// Measured in a test run: with only OnFoot on top, one F gave INPUT_ENTER and
    /// INPUT_MELEE_ATTACK `just_pressed` (the character punched the car): the
    /// pair is measured, and the classic layout's F to enter with the default PC layout's F of the melee
    /// attack is a real conflict again if the table ever puts it back.
    #[test]
    fn enter_and_melee_attack_on_one_key_is_a_real_conflict() {
        let (mut bindings, _) = parse_default(DEFAULT_TSV);
        let enter = bindings.iter().find(|b| b.id == "INPUT_ENTER").expect("INPUT_ENTER");
        let enter_key = enter.keys[0].expect("a key to enter");
        assert!(on_together(enter, bindings.iter().find(|b| b.id == "INPUT_MELEE_ATTACK").expect("INPUT_MELEE_ATTACK")));
        let i = bindings.iter().position(|b| b.id == "INPUT_MELEE_ATTACK").expect("INPUT_MELEE_ATTACK");
        bindings[i].keys = [Some(enter_key), None];
        bindings[i].key_from = [b'r', b'0'];
        let real = conflicts_of(&bindings);
        assert!(
            real.iter().any(|c| [c.first.as_str(), c.second.as_str()] == ["INPUT_ENTER", "INPUT_MELEE_ATTACK"]
                || [c.first.as_str(), c.second.as_str()] == ["INPUT_MELEE_ATTACK", "INPUT_ENTER"]),
            "ENTER x MELEE_ATTACK on {}: {:?}",
            key_name(enter_key),
            real.iter().map(|c| format!("{} {} x {}", c.key, c.first, c.second)).collect::<Vec<_>>()
        );
    }

    /// Aiming's context was measured on top of on foot: the set is in.
    #[test]
    fn precision_aim_with_on_foot_is_measured() {
        assert!(
            measured_sets().iter().any(|s| s.contains(&0x9e5e_209e) && s.contains(&0xf5a6_38b9)),
            "PrecisionAimContext + OnFoot in keymap_contexts.tsv"
        );
    }

    /// The data rows of a table (comments and blank lines left out), split
    /// on tabs.
    fn tsv_rows(text: &str) -> Vec<Vec<&str>> {
        text.lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| l.split('\t').collect())
            .collect()
    }

    fn is_hash(cell: &str) -> bool {
        cell.len() == 8 && cell.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    }

    fn hash_list(cell: &str) -> Vec<&str> {
        cell.split(',').filter(|h| !h.is_empty()).collect()
    }

    const CONTEXT_ACTIONS_TSV: &str = include_str!("keymap_context_actions.tsv");
    const UI_MENUS_TSV: &str = include_str!("keymap_ui_menu_contexts.tsv");

    /// The tables are in one format, so a hand edit that breaks it fails
    /// here: ASCII, a fixed number of columns, hashes as 8 upper-case hex
    /// digits, hash lists without repeats (and sorted in the tables of this
    /// module), one row per id, each measured pair once and in order.
    #[test]
    fn tables_are_canonical() {
        let tables: [(&str, &str, usize, &[usize], &[usize], bool); 5] = [
            ("keymap_default.tsv", DEFAULT_TSV, 16, &[], &[9, 10], true),
            ("keymap_contexts.tsv", MEASURED_TSV, 1, &[], &[0], true),
            ("keymap_pairs.tsv", PAIRS_TSV, 2, &[0, 1], &[], true),
            // The context tables (`crate::inputrules`): their action lists
            // keep the order of the title's data.
            ("keymap_context_actions.tsv", CONTEXT_ACTIONS_TSV, 5, &[0, 2], &[4], false),
            ("keymap_ui_menu_contexts.tsv", UI_MENUS_TSV, 3, &[0], &[], false),
        ];
        for (name, text, columns, hashes, lists, sorted) in tables {
            assert!(text.is_ascii(), "{name}: not ASCII");
            for row in tsv_rows(text) {
                assert_eq!(row.len(), columns, "{name}: {row:?}");
                for &c in hashes {
                    assert!(is_hash(row[c]), "{name}: column {}: {:?}", c + 1, row[c]);
                }
                for &c in lists {
                    let list = hash_list(row[c]);
                    assert!(list.iter().all(|h| is_hash(h)), "{name}: column {}: {:?}", c + 1, row[c]);
                    let unique: HashSet<&&str> = list.iter().collect();
                    assert_eq!(unique.len(), list.len(), "{name}: repeats in column {}: {:?}", c + 1, row[c]);
                    if sorted {
                        assert!(list.windows(2).all(|w| w[0] < w[1]), "{name}: column {} not sorted: {:?}", c + 1, row[c]);
                    }
                }
            }
        }
        let ids: Vec<&str> = tsv_rows(DEFAULT_TSV).iter().map(|r| r[1]).collect();
        let unique: HashSet<&&str> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "an id twice in keymap_default.tsv");
        let pairs: Vec<(&str, &str)> = tsv_rows(PAIRS_TSV).iter().map(|r| (r[0], r[1])).collect();
        assert!(pairs.iter().all(|(a, b)| a < b), "a pair not in order");
        assert!(pairs.windows(2).all(|w| w[0] < w[1]), "pairs not sorted or a pair twice");
    }

    /// Every context a row of the default table names as an action's own
    /// (column 10) is a context of `crate::inputrules`' table: the rules and
    /// the conflict rule read the same contexts.
    #[test]
    fn own_contexts_are_known_contexts() {
        let (bindings, bad) = parse_default(DEFAULT_TSV);
        assert!(bad.is_empty(), "{bad:?}");
        let unknown: Vec<String> = bindings
            .iter()
            .flat_map(|b| b.own_contexts.iter().map(move |&h| (b, h)))
            .filter(|&(_, h)| crate::inputrules::context(h).is_none())
            .map(|(b, h)| format!("{} {h:08X}", b.id))
            .collect();
        assert!(unknown.is_empty(), "{unknown:?}");
    }

    /// Both actions of each measured pair are an own action of some context
    /// of `crate::inputrules`' table (the pairs are measurements of actions
    /// the rules know).
    #[test]
    fn measured_pairs_are_owned_actions() {
        let owned: HashSet<u32> = tsv_rows(CONTEXT_ACTIONS_TSV)
            .iter()
            .flat_map(|r| hash_list(r[4]))
            .filter_map(|h| u32::from_str_radix(h, 16).ok())
            .collect();
        let stray: Vec<String> = measured_pairs()
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .filter(|h| !owned.contains(h))
            .map(|h| format!("{h:08X}"))
            .collect();
        assert!(stray.is_empty(), "{stray:?}");
    }

    /// The measured sets name one context the context table leaves out
    /// (`0x44B35E8F`: it owns none of the table's actions). No row of the
    /// default table owns it either, so the conflict rule never meets it.
    /// A new such context must be explained here.
    #[test]
    fn measured_sets_without_own_actions_are_inert() {
        let outside: Vec<u32> = {
            let mut v: Vec<u32> = measured_sets()
                .iter()
                .flatten()
                .copied()
                .filter(|&h| crate::inputrules::context(h).is_none())
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        assert_eq!(outside, [0x44b3_5e8f], "contexts of keymap_contexts.tsv outside keymap_context_actions.tsv");
        let (bindings, _) = parse_default(DEFAULT_TSV);
        assert!(bindings.iter().all(|b| !b.own_contexts.contains(&0x44b3_5e8f)));
    }
}

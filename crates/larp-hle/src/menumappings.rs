//! The keys by action in the title's own input mapper (`crate::keymap`,
//! `LARP_NATIVE_KEYMAP=1`; build 1.0.2.1, RVAs from the preferred base
//! `0x140000000`): the mappings of the key table put into the title's
//! compiled control data.
//!
//! What the title has, read from the 1.0.2.1 binary and its control data
//! (`common.rpf` entry `000002_3557263f88ce0394.#mt`, root `hash_317C413E`,
//! 0x98 bytes):
//! - The data has no mapping at all for the 19 `INPUT_CURSOR_*` actions (none
//!   of the 1,154 mappings names them; the contexts `FrontendMenu`,
//!   `GameMenuMouse`, `PhotoFeed*`... allow them). So there is no empty
//!   source slot to fill: the mappings themselves are missing.
//! - The data is parsed into the root and compiled into a "resolver" (one per
//!   user, `owner + 0x140 + i * 0xd0`; `resolver[0]` = root):
//!   - `0x41c7940(resolver, layout, options)` clears the resolver's per-action
//!     map and activates each mapping set of the layout with
//!     `0x41c7c00(resolver, set)`. That looks the set up in the root's set map
//!     (`root + 0x70` groups, `+ 0x78` pointer; 0x190-byte groups of 16
//!     control bytes and 16 entries of 0x18 bytes, `0x888c0`) and adds each
//!     mapping `{action, sequence, source}` (12 bytes; hashes, the action is
//!     joaat of the lower-case name) to the per-action map at `resolver +
//!     0x28/+0x30` (pairs `{sequence, source}`, duplicates skipped).
//!   - `0x1c82440(resolver)` clears the compiled source map (`resolver +
//!     0x18/+0x20`) and fills it from the root's source map (`root + 0x30`):
//!     each source key gets its list of `{named source, 2nd named source,
//!     flags u8}` compiled by `0x41c8330(resolver, count, items, key,
//!     overrides)`, which resolves the named sources through `0x180be60` ->
//!     `0x180c110` in the root's named-source map (`root + 0x20`, by
//!     `0x3744e0`; 0xd0-byte groups, entries `{key, param, param2}`) into
//!     parameters (`MOUSE_LEFT` = 0x1000, `CURSOR_X` = 0x2000, `PAD_*` =
//!     0x3000.., `INVALID_SOURCE` = 0xf000). It ends with `jmp 0x5895ff0`,
//!     which tells the resolver's listeners (`resolver + 0x3c/+0x40`) to
//!     rebuild. It also runs again when the user overrides change
//!     (`0x41c8f30`), wiping what was compiled.
//! - Devices push their sources as events (`{param << 8 | device index,
//!   flags, 0, value}`; flags 3, | 4 just pressed, | 8 just released) to their
//!   listeners. The input mapper's listener is `0x41c94d0(0xab77b90, event)`,
//!   which queues the event; `0x41cb9e0` (in the mapper update `0x41cb8e0`,
//!   under the mapper lock `0xab77b98`) applies the queue to the per-parameter
//!   source records. The mapper listens to ONE device: `0x2232bb0` attaches
//!   the user's gamepad with `0x41c9310` (8 slots at `0xab7a0c0 + i * 0x30`,
//!   device index byte at `+0x28`). The keyboard+mouse device (static at
//!   `0x9ab1bc0`, registered in the device list `0x9ab14c8` at start) is
//!   never attached: its update (`0x5457890`) has no listener, and its source
//!   function `0x52399b0` is only called when a device is attached
//!   (`0x5bd9c70`, the first snapshot). That is why `LARP_CURSOR_PROBE` saw
//!   no reads at all, and why replacing `0x5239a60` (`LARP_MENU_CURSOR`)
//!   alone never reaches the mapper.
//!
//! What this module does (all through the title's own functions):
//! 1. A detour on `0x1c82440`: after the title's compile, for each resolver
//!    with data loaded, it points `resolver[0]` for a moment at a copy of the
//!    root whose set map holds a set of ours (`larp_keys`) and whose
//!    named-source map holds two named + compiled sources per binding (as
//!    many groups as needed), calls `0x41c7c00` for that set and `0x41c8330`
//!    once per source of ours, puts the real root back and calls `0x5895ff0`
//!    so the listeners rebuild.
//! 2. A detour on `0x41cb9e0`: before the title applies the event queue (the
//!    mapper's lock held), the title's list of active contexts is read
//!    (`crate::contextprobe`, rule R1).
//!
//! The code bytes of build 1.0.2.1 are compared before anything is written
//! or called; another build gets no hook and a warning. Hook pattern ported
//! from Darner (GPL-3.0, TrustNo1, git.gtahub.st/trustno1/Darner, release
//! v2026.12.04.01); this module is under the same licence.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::namehash::joaat;

const PREFERRED: usize = 0x1_4000_0000;

/// The resolver's compile of the sources (`rcx` = resolver), detoured.
const COMPILE: usize = 0x01c8_2440;
/// `push r15; push r14; push r13`: whole instructions, no branch or
/// RIP-relative operand, the function's entry.
const COMPILE_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// `0x1c82440..0x1c82458`: up to `mov eax, [rcx + 0x18]; mov [rsp + 0x30], rcx`.
const COMPILE_CODE: [u8; 0x18] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38,
    0x8b, 0x41, 0x18, 0x48, 0x89, 0x4c, 0x24, 0x30,
];
/// Its call of `BUILD_SOURCE` (`0x1c82602`) and its tail `jmp NOTIFY` (`0x1c82671`).
const COMPILE_BUILD_CALL: usize = 0x01c8_2602;
const COMPILE_BUILD_CALL_BYTES: [u8; 5] = [0xe8, 0x29, 0x5d, 0x54, 0x02];
const COMPILE_TAIL: usize = 0x01c8_2671;
const COMPILE_TAIL_BYTES: [u8; 5] = [0xe9, 0x7a, 0x39, 0xc1, 0x03];

/// Adds a mapping set of the root to the resolver (`rcx` = resolver, `edx` = set hash).
const ACTIVATE_SET: usize = 0x041c_7c00;
/// `0x41c7c00..0x41c7c38`: reads `[rcx]` (root) and the set map at `root + 0x70/+0x78`.
const ACTIVATE_SET_CODE: [u8; 0x38] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x88,
    0x00, 0x00, 0x00, 0xc5, 0xf9, 0x7f, 0x74, 0x24, 0x70, 0x48, 0x8b, 0x01, 0x48, 0x89, 0x4c, 0x24,
    0x28, 0x48, 0x85, 0xc0, 0x0f, 0x84, 0xe9, 0x06, 0x00, 0x00, 0x41, 0x89, 0xd0, 0x8b, 0x48, 0x70,
    0x48, 0x8b, 0x50, 0x78, 0xe8, 0x87, 0x0c, 0xec,
];
/// Compiles one source key (`rcx` = resolver, `edx` = count, `r8` = items,
/// `r9d` = key, 5th = user overrides or null).
const BUILD_SOURCE: usize = 0x041c_8330;
const BUILD_SOURCE_CODE: [u8; 0x20] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x08,
    0x01, 0x00, 0x00, 0x48, 0x8d, 0xac, 0x24, 0x80, 0x00, 0x00, 0x00, 0xc5, 0xf9, 0x7f, 0x7d, 0x70,
];
/// The chain that reads the named sources from `resolver[0] + 0x20`:
/// `0x41c83c9` passes the resolver to `0x180be60`, which passes `[resolver]`
/// to `0x180c110`, which calls `0x3744e0` (`lea rax, [rcx + 0x20]; ret`).
const NAMED_CHAIN: [(usize, &[u8]); 4] = [
    (
        0x041c_83c9,
        &[
            0x48, 0x8b, 0x4d, 0x48, 0x48, 0x89, 0xda, 0x4d, 0x89, 0xf1, 0xe8, 0x88, 0x3a, 0x64,
            0xfd,
        ],
    ),
    (
        0x0180_beb2,
        &[0x4c, 0x89, 0xf1, 0xe8, 0x56, 0x02, 0x00, 0x00],
    ),
    (0x0180_c132, &[0xe8, 0xa9, 0x83, 0xb6, 0xfe]),
    (0x0037_44e0, &[0x48, 0x8d, 0x41, 0x20, 0xc3]),
];
/// Tells the resolver's listeners to rebuild (`rcx` = resolver).
const NOTIFY: usize = 0x0589_5ff0;
const NOTIFY_CODE: [u8; 0x10] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x8b, 0x59, 0x3c, 0x48, 0x85,
];

/// The mapper applies its event queue (no arguments), detoured.
const PROCESS_EVENTS: usize = 0x041c_b9e0;
const PROCESS_EVENTS_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
const PROCESS_EVENTS_CODE: [u8; 0x18] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x78,
    0xc5, 0xf8, 0x29, 0x7c, 0x24, 0x60, 0xc5, 0xf8,
];

/// The parsed control data's size, and where its maps are.
const ROOT_SIZE: usize = 0x98;
const ROOT_NAMED: usize = 0x20;
const ROOT_SETS: usize = 0x70;
/// The resolver's fields.
const RESOLVER_COMPILED: usize = 0x18;
const RESOLVER_ACTIONS: usize = 0x28;
const RESOLVER_LAYOUT: usize = 0x48;

/// The parameter of no source (the parameter table at `0x65efe60`).
const INVALID_SOURCE: u32 = 0xf000;

/// Sequences of the data: `NONZERO` (918 of the 1,154 mappings, the
/// `*_HOLD` actions included) and `PRESSED, PRESSED` (a double press).
const SEQ_DIRECT: u32 = 0x96d0_4da8;
const SEQ_DOUBLE: u32 = 0xfbe1_582a;


// ---------------------------------------------------------------------------
// The data of ours, in the layout of the title's maps.
// ---------------------------------------------------------------------------

/// A group of the named-source map: 16 control bytes, 16 `{key, param, param2}`.
#[repr(C, align(16))]
struct NamedGroup {
    control: [u8; 16],
    entries: [[u32; 3]; 16],
}
const _: () = assert!(size_of::<NamedGroup>() == 0xd0);

/// An entry of the set map: the key and the set's array `{_, count, items}`.
#[repr(C)]
#[derive(Clone, Copy)]
struct SetEntry {
    key: u32,
    pad: u32,
    capacity: u32,
    count: u32,
    items: *const Mapping,
}
#[repr(C, align(16))]
struct SetGroup {
    control: [u8; 16],
    entries: [SetEntry; 16],
}
const _: () = assert!(size_of::<SetGroup>() == 0x190);

/// A mapping of a set: `{action, sequence, source}`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Mapping {
    action: u32,
    sequence: u32,
    source: u32,
}
const _: () = assert!(size_of::<Mapping>() == 12);

/// An item of a compiled source: `{named source, 2nd named source, flags}`.
#[repr(C)]
#[derive(Clone, Copy)]
struct SourceItem {
    named: u32,
    named2: u32,
    /// The data's `Flags` enum: 0 is what the pad buttons and sticks use.
    flags: u8,
    pad: [u8; 3],
}
const _: () = assert!(size_of::<SourceItem>() == 12);

/// A map's header in the root: groups, entries, the groups.
#[repr(C)]
struct MapHeader {
    groups: u32,
    count: u32,
    data: usize,
}

#[repr(C, align(16))]
struct FakeRoot([u8; ROOT_SIZE]);

/// Our data, built at each injection from the key table (`crate::keymap`).
/// The title reads it only during the injection.
struct Data {
    sets: Box<SetGroup>,
    root: Box<FakeRoot>,
    /// The named-source map with the keys' slots.
    named_all: Vec<NamedGroup>,
    /// The keys' set (`larp_keys`): its mappings and its sources' items.
    key_mappings: Vec<Mapping>,
    key_items: Vec<SourceItem>,
    key_set_key: u32,
}

/// Builds a named-source map of the title's layout (`0x180c110`'s search):
/// groups of 16 control bytes (`key & 0x7f`, 0x80 = empty) and 16 entries
/// `{key, param, param2}`, a key in the first group from `(key >> 7) & (n -
/// 1)` with an empty byte, at most half full (every search ends at a group
/// with an empty byte). A key twice is put once.
fn build_named_map(entries: &[[u32; 3]]) -> Vec<NamedGroup> {
    let mut groups = 1usize;
    while groups * 8 < entries.len() {
        groups *= 2;
    }
    let mask = groups - 1;
    let mut map: Vec<NamedGroup> = (0..groups)
        .map(|_| NamedGroup {
            control: [0x80; 16],
            entries: [[0; 3]; 16],
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    for e in entries {
        if !seen.insert(e[0]) {
            continue;
        }
        let mut g = (e[0] as usize >> 7) & mask;
        loop {
            if let Some(slot) = map[g].control.iter().position(|&c| c == 0x80) {
                map[g].control[slot] = (e[0] & 0x7f) as u8;
                map[g].entries[slot] = *e;
                break;
            }
            g = (g + 1) & mask;
        }
    }
    map
}

// SAFETY: plain data; the raw pointer inside points into the same struct's boxes.
unsafe impl Send for Data {}

fn build_data() -> Data {
    let empty = SetEntry {
        key: 0,
        pad: 0,
        capacity: 0,
        count: 0,
        items: std::ptr::null(),
    };
    Data {
        sets: Box::new(SetGroup {
            control: [0x80; 16],
            entries: [empty; 16],
        }),
        root: Box::new(FakeRoot([0; ROOT_SIZE])),
        named_all: Vec::new(),
        key_mappings: Vec::new(),
        key_items: Vec::new(),
        key_set_key: joaat(KEY_SET_NAME),
    }
}

/// The keys' set (`crate::keymap`).
const KEY_SET_NAME: &str = "larp_keys";

// ---------------------------------------------------------------------------
// Reading the resolver's maps (the title's layout; read only).
// ---------------------------------------------------------------------------

/// Finds `key` in a map of the title: `groups` groups of 16 control bytes
/// then 16 entries of `entry` bytes, the key first; the probe starts at
/// `(key >> 7) & (groups - 1)` and stops at a group with an empty byte.
///
/// # Safety
/// `data` is a live map of that layout with `groups` groups (a power of two).
unsafe fn map_find(
    groups: u32,
    data: usize,
    stride: usize,
    entry: usize,
    key: u32,
) -> Option<usize> {
    if groups == 0 || data == 0 || !groups.is_power_of_two() {
        return None;
    }
    let mask = groups - 1;
    let wanted = (key & 0x7f) as u8;
    let mut group = (key >> 7) & mask;
    for _ in 0..groups {
        let base = data + group as usize * stride;
        // SAFETY: inside the map, by contract.
        let control = unsafe { std::slice::from_raw_parts(base as *const u8, 16) };
        for (slot, &c) in control.iter().enumerate() {
            let at = base + 0x10 + slot * entry;
            // SAFETY: as above.
            if c == wanted && unsafe { (at as *const u32).read() } == key {
                return Some(at);
            }
        }
        if control.contains(&0x80) {
            return None;
        }
        group = (group + 1) & mask;
    }
    None
}

/// The `{sequence, source}` pairs the resolver has for an action.
///
/// # Safety
/// `resolver` is a live resolver, not being changed by another thread.
unsafe fn action_pairs(resolver: usize, action: u32) -> Vec<(u32, u32)> {
    // SAFETY: the resolver's per-action map, by contract.
    unsafe {
        let groups = ((resolver + RESOLVER_ACTIONS) as *const u32).read();
        let data = ((resolver + RESOLVER_ACTIONS + 8) as *const usize).read();
        let Some(at) = map_find(groups, data, 0x210, 0x20, action) else {
            return Vec::new();
        };
        let count = ((at + 0xc) as *const u32).read() as usize;
        let pairs = ((at + 0x10) as *const usize).read();
        if pairs == 0 || count > 64 {
            return Vec::new();
        }
        (0..count)
            .map(|i| {
                let p = (pairs + i * 8) as *const u32;
                (p.read(), p.add(1).read())
            })
            .collect()
    }
}

/// Whether the resolver has a compiled source `key`, and its list's length.
///
/// # Safety
/// As [`action_pairs`].
unsafe fn compiled_len(resolver: usize, key: u32) -> Option<u32> {
    // SAFETY: the resolver's compiled-source map, by contract.
    unsafe {
        let groups = ((resolver + RESOLVER_COMPILED) as *const u32).read();
        let data = ((resolver + RESOLVER_COMPILED + 8) as *const usize).read();
        map_find(groups, data, 0x190, 0x18, key).map(|at| ((at + 0xc) as *const u32).read())
    }
}

// ---------------------------------------------------------------------------
// The compile detour.
// ---------------------------------------------------------------------------

type CompileFn = unsafe extern "C" fn(usize);
type ActivateSetFn = unsafe extern "C" fn(usize, u32);
type BuildSourceFn = unsafe extern "C" fn(usize, u32, *const SourceItem, u32, usize);
type NotifyFn = unsafe extern "C" fn(usize);
type ProcessEventsFn = unsafe extern "C" fn();

/// `LARP_NATIVE_KEYMAP=1` (`crate::keymap`): the keys by action.
static KEYS_ON: LazyLock<bool> = LazyLock::new(crate::keymap::requested);

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_COMPILE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_PROCESS: AtomicUsize = AtomicUsize::new(0);
static INJECTIONS: AtomicU64 = AtomicU64::new(0);
static DATA: LazyLock<Mutex<Data>> = LazyLock::new(|| Mutex::new(build_data()));

thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

/// In place of `COMPILE`: the title's compile, then ours.
unsafe extern "C" fn compile_hook(resolver: usize) {
    let original = ORIGINAL_COMPILE.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached.
    unsafe { std::mem::transmute::<usize, CompileFn>(original)(resolver) };
    if INSIDE.with(|c| c.replace(true)) {
        return;
    }
    // SAFETY: the title's resolver, on the thread that just compiled it.
    unsafe { inject(resolver) };
    INSIDE.with(|c| c.set(false));
}

/// The flags of the action's active pad mapping on `axis`, or on the other
/// stick's same axis (the southpaw sets): its `{sequence, source}` pairs,
/// each source in the root's source map and each named source in the
/// root's named-source map (any flags).
///
/// # Safety
/// `resolver` is the resolver the title just compiled and `root` its control data.
unsafe fn pad_axis_flags(resolver: usize, root: usize, action: u32, axis: u32) -> Option<u8> {
    let mirror = axis ^ 2;
    // SAFETY: the resolver and its root, by contract (read only).
    unsafe {
        let (src_groups, src_data) = (((root + 0x30) as *const u32).read(), ((root + 0x38) as *const usize).read());
        let (named_groups, named_data) =
            (((root + ROOT_NAMED) as *const u32).read(), ((root + ROOT_NAMED + 8) as *const usize).read());
        let mut other = None;
        for (_, source) in action_pairs(resolver, action) {
            let Some(at) = map_find(src_groups, src_data, 0x190, 0x18, source) else {
                continue;
            };
            let count = ((at + 0xc) as *const u32).read() as usize;
            let items = ((at + 0x10) as *const usize).read();
            if items == 0 || count > 16 {
                continue;
            }
            for i in 0..count {
                let item = ((items + i * 12) as *const SourceItem).read_unaligned();
                let Some(entry) = map_find(named_groups, named_data, 0xd0, 0xc, item.named) else {
                    continue;
                };
                let param = ((entry + 4) as *const u32).read();
                if param == axis {
                    return Some(item.flags);
                }
                if param == mirror && other.is_none() {
                    other = Some(item.flags);
                }
            }
        }
        other
    }
}

/// Adds the keys' set and sources (`crate::keymap`) to `resolver` through
/// the title's functions.
///
/// # Safety
/// `resolver` is the resolver the title just compiled, on its thread.
unsafe fn inject(resolver: usize) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || resolver == 0 {
        return;
    }
    // SAFETY: the resolver's first fields (the title just used them).
    let (root, layout) = unsafe {
        (
            (resolver as *const usize).read(),
            ((resolver + RESOLVER_LAYOUT) as *const u32).read(),
        )
    };
    if root == 0 || layout == 0 {
        static LOGGED: AtomicBool = AtomicBool::new(false);
        if !LOGGED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                resolver = format_args!("{resolver:#x}"),
                root = format_args!("{root:#x}"),
                layout = format_args!("{layout:#x}"),
                "menu mappings: the resolver has no control data or no layout yet: nothing added this time"
            );
        }
        return;
    }
    let keys = *KEYS_ON;
    let mut data = DATA.lock().unwrap_or_else(|e| e.into_inner());

    // The keys' slots and mappings, from the title's own mappings of each
    // action (its sequences; a stick's flags) read before ours go in.
    let plan = keys.then(|| {
        let sequences = |action: u32| -> Vec<u32> {
            // SAFETY: the resolver, by contract.
            let mut seqs: Vec<u32> = unsafe { action_pairs(resolver, action) }
                .into_iter()
                .filter(|&(_, source)| !is_key_source(source))
                .map(|(seq, _)| seq)
                .collect();
            seqs.sort_unstable();
            seqs.dedup();
            seqs
        };
        // SAFETY: the resolver the title just compiled and its root.
        let stick = |action: u32, axis: u32| unsafe { pad_axis_flags(resolver, root, action, axis) };
        crate::keymap::plan(&sequences, &stick)
    });
    if let Some(plan) = &plan {
        let mut known = KEY_SOURCES.lock().unwrap_or_else(|e| e.into_inner());
        known.extend(plan.slots.iter().map(|s| s.source));
    }

    // Ours must be new to the resolver.
    let clash = plan
        .iter()
        .flat_map(|p| p.slots.iter().map(|s| (format!("key slot {:#010x}", s.named), s.source)))
        // SAFETY: the resolver, by contract.
        .find(|&(_, key)| unsafe { compiled_len(resolver, key) }.is_some());
    if let Some((what, key)) = clash {
        tracing::warn!(
            source = %what,
            key = format_args!("{key:#010x}"),
            "menu mappings: the title already has a source with our key: nothing added"
        );
        return;
    }
    // The copy of the root with our two maps.
    // SAFETY: the root is the title's 0x98-byte control data.
    unsafe {
        std::ptr::copy_nonoverlapping(root as *const u8, data.root.0.as_mut_ptr(), ROOT_SIZE);
    }
    // The named sources: the keys' slots.
    let mut named_entries: Vec<[u32; 3]> = Vec::new();
    if let Some(plan) = &plan {
        named_entries.extend(plan.slots.iter().map(|s| [s.named, s.param, INVALID_SOURCE]));
        data.key_mappings = plan
            .mappings
            .iter()
            .map(|&(action, sequence, source, _)| Mapping { action, sequence, source })
            .collect();
        data.key_items = plan
            .slots
            .iter()
            .map(|s| SourceItem {
                named: s.named,
                named2: 0,
                flags: s.flags,
                pad: [0; 3],
            })
            .collect();
    }
    data.named_all = build_named_map(&named_entries);
    let key_set_key = data.key_set_key;
    // The set map: the keys' set.
    {
        let key_count = data.key_mappings.len() as u32;
        let key_items = data.key_mappings.as_ptr();
        let sets = &mut *data.sets;
        sets.control[0] = 0x80;
        sets.entries[0] = SetEntry {
            key: 0,
            pad: 0,
            capacity: 0,
            count: 0,
            items: std::ptr::null(),
        };
        if plan.is_some() {
            sets.control[0] = (key_set_key & 0x7f) as u8;
            sets.entries[0] = SetEntry {
                key: key_set_key,
                pad: 0,
                capacity: key_count,
                count: key_count,
                items: key_items,
            };
        }
    }
    let named_groups = data.named_all.len() as u32;
    let named = MapHeader {
        groups: named_groups,
        count: named_entries.len() as u32,
        data: data.named_all.as_ptr() as usize,
    };
    let sets = MapHeader {
        groups: 1,
        count: u32::from(plan.is_some()),
        data: &*data.sets as *const SetGroup as usize,
    };
    let fake = data.root.0.as_mut_ptr() as usize;
    // SAFETY: inside our 0x98-byte copy.
    unsafe {
        ((fake + ROOT_NAMED) as *mut MapHeader).write_unaligned(named);
        ((fake + ROOT_SETS) as *mut MapHeader).write_unaligned(sets);
    }
    // SAFETY: addresses of the title's functions (bytes compared at install).
    let (activate, build, notify) = unsafe {
        (
            std::mem::transmute::<usize, ActivateSetFn>(base + ACTIVATE_SET),
            std::mem::transmute::<usize, BuildSourceFn>(base + BUILD_SOURCE),
            std::mem::transmute::<usize, NotifyFn>(base + NOTIFY),
        )
    };
    // SAFETY: the title's functions (bytes compared at install) on the
    // title's thread; `resolver[0]` is the root again before anything else
    // of the title runs here, and our data outlives the calls (the title
    // copies what it keeps into its own allocations).
    unsafe {
        (resolver as *mut usize).write(fake);
        if let Some(plan) = &plan {
            activate(resolver, key_set_key);
            for (item, slot) in data.key_items.iter().zip(&plan.slots) {
                build(resolver, 1, item, slot.source, 0);
            }
        }
        (resolver as *mut usize).write(root);
    }

    let n = INJECTIONS.fetch_add(1, Ordering::Relaxed) + 1;
    // The keys: every mapping in the action's map and every source compiled.
    let mut key_missing = 0usize;
    if let Some(plan) = &plan {
        let mut lines = 0;
        for &(action, sequence, source, index) in &plan.mappings {
            // SAFETY: the resolver, by contract.
            let in_map = unsafe { action_pairs(resolver, action) }.contains(&(sequence, source));
            // SAFETY: as above.
            let compiled = unsafe { compiled_len(resolver, source) };
            if !in_map || compiled.is_none() {
                key_missing += 1;
                if lines < 8 {
                    lines += 1;
                    tracing::warn!(
                        binding = %crate::keymap::id_of(index),
                        action = format_args!("{action:#010x}"),
                        sequence = format_args!("{sequence:#010x}"),
                        in_action_map = in_map,
                        compiled = ?compiled,
                        "keymap: a key mapping of ours is not in the resolver after adding it"
                    );
                }
            }
        }
        if key_missing == 0 || key_missing < plan.mappings.len() {
            crate::keymap::note_injected();
        }
        // SAFETY: the resolver the title just compiled, ours in.
        unsafe { log_sequences(resolver, plan) };
    }
    drop(data);
    // SAFETY: the title's function; the resolver is whole again.
    unsafe { notify(resolver) };
    if let Some(plan) = &plan {
        static KEY_LINES: AtomicU64 = AtomicU64::new(0);
        if key_missing != 0 || KEY_LINES.fetch_add(1, Ordering::Relaxed) < 4 {
            tracing::info!(
                resolver = format_args!("{resolver:#x}"),
                layout = format_args!("{layout:#x}"),
                injection = n,
                slots = plan.slots.len(),
                slots_with_key = plan.with_key,
                mappings = plan.mappings.len(),
                missing = key_missing,
                stick_flags_from_title = plan.stick_flags_from_title,
                esc_in_game_only = plan.esc_game,
                mirror_without_pad = plan.mirror_without_pad,
                named_groups,
                "keymap: KEY_* mappings added (by action, native sources of ours) after the title compiled its control data; listeners told"
            );
            tracing::info!(
                check = %plan.stick_check.join("; "),
                "keymap: stick sign check (the engine's sticks: +1 right/down; MOVE_UD with the title's flags 2: W -> -1 = forward, as the pad's stick up)"
            );
            for (group, count, sample) in &plan.groups {
                tracing::info!(
                    group = %group,
                    keys = count,
                    sample = %sample,
                    "keymap: KEY_* mappings added in group"
                );
            }
        }
    }
}

/// The compiled sources of the keys' slots (for the sequences: a pair of
/// ours is not the title's).
static KEY_SOURCES: LazyLock<Mutex<std::collections::HashSet<u32>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

/// Actions whose pad and key sequences are logged at each injection (once
/// per distinct content): the cases measured (E, M, Tab and its tap/hold
/// actions) and the mouse's attack.
const SEQUENCE_REPORT: [&str; 9] = [
    "INPUT_ENTER",
    "INPUT_MAP",
    "INPUT_OPEN_WHEEL_MENU",
    "INPUT_QUICK_EQUIP_ITEM",
    "INPUT_TOGGLE_HOLSTER",
    "INPUT_PICKUP",
    "INPUT_SURRENDER",
    "INPUT_FRONTEND_SELECT",
    "INPUT_ATTACK",
];
static SEQUENCES_LOGGED: LazyLock<Mutex<std::collections::HashMap<u32, String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

/// A sequence's name where the data names it (the title's control data).
fn sequence_label(seq: u32) -> String {
    let name = match seq {
        SEQ_DIRECT => "NONZERO",
        SEQ_DOUBLE => "PRESSED,PRESSED",
        0xe68a_4a98 => "weapon (Weapon, 0.8)",
        0x7a23_5616 => "PRESSED",
        0x3514_be4e => "PRESSED then DOWN 150 ms (hold)",
        0x44a2_7fb3 => "PRESSED then DOWN 200 ms (hold)",
        0x643b_144a => "PRESSED then RELEASED in 350 ms (tap)",
        0xac2f_cc52 => "PRESSED then RELEASED in 200 ms (tap)",
        0x254b_1c19 => "PRESSED then DOWN",
        _ => "",
    };
    if name.is_empty() {
        format!("{seq:#010x}")
    } else {
        format!("{name} ({seq:#010x})")
    }
}

/// `keymap: sequence pad vs key`: per reported action, the title's own
/// pairs `{sequence, source}` against our key pairs, read back from the
/// resolver after the injection.
///
/// # Safety
/// `resolver` is the resolver the title just compiled, on its thread.
unsafe fn log_sequences(resolver: usize, plan: &crate::keymap::Plan) {
    let mut logged = SEQUENCES_LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    for name in SEQUENCE_REPORT {
        let action = joaat(name);
        // SAFETY: the caller's promise.
        let pairs = unsafe { action_pairs(resolver, action) };
        let pad: Vec<String> = pairs
            .iter()
            .filter(|&&(_, src)| !is_key_source(src))
            .map(|&(seq, src)| format!("{} on {src:#010x}", sequence_label(seq)))
            .collect();
        let key: Vec<String> = pairs
            .iter()
            .filter(|&&(_, src)| is_key_source(src))
            .map(|&(seq, src)| {
                let param = plan.slots.iter().find(|s| s.source == src).map_or(INVALID_SOURCE, |s| s.param);
                format!("{} on {}", sequence_label(seq), crate::inputnames::param_label(param))
            })
            .collect();
        let pad_seqs: std::collections::BTreeSet<u32> =
            pairs.iter().filter(|&&(_, src)| !is_key_source(src)).map(|&(q, _)| q).collect();
        let key_seqs: std::collections::BTreeSet<u32> =
            pairs.iter().filter(|&&(_, src)| is_key_source(src)).map(|&(q, _)| q).collect();
        let line = format!("{} | {}", pad.join("; "), key.join("; "));
        if logged.get(&action) == Some(&line) {
            continue;
        }
        logged.insert(action, line);
        tracing::info!(
            action = name,
            pad = %if pad.is_empty() { "none".to_owned() } else { pad.join("; ") },
            key = %if key.is_empty() { "none".to_owned() } else { key.join("; ") },
            same_sequences = pad_seqs == key_seqs,
            resolver = format_args!("{resolver:#x}"),
            "keymap: sequence pad vs key (the title's pairs of the action against ours, read back after the injection)"
        );
    }
}

fn is_key_source(source: u32) -> bool {
    KEY_SOURCES.lock().unwrap_or_else(|e| e.into_inner()).contains(&source)
}

// ---------------------------------------------------------------------------
// The event queue.
// ---------------------------------------------------------------------------

/// In place of `PROCESS_EVENTS`: the title's list of active contexts read,
/// then the title's function.
unsafe extern "C" fn process_events_hook() {
    // Under the mapper's lock, as the title's list of active contexts wants.
    crate::contextprobe::poll_active_contexts();
    let original = ORIGINAL_PROCESS.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached.
    unsafe { std::mem::transmute::<usize, ProcessEventsFn>(original)() };
}

// ---------------------------------------------------------------------------
// Install.
// ---------------------------------------------------------------------------

fn image_size(base: usize) -> usize {
    // SAFETY: a mapped image keeps its headers.
    unsafe {
        let nt = base + ((base + 0x3c) as *const u32).read_unaligned() as usize;
        ((nt + 0x50) as *const u32).read_unaligned() as usize
    }
}

fn bytes_match(base: usize, rva: usize, expected: &[u8]) -> bool {
    if rva.saturating_add(expected.len()) > image_size(base) {
        return false;
    }
    // SAFETY: inside the mapped image, whose headers gave its size.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) == expected }
}

/// Places the two detours when `LARP_NATIVE_KEYMAP=1` and every function and
/// reference used is build 1.0.2.1's.
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(base: usize) {
    if !*KEYS_ON {
        return;
    }
    let checks: [(&str, usize, &[u8]); 8] = [
        ("1c82440 (compile sources)", COMPILE, &COMPILE_CODE),
        (
            "1c82602 (its call of 41c8330)",
            COMPILE_BUILD_CALL,
            &COMPILE_BUILD_CALL_BYTES,
        ),
        (
            "1c82671 (its jmp to 5895ff0)",
            COMPILE_TAIL,
            &COMPILE_TAIL_BYTES,
        ),
        ("41c7c00 (activate a set)", ACTIVATE_SET, &ACTIVATE_SET_CODE),
        (
            "41c8330 (compile a source)",
            BUILD_SOURCE,
            &BUILD_SOURCE_CODE,
        ),
        ("5895ff0 (notify)", NOTIFY, &NOTIFY_CODE),

        (
            "41cb9e0 (apply event queue)",
            PROCESS_EVENTS,
            &PROCESS_EVENTS_CODE,
        ),
        ("named-source chain", NAMED_CHAIN[0].0, NAMED_CHAIN[0].1),
    ];
    let bad = checks
        .iter()
        .map(|&(what, rva, code)| (what, rva, bytes_match(base, rva, code)))
        .chain(
            NAMED_CHAIN[1..]
                .iter()
                .map(|&(rva, code)| ("named-source chain", rva, bytes_match(base, rva, code))),
        )
        .find(|&(_, _, ok)| !ok);
    if let Some((what, rva, _)) = bad {
        tracing::warn!(
            at = format_args!("{:#x}", PREFERRED + rva),
            function = what,
            "menu mappings: not build 1.0.2.1's code: no key mappings (LARP_NATIVE_KEYMAP ignored)"
        );
        return;
    }
    BASE.store(base, Ordering::Release);
    LazyLock::force(&DATA);
    // The table and the user's file, read now (logged once).
    let n = crate::keymap::bindings().len();
    tracing::info!(
        bindings = n,
        legacy_pad_keys = crate::keymap::legacy_pad_keys(),
        "keymap: LARP_NATIVE_KEYMAP=1: the keys go in as KEY_* mappings by action after each compile of the control data"
    );

    // SAFETY: the caller's promise; the prologue is whole instructions
    // without branches or RIP-relative operands, at the function's entry.
    match unsafe {
        larp_loader::detour(
            base + COMPILE,
            &COMPILE_PROLOGUE,
            &[],
            compile_hook as *const () as usize,
            &ORIGINAL_COMPILE,
        )
    } {
        Ok(()) => tracing::info!(
            at = format_args!("{:#x}", PREFERRED + COMPILE),
            "menu mappings: hook placed on the control data compile (the KEY_* mappings go in after each compile)"
        ),
        Err(e) => {
            tracing::warn!(error = %e, "menu mappings: compile hook not placed: no mappings");
            return;
        }
    }
    // SAFETY: as above.
    match unsafe {
        larp_loader::detour(
            base + PROCESS_EVENTS,
            &PROCESS_EVENTS_PROLOGUE,
            &[],
            process_events_hook as *const () as usize,
            &ORIGINAL_PROCESS,
        )
    } {
        Ok(()) => tracing::info!(
            at = format_args!("{:#x}", PREFERRED + PROCESS_EVENTS),
            "menu mappings: hook placed on the mapper's event queue (the title's list of active contexts is read there)"
        ),
        Err(e) => {
            tracing::warn!(error = %e, "menu mappings: event hook not placed: the contexts on are read from the slots' tops only")
        }
    }
}

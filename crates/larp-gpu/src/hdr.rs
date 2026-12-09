//! HDR10 presentation: queries the host display's HDR luminance via
//! `IDXGIOutput6::GetDesc1` for `XDisplayTryEnableHdrMode` (`larp_hle`'s
//! display module) and configures the swap chain's colour space from the scene
//! plane the title presents (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`).
//!
//! With HDR on, the title renders its scene in HDR10 (PQ, BT.2020, ten-bit)
//! and passes its interface as an SDR plane (colour space 0) beside the
//! scene's HDR10 plane (colour space 12). The interface (`crate::planes`) and
//! the layer's panels (`crate::overlay`) are brought into PQ at the paper
//! white ([`paper_white`], 80 to 500 nits, 150 by default).
//!
//! The settings' `hdr`, `hdr_paper_white` and `hdr_peak_nits` rows (F10 and
//! `settings.ini`) ask for the same things as the variables (`LARP_HDR`,
//! `LARP_HDR_PAPER_WHITE`, `LARP_HDR_MAX_NITS`). A variable wins over its
//! row, and that is decided in one place for all three: `larp_hle::settings`
//! gives the `ask_*` functions here the variable's value where one is set,
//! else the row's. What was asked is then taken first for all three
//! ([`hdr_wanted`], [`nits_wanted`]); the variable is read here only with
//! nothing asked (a value the settings do not take, the old `DARNER_*` names).
//!
//! Ported from Darner (`darner-gpu/src/host/hdr.rs`, GPL-3.0-or-later).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_TYPE, DXGI_FORMAT,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_OUTPUT_DESC1, IDXGIFactory1, IDXGIOutput6, IDXGISwapChain3,
};
use windows::core::Interface;

static HDR_ACTIVE: AtomicBool = AtomicBool::new(false);

/// The colour space of the scene plane of the title's last present
/// (`u32::MAX`: none given).
static PLANE_COLOR_SPACE: AtomicU32 = AtomicU32::new(u32::MAX);

/// The plane colour space of HDR10: `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`.
pub(crate) const HDR10: u32 = 12;

/// What the settings ask of HDR10 output: 0 nothing, 1 off, 2 on.
static HDR_ASKED: AtomicU8 = AtomicU8::new(0);
/// The paper white the settings ask for, as an `f32`'s bits; 0 nothing.
static PAPER_WHITE_ASKED: AtomicU32 = AtomicU32::new(0);
/// The peak luminance the settings ask for, as an `f32`'s bits; 0 nothing
/// (the display's own).
static MAX_NITS_ASKED: AtomicU32 = AtomicU32::new(0);

/// The settings' `hdr` row: on, off, or `None` for the layer's default
/// (the variable, else off). The swap chain's colour space is chosen once
/// ([`display_info`]), so it is for the next start.
pub fn ask_hdr(on: Option<bool>) {
    HDR_ASKED.store(
        match on {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Ordering::Relaxed,
    );
}

/// The settings' `hdr_paper_white` row, in nits; `None` for the default
/// (the variable, else 150). Live: the composer reads it at every present.
pub fn ask_paper_white(nits: Option<f32>) {
    PAPER_WHITE_ASKED.store(asked_bits(nits, PAPER_WHITE_RANGE), Ordering::Relaxed);
}

/// The settings' `hdr_peak_nits` row: the peak luminance the title is told
/// the display has, which its own tone mapping aims at; `None` for the
/// display's own (the variable, else what DXGI reports). Read once
/// ([`display_info`]), so it is for the next start.
pub fn ask_max_nits(nits: Option<f32>) {
    MAX_NITS_ASKED.store(asked_bits(nits, MAX_NITS_RANGE), Ordering::Relaxed);
}

const PAPER_WHITE_RANGE: (f32, f32) = (80.0, 500.0);
const MAX_NITS_RANGE: (f32, f32) = (200.0, 10_000.0);

/// A value asked for as kept in its atomic: within `range`, 0 for none or
/// one that is not a number.
fn asked_bits(nits: Option<f32>, range: (f32, f32)) -> u32 {
    match nits {
        Some(v) if v.is_finite() => v.clamp(range.0, range.1).to_bits(),
        _ => 0,
    }
}

/// What [`asked_bits`] kept.
fn asked_nits(bits: u32) -> Option<f32> {
    (bits != 0).then(|| f32::from_bits(bits))
}

/// A number of nits: what the settings ask (the variable's value where one
/// is set, else the row's), else the variable as read here, as
/// [`hdr_wanted`] decides on and off.
fn nits_wanted(asked: Option<f32>, env: Option<f32>) -> Option<f32> {
    asked.or(env)
}

/// The peak a `LARP_HDR_MAX_NITS` value gives: none for one that is not a
/// number, else the number within 200..=10000.
fn env_max_nits(value: Option<&str>) -> Option<f32> {
    value
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map(|n| n.clamp(MAX_NITS_RANGE.0, MAX_NITS_RANGE.1))
}

/// Whether HDR10 output is on: what the settings ask (0 nothing, 1 off,
/// 2 on), else the variable.
fn hdr_wanted(asked: u8, env_on: bool) -> bool {
    match asked {
        1 => false,
        2 => true,
        _ => env_on,
    }
}

/// Whether HDR10 output was opted in, by `LARP_HDR=1` or the settings'
/// `hdr` row.
pub fn hdr_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    let env_on = *ON.get_or_init(|| {
        std::env::var("LARP_HDR").is_ok_and(|v| asked_on(&v))
            || std::env::var("DARNER_HDR").is_ok_and(|v| asked_on(&v))
    });
    hdr_wanted(HDR_ASKED.load(Ordering::Relaxed), env_on)
}

/// Whether a `LARP_HDR` value asks for HDR10: `1`, the spaces around it
/// left out (a cmd line's `set LARP_HDR=1 && ...` leaves `1 `, which kept
/// HDR off with nothing said), as `LARP_HDR_PAPER_WHITE` is read.
fn asked_on(value: &str) -> bool {
    value.trim() == "1"
}

/// Whether the swap chain is currently presenting in HDR (PQ or scRGB).
pub fn hdr_active() -> bool {
    HDR_ACTIVE.load(Ordering::Relaxed)
}

/// The scene plane's colour space at a present (`crate::queue`).
pub(crate) fn set_plane_color_space(color_space: Option<u32>) {
    PLANE_COLOR_SPACE.store(color_space.unwrap_or(u32::MAX), Ordering::Relaxed);
}

/// The paper white a `LARP_HDR_PAPER_WHITE` value gives: 150 for none or
/// one that is not a number, else the number within 80..=500.
fn env_paper_white(value: Option<&str>) -> f32 {
    value
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(150.0)
        .clamp(PAPER_WHITE_RANGE.0, PAPER_WHITE_RANGE.1)
}

/// SDR UI paper white brightness in nits on an HDR10 output: the settings'
/// `hdr_paper_white` row, else `LARP_HDR_PAPER_WHITE` (80..=500), else 150.
/// Live: the composer reads it at every present.
pub fn paper_white() -> f32 {
    static NITS: OnceLock<f32> = OnceLock::new();
    let env = || {
        *NITS.get_or_init(|| {
            let value = std::env::var("LARP_HDR_PAPER_WHITE").or_else(|_| std::env::var("DARNER_HDR_PAPER_WHITE")).ok();
            env_paper_white(value.as_deref())
        })
    };
    asked_nits(PAPER_WHITE_ASKED.load(Ordering::Relaxed)).unwrap_or_else(env)
}

/// SMPTE ST 2084's constants, written as the standard writes them.
pub(crate) const PQ_M1: f64 = 2610.0 / 16384.0;
pub(crate) const PQ_M2: f64 = 2523.0 / 4096.0 * 128.0;
pub(crate) const PQ_C1: f64 = 3424.0 / 4096.0;
pub(crate) const PQ_C2: f64 = 2413.0 / 4096.0 * 32.0;
pub(crate) const PQ_C3: f64 = 2392.0 / 4096.0 * 32.0;

/// Linear BT.709 to linear BT.2020, rows applied to a column (r, g, b);
/// `crate::planes` carries the same digits.
pub(crate) const P709_TO_P2020: [[f64; 3]; 3] = [
    [0.6274039, 0.3292830, 0.0433131],
    [0.0690973, 0.9195404, 0.0113623],
    [0.0163914, 0.0880133, 0.8955953],
];

/// SMPTE ST 2084 inverse EOTF: nits (0 to 10000) to the 0 to 1 PQ signal.
pub(crate) fn pq_encode(nits: f64) -> f64 {
    let y = if nits.is_finite() { nits.clamp(0.0, 10000.0) / 10000.0 } else { 0.0 };
    let p = y.powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * p) / (1.0 + PQ_C3 * p)).powf(PQ_M2)
}

/// An SDR colour (8-bit, gamma 2.2, BT.709) as an R10G10B10A2 word on an
/// HDR10 output: BT.2020 in PQ, its white at `white` nits.
pub(crate) fn pq_word([r, g, b]: [u8; 3], white: f32) -> u32 {
    let lin = [r, g, b].map(|c| (f64::from(c) / 255.0).powf(2.2));
    let code = |row: &[f64; 3]| {
        let l = row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2];
        (pq_encode(l * f64::from(white)) * 1023.0).round() as u32
    };
    let [cr, cg, cb] = P709_TO_P2020.each_ref().map(code);
    cr | cg << 10 | cb << 20 | 3 << 30
}

/// The description of the display to go by: of every card's displays, the
/// first in HDR, else the first.
fn output_desc() -> Option<DXGI_OUTPUT_DESC1> {
    // SAFETY: DXGI calls on interfaces we own.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut all = Vec::new();
        for a in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(output) = adapter.EnumOutputs(o) else { break };
                if let Some(d) = output.cast::<IDXGIOutput6>().ok().and_then(|o| o.GetDesc1().ok()) {
                    all.push(d);
                }
            }
        }
        let picked = all
            .iter()
            .position(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
            .or((!all.is_empty()).then_some(0))?;
        Some(all[picked])
    }
}

/// Host display HDR luminance `[min, max, max_full_frame]` in nits when HDR
/// is on ([`hdr_enabled`]) and the Windows display is in HDR mode
/// (`IDXGIOutput6::GetDesc1`). The settings' `hdr_peak_nits` row, else
/// `LARP_HDR_MAX_NITS`, overrides the peak. Asked once.
pub fn display_info() -> Option<[f32; 3]> {
    static INFO: OnceLock<Option<[f32; 3]>> = OnceLock::new();
    *INFO.get_or_init(|| {
        if !hdr_enabled() {
            return None;
        }
        let Some(d) = output_desc() else {
            tracing::warn!("HDR: could not query DXGI output; falling back to SDR");
            return None;
        };
        tracing::info!(
            asked_by = if HDR_ASKED.load(Ordering::Relaxed) == 2 { "the settings (the hdr row, or LARP_HDR through it)" } else { "the variable" },
            color_space = d.ColorSpace.0,
            min_nits = d.MinLuminance,
            max_nits = d.MaxLuminance,
            max_full_nits = d.MaxFullFrameLuminance,
            "HDR display output queried via DXGI"
        );
        if d.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 {
            tracing::warn!(
                color_space = d.ColorSpace.0,
                "HDR: Windows display is not in HDR mode (turn HDR on in Windows for it); falling back to SDR"
            );
            return None;
        }
        let env_max = std::env::var("LARP_HDR_MAX_NITS").or_else(|_| std::env::var("DARNER_HDR_MAX_NITS")).ok();
        let override_max = nits_wanted(asked_nits(MAX_NITS_ASKED.load(Ordering::Relaxed)), env_max_nits(env_max.as_deref()));
        let min = if d.MinLuminance > 0.0 && d.MinLuminance.is_finite() {
            d.MinLuminance
        } else {
            0.001
        };
        let mut max = if d.MaxLuminance > 100.0 && d.MaxLuminance.is_finite() {
            d.MaxLuminance
        } else {
            1000.0
        };
        let mut max_full = if d.MaxFullFrameLuminance > 100.0 && d.MaxFullFrameLuminance.is_finite() {
            d.MaxFullFrameLuminance
        } else {
            max
        };
        if let Some(m) = override_max {
            max = m;
            max_full = max_full.min(m);
        }
        Some([min, max, max_full])
    })
}


/// The colour space for a swap chain of `format` showing a scene plane in
/// `plane`: HDR10 (PQ, BT.2020) or scRGB only with HDR on and a display in
/// HDR; else the SDR one every swap chain starts in.
fn target_color_space(format: DXGI_FORMAT, plane: Option<u32>) -> DXGI_COLOR_SPACE_TYPE {
    if display_info().is_none() {
        return DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709;
    }
    if plane == Some(HDR10) || (format == DXGI_FORMAT_R10G10B10A2_UNORM && plane != Some(0)) {
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
    } else if plane == Some(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709.0 as u32)
        || (format == DXGI_FORMAT_R16G16B16A16_FLOAT && plane != Some(0))
    {
        DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709
    } else {
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
    }
}

/// The (colour space, format) pair the swap chain last refused, so a refusal is
/// not asked again at every present (`u64::MAX`: none). Cleared with a new
/// swap chain; a different pair is tried again.
static REFUSED: AtomicU64 = AtomicU64::new(u64::MAX);

/// `DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT`.
const SUPPORT_PRESENT: u32 = 1;

/// The colour space a new swap chain, or one whose buffers were made again,
/// starts in: SDR, and no HDR shown until one is set on it.
pub(crate) fn new_swap_chain() -> DXGI_COLOR_SPACE_TYPE {
    HDR_ACTIVE.store(false, Ordering::Relaxed);
    REFUSED.store(u64::MAX, Ordering::Relaxed);
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
}

/// Sets the colour space of `swap_chain` (of `format`, now in `current`)
/// for the scene plane last presented, when it differs. Without HDR the
/// wanted one is the SDR one it is in: nothing is called.
pub(crate) fn show_color_space(
    swap_chain: &IDXGISwapChain3,
    current: &mut DXGI_COLOR_SPACE_TYPE,
    format: DXGI_FORMAT,
) {
    let plane = Some(PLANE_COLOR_SPACE.load(Ordering::Relaxed)).filter(|&c| c != u32::MAX);
    let want = target_color_space(format, plane);
    if *current == want {
        return;
    }
    let pair = u64::from(want.0 as u32) << 32 | u64::from(format.0 as u32);
    if REFUSED.load(Ordering::Relaxed) == pair {
        return;
    }
    // SAFETY: our live swap chain.
    let checked = unsafe { swap_chain.CheckColorSpaceSupport(want) }.ok();
    let support = checked.unwrap_or(0);
    if checked.is_some_and(|s| s & SUPPORT_PRESENT == 0) {
        REFUSED.store(pair, Ordering::Relaxed);
        static WARNED_UNSUPPORTED: AtomicBool = AtomicBool::new(false);
        if !WARNED_UNSUPPORTED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                color_space = want.0,
                format = format.0,
                support,
                "HDR: swap chain cannot present this colour space; staying as it is"
            );
        }
        return;
    }
    // SAFETY: as above.
    match unsafe { swap_chain.SetColorSpace1(want) } {
        Ok(()) => {
            HDR_ACTIVE.store(
                want == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
                    || want == DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709,
                Ordering::Relaxed,
            );
            tracing::info!(color_space = want.0, format = format.0, support, "HDR: swap chain colour space set");
            *current = want;
        }
        Err(e) => {
            REFUSED.store(pair, Ordering::Relaxed);
            static WARNED: AtomicBool = AtomicBool::new(false);
            if !WARNED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    error = %e,
                    color_space = want.0,
                    format = format.0,
                    support,
                    "HDR: swap chain colour space not set (not asked again until the plane or format changes)"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What `LARP_HDR` takes is `settings_tests::hdr_is_asked_for_by_1_with_spaces_around_it`.

    /// SMPTE ST 2084, table values: nits and the 10-bit full range code.
    #[test]
    fn pq_matches_st_2084() {
        for (nits, code) in [(80.0, 497), (100.0, 520), (203.0, 594), (400.0, 668), (1000.0, 769), (10000.0, 1023)] {
            assert_eq!((pq_encode(nits) * 1023.0).round() as u32, code, "{nits} nits");
        }
    }

    #[test]
    fn text_white_is_paper_white_and_black_is_black() {
        assert_eq!(pq_word([0, 0, 0], 150.0), 3 << 30);
        let white = pq_word([255, 255, 255], 150.0);
        let code = (pq_encode(150.0) * 1023.0).round() as u32;
        assert_eq!(white & 0x3ff, code);
        assert_eq!((white >> 10) & 0x3ff, code);
        assert_eq!((white >> 20) & 0x3ff, code);
        assert_eq!(white >> 30, 3);
    }
}

/// The settings' rows and the variables: which one decides (upstream v1.3.1).
#[cfg(test)]
mod settings_tests {
    use super::{
        HDR_ASKED, MAX_NITS_RANGE, PAPER_WHITE_RANGE, ask_hdr, asked_bits, asked_nits, asked_on, env_max_nits, env_paper_white,
        hdr_wanted, nits_wanted,
    };
    use std::sync::atomic::Ordering;

    #[test]
    fn the_settings_row_has_the_last_word_on_hdr_and_nothing_asked_leaves_the_variable() {
        assert!(!hdr_wanted(0, false), "off by default");
        assert!(hdr_wanted(0, true));
        assert!(!hdr_wanted(1, true));
        assert!(hdr_wanted(2, false));
    }

    #[test]
    fn on_off_paper_white_and_peak_are_decided_the_same_way() {
        // What the settings ask goes first for each (they hand over the
        // variable's value where one is set), the variable read here last.
        assert_eq!(nits_wanted(Some(203.0), Some(150.0)), Some(203.0));
        assert_eq!(nits_wanted(None, Some(150.0)), Some(150.0));
        assert_eq!(nits_wanted(None, None), None);
        for (asked, env) in [(Some(true), false), (Some(false), true), (None, true), (None, false)] {
            let code = match asked {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            };
            let nits = nits_wanted(asked.map(|on| if on { 1.0 } else { 0.0 }), Some(if env { 1.0 } else { 0.0 }));
            assert_eq!(hdr_wanted(code, env), nits == Some(1.0), "asked {asked:?}, variable {env}");
        }
    }

    #[test]
    fn the_peak_variable_is_a_number_within_its_range_or_nothing() {
        assert_eq!(env_max_nits(None), None);
        assert_eq!(env_max_nits(Some("bright")), None);
        assert_eq!(env_max_nits(Some("NaN")), None);
        assert_eq!(env_max_nits(Some(" 1450 ")), Some(1450.0));
        assert_eq!(env_max_nits(Some("50")), Some(200.0));
        assert_eq!(env_max_nits(Some("99999")), Some(10_000.0));
    }

    #[test]
    fn the_hdr_row_is_kept_as_asked_for_the_one_read_at_the_titles_question() {
        // `larp_hle::settings::load` asks before a title thread runs; the
        // title's question (`display_info`) reads this once.
        ask_hdr(Some(true));
        assert_eq!(HDR_ASKED.load(Ordering::Relaxed), 2);
        ask_hdr(Some(false));
        assert_eq!(HDR_ASKED.load(Ordering::Relaxed), 1);
        ask_hdr(None);
        assert_eq!(HDR_ASKED.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_value_asked_for_is_kept_within_its_range_and_none_is_none() {
        assert_eq!(asked_nits(asked_bits(None, PAPER_WHITE_RANGE)), None);
        assert_eq!(asked_nits(asked_bits(Some(f32::NAN), PAPER_WHITE_RANGE)), None);
        assert_eq!(asked_nits(asked_bits(Some(203.0), PAPER_WHITE_RANGE)), Some(203.0));
        assert_eq!(asked_nits(asked_bits(Some(20.0), PAPER_WHITE_RANGE)), Some(80.0));
        assert_eq!(asked_nits(asked_bits(Some(900.0), PAPER_WHITE_RANGE)), Some(500.0));
        assert_eq!(asked_nits(asked_bits(Some(1500.0), MAX_NITS_RANGE)), Some(1500.0));
        assert_eq!(asked_nits(asked_bits(Some(50.0), MAX_NITS_RANGE)), Some(200.0));
        assert_eq!(asked_nits(asked_bits(Some(1e9), MAX_NITS_RANGE)), Some(10_000.0));
    }

    #[test]
    fn the_paper_white_is_150_unless_the_variable_says_a_number() {
        assert_eq!(env_paper_white(None), 150.0);
        assert_eq!(env_paper_white(Some("abc")), 150.0);
        assert_eq!(env_paper_white(Some("NaN")), 150.0);
        assert_eq!(env_paper_white(Some(" 203 ")), 203.0);
        assert_eq!(env_paper_white(Some("50")), 80.0);
        assert_eq!(env_paper_white(Some("2000")), 500.0);
    }

    #[test]
    fn hdr_is_asked_for_by_1_with_spaces_around_it() {
        // `set LARP_HDR=1 && larp.exe ...` in cmd leaves `1 `.
        for v in ["1", "1 ", " 1", "\t1\r\n"] {
            assert!(asked_on(v), "{v:?} asks for HDR");
        }
        for v in ["", "0", " 0 ", "10", "on"] {
            assert!(!asked_on(v), "{v:?} does not");
        }
    }
}

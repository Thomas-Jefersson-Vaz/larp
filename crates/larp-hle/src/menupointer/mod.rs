//! The title's UI tree, read for the mouse on the title's list menus (pause
//! menu, start screens), build 1.0.2.1 (RVAs from the preferred base
//! `0x140000000`). [`ui`] has checked reads of the widgets, the screens'
//! navigation behaviours, their items and rects. Nothing here hooks the
//! title: the mouse on the menus' items (`LARP_MENU_POINTER`) builds on it.
//!
//! Read from the 1.0.2.1 binary (`uiScreenNavigationBehavior`, vtable
//! `0x1461b9f10`, 0x1b8 bytes): see [`ui`].
//!
//! Ported from Darner (GPL-3.0, TrustNo1, git.gtahub.st/trustno1/Darner,
//! release v2026.12.04.01), as `crate::mapmouse`; this module is under the
//! same licence.

pub mod ui;

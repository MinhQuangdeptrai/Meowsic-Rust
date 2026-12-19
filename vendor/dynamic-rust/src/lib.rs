// Rustamic (Dynamic Rust) — Windows library adaptation for Meowsic, 2026-12-17.
// Copyright (C) 2026 AndrewNg (AndrewQng) <https://github.com/AndrewQng/DynamicRust>
// SPDX-License-Identifier: GPL-3.0-only
mod audio;
mod backdrop;
mod config;
mod i18n;
mod lyrics;
mod media;
mod notifications;
mod perf;
mod renderer;
mod system;
mod tray;
mod ui;
mod win_app;
pub use win_app::run;
pub use lyrics::{LyricLine, cached_lyrics, media_lyrics_key, resolve_lyrics};

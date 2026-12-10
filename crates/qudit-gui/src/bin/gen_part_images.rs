//! Build-time asset generator for the qudit GUI.
//!
//! Draws the catalogue's imagery in the app's own night-theme
//! treatment — electric-blue line work on charcoal — as build
//! artefacts of the app:
//!
//! - `assets/parts/<id>.png` — one schematic per part and laptop,
//!   its geometry driven by the part's real spec fields (core
//!   counts, slot counts, capacities, lengths), never decoration
//!   copied from a vendor photograph.
//! - `assets/categories/<slug>.png` — one plate per category (and
//!   one for the laptop selector), the category glyph at plate
//!   scale with its label.
//!
//! Deterministic: same catalogue in, same PNGs out. Run from the
//! workspace root:
//! `cargo run -p qudit-gui --bin gen-part-images -- --catalog catalog --out crates/qudit-gui/assets`

#![deny(unsafe_code)]
// Pixel drawing works in small design-space coordinates: the
// float casts size shapes, the truncating casts are the intended
// rounding to device pixels, and the drawing functions use the
// short canvas/spec parameter names uniformly.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::many_single_char_names
)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use image::{ImageBuffer, Rgb, RgbImage};
use qudit_core::Catalog;
use qudit_core::model::{Category, FormFactor, Part, PortSpeed, Spec};

// Night-theme palette (mirrors the Theme global in app.slint).
const BG: Rgb<u8> = Rgb([0x2b, 0x2b, 0x2b]);
const LINE: Rgb<u8> = Rgb([0x7d, 0xf9, 0xff]);
const MUTED: Rgb<u8> = Rgb([0x57, 0xc7, 0xd4]);
const FACE: Rgb<u8> = Rgb([0x36, 0x45, 0x4f]);
const DEEP: Rgb<u8> = Rgb([0x1f, 0x4e, 0x5f]);
const GRID: Rgb<u8> = Rgb([0x33, 0x33, 0x33]);

/// A drawing surface in a 480x360 design space, scaled to pixels.
struct Canvas {
    img: ImageBuffer<Rgb<u8>, Vec<u8>>,
    scale: f32,
}

impl Canvas {
    fn new(scale: f32) -> Canvas {
        let w = (480.0 * scale) as u32;
        let h = (360.0 * scale) as u32;
        let img = ImageBuffer::from_pixel(w, h, BG);
        // Faint blueprint grid + frame, the plate treatment.
        let mut canvas = Canvas { img, scale };
        let mut x = 0.0;
        while x < 480.0 {
            canvas.vline(x, 0.0, 360.0, GRID);
            x += 30.0;
        }
        let mut y = 0.0;
        while y < 360.0 {
            canvas.hline(0.0, 480.0, y, GRID);
            y += 30.0;
        }
        canvas.rect(6.0, 6.0, 468.0, 348.0, FACE);
        canvas
    }

    fn px(&mut self, x: f32, y: f32, color: Rgb<u8>) {
        let (w, h) = self.img.dimensions();
        let xi = (x * self.scale).round() as i64;
        let yi = (y * self.scale).round() as i64;
        let thick = (self.scale.round() as i64).max(1);
        for dx in 0..thick {
            for dy in 0..thick {
                let (px, py) = (xi + dx, yi + dy);
                if px >= 0 && py >= 0 && px < i64::from(w) && py < i64::from(h) {
                    self.img.put_pixel(px as u32, py as u32, color);
                }
            }
        }
    }

    fn hline(&mut self, x0: f32, x1: f32, y: f32, color: Rgb<u8>) {
        let mut x = x0;
        while x <= x1 {
            self.px(x, y, color);
            x += 0.5;
        }
    }

    fn vline(&mut self, x: f32, y0: f32, y1: f32, color: Rgb<u8>) {
        let mut y = y0;
        while y <= y1 {
            self.px(x, y, color);
            y += 0.5;
        }
    }

    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: Rgb<u8>) {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).max(1.0);
        for i in 0..=steps as i64 {
            let t = i as f32 / steps;
            self.px(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, color);
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb<u8>) {
        self.hline(x, x + w, y, color);
        self.hline(x, x + w, y + h, color);
        self.vline(x, y, y + h, color);
        self.vline(x + w, y, y + h, color);
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb<u8>) {
        let mut yy = y;
        while yy <= y + h {
            self.hline(x, x + w, yy, color);
            yy += 1.0;
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgb<u8>) {
        let steps = (r * 8.0).max(8.0) as i64;
        for i in 0..steps {
            let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
            self.px(cx + r * a.cos(), cy + r * a.sin(), color);
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, color: Rgb<u8>) {
        let mut yy = -r;
        while yy <= r {
            let half = (r * r - yy * yy).sqrt();
            self.hline(cx - half, cx + half, cy + yy, color);
            yy += 1.0;
        }
    }

    fn text(&mut self, cx: f32, y: f32, size: f32, text: &str, color: Rgb<u8>) {
        let width = text.chars().count() as f32 * 6.0 * size - size;
        let mut x = cx - width / 2.0;
        for ch in text.chars() {
            draw_glyph(self, x, y, size, ch, color);
            x += 6.0 * size;
        }
    }

    fn save(&self, path: &PathBuf) -> Result<(), String> {
        self.img
            .save(path)
            .map_err(|e| format!("save {}: {e}", path.display()))
    }
}

/// 5x7 bitmap font, rows top to bottom, bit 4 = leftmost pixel.
/// Covers the characters the schematic tags use.
// The glyph table is data, not logic: one row per character.
// The cast of a row byte to a bit index is exact.
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
fn glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
        'X' => [
            0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b01010, 0b10001,
        ],
        'Y' => [
            0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10001, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        '-' => [0, 0, 0, 0b01110, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '+' => [0, 0b00100, 0b00100, 0b01110, 0b00100, 0b00100, 0],
        _ => [0; 7],
    }
}

fn draw_glyph(canvas: &mut Canvas, x: f32, y: f32, size: f32, ch: char, color: Rgb<u8>) {
    let rows = glyph(ch.to_ascii_uppercase());
    for (row, bits) in rows.iter().enumerate() {
        for col in 0..5 {
            if bits & (0b10000 >> col) != 0 {
                canvas.fill_rect(
                    x + col as f32 * size,
                    y + row as f32 * size,
                    size,
                    size,
                    color,
                );
            }
        }
    }
}

fn tag(canvas: &mut Canvas, text: &str) {
    canvas.text(240.0, 316.0, 2.6, text, MUTED);
}

fn capacity_tag(gb: u32) -> String {
    if gb % 1000 == 0 {
        format!("{}TB", gb / 1000)
    } else {
        format!("{gb}GB")
    }
}

fn speed_tag(speed: PortSpeed) -> String {
    match speed {
        PortSpeed::Rj45_1G => "1G".to_string(),
        PortSpeed::SfpPlus10G | PortSpeed::Rj45_10G => "10G".to_string(),
        PortSpeed::Sfp28_25G => "25G".to_string(),
    }
}

/// The per-category glyphs. Every shape parameter comes from the
/// part's spec record (or, for plates, a representative record).
mod art {
    use super::{Canvas, DEEP, LINE, MUTED};
    use qudit_core::model::{
        BoardSpec, CaseSpec, CoolerSpec, CpuSpec, GpuSpec, MemorySpec, ModuleSpec, NicSpec,
        PsuSpec, StorageSpec, SwitchSpec, TransceiverSpec, UpsSpec,
    };

    pub fn cpu(c: &mut Canvas, s: &CpuSpec) {
        // Package with pin stubs, die, and a core grid: one cell
        // per core in the record.
        c.rect(165.0, 75.0, 150.0, 150.0, LINE);
        for i in 0..6 {
            let p = 175.0 + i as f32 * 22.0;
            c.vline(p, 60.0, 75.0, MUTED);
            c.vline(p, 225.0, 240.0, MUTED);
            c.hline(150.0, 165.0, p - 10.0, MUTED);
            c.hline(315.0, 330.0, p - 10.0, MUTED);
        }
        c.rect(195.0, 105.0, 90.0, 90.0, MUTED);
        let cores = s.cores.min(25);
        let cols = (cores as f32).sqrt().ceil() as u32;
        let cell = 76.0 / cols as f32;
        for i in 0..cores {
            let (col, row) = (i % cols, i / cols);
            let (x, y) = (202.0 + col as f32 * cell, 112.0 + row as f32 * cell);
            if i % 2 == 0 {
                c.fill_rect(x, y, cell - 3.0, cell - 3.0, DEEP);
            } else {
                c.rect(x, y, cell - 3.0, cell - 3.0, MUTED);
            }
        }
    }

    pub fn motherboard(c: &mut Canvas, s: &BoardSpec) {
        c.rect(110.0, 80.0, 260.0, 170.0, LINE);
        c.rect(135.0, 105.0, 62.0, 62.0, MUTED); // socket
        for i in 0..s.pcie_slots.min(5) {
            let y = 200.0 + i as f32 * 14.0;
            c.hline(225.0, 350.0, y, MUTED);
        }
        for i in 0..s.m2_slots.min(5) {
            let x = 225.0 + i as f32 * 26.0;
            c.rect(x, 105.0, 18.0, 44.0, MUTED);
        }
        for i in 0..s.memory_slots.min(4) {
            let x = 130.0 + i as f32 * 12.0;
            c.vline(x, 185.0, 240.0, MUTED);
        }
    }

    pub fn memory(c: &mut Canvas, s: &MemorySpec) {
        for i in 0..s.sticks.min(4) {
            let x = 165.0 + i as f32 * 55.0 - (s.sticks.min(4) as f32 * 27.0);
            c.rect(x, 80.0, 42.0, 170.0, LINE);
            for r in 0..4 {
                c.rect(x + 7.0, 95.0 + r as f32 * 34.0, 28.0, 24.0, MUTED);
            }
            c.hline(x + 14.0, x + 28.0, 250.0, LINE);
        }
    }

    pub fn gpu(c: &mut Canvas, s: &GpuSpec) {
        // Card length scales with the record's length_mm; the
        // shroud carries a vent grille and one block per 8 GB of
        // VRAM in the record.
        let w = 200.0 + (s.length_mm.min(340) as f32 - 200.0) * 0.55;
        let x = 240.0 - w / 2.0;
        c.rect(x, 110.0, w, 96.0, LINE);
        for i in 0..7 {
            let gx = x + 14.0 + i as f32 * (w - 28.0) / 7.0;
            c.vline(gx, 126.0, 162.0, MUTED);
        }
        let blocks = (s.vram_gb / 8).min(4);
        for i in 0..blocks {
            c.rect(x + 14.0 + i as f32 * 24.0, 176.0, 17.0, 17.0, MUTED);
        }
        c.rect(x + 8.0, 206.0, 60.0, 12.0, MUTED); // bracket tab
    }

    pub fn storage(c: &mut Canvas, s: &StorageSpec) {
        if s.interface == "nvme" {
            c.rect(120.0, 130.0, 240.0, 52.0, LINE);
            for i in 0..5 {
                c.vline(132.0 + i as f32 * 9.0, 182.0, 196.0, MUTED);
            }
            for i in 0..3 {
                c.rect(190.0 + i as f32 * 52.0, 142.0, 40.0, 28.0, MUTED);
            }
        } else {
            c.rect(140.0, 85.0, 200.0, 160.0, LINE);
            c.circle(225.0, 150.0, 52.0, MUTED);
            c.circle(225.0, 150.0, 30.0, MUTED);
            c.disc(225.0, 150.0, 6.0, LINE);
            c.line(225.0, 150.0, 300.0, 105.0, LINE);
            c.rect(285.0, 92.0, 22.0, 22.0, MUTED);
        }
    }

    pub fn cooler(c: &mut Canvas, s: &CoolerSpec) {
        if s.height_mm < 60 {
            // Low-profile: a flat fan over fins.
            c.rect(140.0, 150.0, 200.0, 60.0, LINE);
            c.circle(240.0, 180.0, 42.0, MUTED);
            c.disc(240.0, 180.0, 7.0, LINE);
            for i in 0..5 {
                let x = 155.0 + i as f32 * 36.0;
                c.vline(x, 210.0, 232.0, MUTED);
            }
        } else {
            // Tower: fin stack with a front fan, height to scale.
            let h = 90.0 + s.height_mm.min(200) as f32 * 0.55;
            let y = 215.0 - h;
            c.rect(185.0, y, 110.0, h, LINE);
            for i in 0..6 {
                let x = 197.0 + i as f32 * 16.0;
                c.vline(x, y + 8.0, 207.0, MUTED);
            }
            c.circle(240.0, y + h / 2.0, 30.0, LINE);
            c.disc(240.0, y + h / 2.0, 6.0, MUTED);
        }
    }

    pub fn psu(c: &mut Canvas, s: &PsuSpec) {
        c.rect(140.0, 90.0, 200.0, 150.0, LINE);
        c.circle(215.0, 165.0, 52.0, MUTED);
        c.circle(215.0, 165.0, 34.0, MUTED);
        c.circle(215.0, 165.0, 16.0, MUTED);
        c.disc(215.0, 165.0, 5.0, LINE);
        for i in 0..3 {
            let x = 292.0 + i as f32 * 13.0;
            c.rect(x, 120.0, 8.0, 26.0, MUTED);
        }
        let _ = s;
    }

    pub fn case(c: &mut Canvas, s: &CaseSpec) {
        if s.rack_units > 0 {
            c.rect(90.0, 120.0, 300.0, 84.0, LINE);
            c.rect(90.0, 120.0, 18.0, 84.0, MUTED);
            c.rect(372.0, 120.0, 18.0, 84.0, MUTED);
            for i in 0..8 {
                c.disc(140.0 + i as f32 * 28.0, 162.0, 4.0, MUTED);
            }
        } else {
            c.rect(165.0, 60.0, 150.0, 210.0, LINE);
            c.rect(180.0, 78.0, 120.0, 84.0, MUTED);
            c.hline(180.0, 300.0, 185.0, MUTED);
            c.hline(180.0, 300.0, 205.0, MUTED);
            c.disc(297.0, 255.0, 4.0, LINE);
        }
    }

    pub fn nic(c: &mut Canvas, s: &NicSpec) {
        c.rect(110.0, 120.0, 260.0, 80.0, LINE);
        c.rect(110.0, 108.0, 14.0, 104.0, MUTED);
        for i in 0..s.ports.min(4) {
            let x = 140.0 + i as f32 * 52.0;
            c.rect(x, 138.0, 40.0, 44.0, MUTED);
            c.disc(x + 20.0, 160.0, 5.0, LINE);
        }
        c.rect(310.0, 150.0, 40.0, 24.0, MUTED);
    }

    pub fn switch_(c: &mut Canvas, s: &SwitchSpec) {
        c.rect(70.0, 125.0, 340.0, 74.0, LINE);
        let ports = s.ports.min(24);
        let per_row = 12;
        for i in 0..ports {
            let (col, row) = (i % per_row, i / per_row);
            let x = 88.0 + col as f32 * 26.0;
            let y = 140.0 + row as f32 * 28.0;
            c.rect(x, y, 19.0, 19.0, MUTED);
        }
    }

    pub fn transceiver(c: &mut Canvas, _s: &TransceiverSpec) {
        c.rect(150.0, 125.0, 180.0, 70.0, LINE);
        for i in 0..4 {
            let x = 168.0 + i as f32 * 34.0;
            c.vline(x, 138.0, 182.0, MUTED);
        }
        c.rect(196.0, 96.0, 88.0, 29.0, MUTED);
        c.hline(215.0, 265.0, 110.0, LINE);
    }

    pub fn ups(c: &mut Canvas, s: &UpsSpec) {
        c.rect(170.0, 80.0, 140.0, 170.0, LINE);
        for i in 0..3 {
            let y = 100.0 + i as f32 * 34.0;
            c.rect(190.0, y, 100.0, 24.0, MUTED);
        }
        // Lightning bolt, line-drawn.
        c.line(252.0, 205.0, 232.0, 232.0, LINE);
        c.line(232.0, 232.0, 246.0, 232.0, LINE);
        c.line(246.0, 232.0, 228.0, 262.0, LINE);
        let _ = s;
    }

    pub fn module(c: &mut Canvas, s: &ModuleSpec) {
        match s.module_kind.as_str() {
            "mainboard" => {
                c.rect(150.0, 95.0, 180.0, 130.0, LINE);
                c.rect(205.0, 130.0, 70.0, 70.0, MUTED);
                c.hline(165.0, 315.0, 112.0, MUTED);
            }
            "gpu" => {
                c.rect(130.0, 120.0, 220.0, 84.0, LINE);
                c.circle(195.0, 162.0, 26.0, MUTED);
                c.circle(285.0, 162.0, 26.0, MUTED);
            }
            "memory" => {
                c.rect(140.0, 135.0, 200.0, 52.0, LINE);
                for i in 0..5 {
                    c.rect(152.0 + i as f32 * 38.0, 146.0, 28.0, 30.0, MUTED);
                }
            }
            "storage" => {
                c.rect(140.0, 140.0, 200.0, 44.0, LINE);
                c.rect(230.0, 150.0, 60.0, 24.0, MUTED);
            }
            "input" => {
                c.rect(150.0, 110.0, 180.0, 110.0, LINE);
                for r in 0..3 {
                    for col in 0..4 {
                        c.rect(
                            168.0 + col as f32 * 40.0,
                            126.0 + r as f32 * 30.0,
                            30.0,
                            20.0,
                            MUTED,
                        );
                    }
                }
            }
            _ => {
                // Expansion card: a small card with a port face.
                c.rect(165.0, 105.0, 150.0, 110.0, LINE);
                c.rect(205.0, 140.0, 70.0, 40.0, MUTED);
            }
        }
    }

    pub fn plain(c: &mut Canvas, category: super::Category, part: &super::Part) {
        use super::Category as Cat;
        match category {
            Cat::OperatingSystem => {
                c.rect(150.0, 85.0, 180.0, 140.0, LINE);
                c.hline(150.0, 330.0, 108.0, MUTED);
                c.disc(165.0, 96.0, 3.5, LINE);
                c.disc(180.0, 96.0, 3.5, MUTED);
                c.rect(168.0, 128.0, 60.0, 40.0, MUTED);
                c.rect(240.0, 128.0, 72.0, 18.0, MUTED);
                c.rect(240.0, 156.0, 72.0, 18.0, MUTED);
            }
            Cat::Monitor => {
                c.rect(130.0, 85.0, 220.0, 132.0, LINE);
                c.rect(142.0, 97.0, 196.0, 108.0, DEEP);
                c.line(240.0, 217.0, 240.0, 245.0, LINE);
                c.hline(205.0, 275.0, 248.0, LINE);
            }
            Cat::Keyboard => {
                c.rect(100.0, 120.0, 280.0, 90.0, LINE);
                for r in 0..3 {
                    for col in 0..9 {
                        c.rect(
                            112.0 + col as f32 * 29.0,
                            132.0 + r as f32 * 24.0,
                            22.0,
                            16.0,
                            MUTED,
                        );
                    }
                }
            }
            Cat::Mouse => {
                c.circle(240.0, 140.0, 34.0, LINE);
                c.circle(240.0, 195.0, 40.0, LINE);
                c.vline(240.0, 106.0, 150.0, MUTED);
                c.rect(234.0, 118.0, 12.0, 24.0, MUTED);
                c.hline(206.0, 274.0, 168.0, MUTED);
            }
            Cat::Accessory => {
                if part.id.contains("cable") {
                    // A cable arc with two connector ends.
                    for t in 0..=40 {
                        let a = t as f32 / 40.0 * std::f32::consts::PI;
                        let y = 200.0 - (a * 2.0).sin() * 40.0;
                        c.disc(150.0 + t as f32 * 4.5, y, 2.5, MUTED);
                    }
                    c.rect(128.0, 148.0, 26.0, 40.0, LINE);
                    c.rect(326.0, 148.0, 26.0, 40.0, LINE);
                } else {
                    // Rack rails: two bars with mounting holes.
                    for (j, y) in [130.0, 190.0].iter().enumerate() {
                        c.rect(110.0, *y, 260.0, 22.0, LINE);
                        for i in 0..6 {
                            c.disc(132.0 + i as f32 * 42.0, y + 11.0, 4.0, MUTED);
                        }
                        let _ = j;
                    }
                }
            }
            Cat::Rack => {
                c.rect(170.0, 55.0, 140.0, 230.0, LINE);
                let units = rack_units_from_name(&part.name).min(16);
                for i in 0..units {
                    let y = 70.0 + i as f32 * (200.0 / units as f32);
                    c.hline(182.0, 298.0, y, MUTED);
                }
            }
            Cat::Pdu => {
                c.rect(80.0, 140.0, 320.0, 56.0, LINE);
                let outlets = outlets_from_source(&part.source).min(10);
                for i in 0..outlets {
                    let x = 108.0 + i as f32 * 34.0;
                    c.circle(x, 168.0, 10.0, MUTED);
                    c.disc(x, 168.0, 2.5, LINE);
                }
            }
            _ => {
                c.rect(165.0, 95.0, 150.0, 130.0, LINE);
                c.circle(240.0, 160.0, 30.0, MUTED);
            }
        }
    }

    pub fn laptop(c: &mut Canvas) {
        c.rect(140.0, 90.0, 200.0, 125.0, LINE);
        c.rect(152.0, 102.0, 176.0, 101.0, DEEP);
        c.line(140.0, 215.0, 118.0, 245.0, LINE);
        c.line(340.0, 215.0, 362.0, 245.0, LINE);
        c.hline(118.0, 362.0, 245.0, LINE);
        c.rect(215.0, 224.0, 50.0, 10.0, MUTED);
    }

    fn rack_units_from_name(name: &str) -> u32 {
        // "12U Open Frame Rack" — the unit count is in the name.
        let bytes = name.as_bytes();
        for i in 0..bytes.len().saturating_sub(1) {
            if bytes[i + 1] == b'U' && bytes[i].is_ascii_digit() {
                let start = (0..i)
                    .rev()
                    .take_while(|&j| bytes[j].is_ascii_digit())
                    .last()
                    .unwrap_or(i);
                if let Ok(n) = name[start..=i].parse::<u32>() {
                    return n;
                }
            }
        }
        8
    }

    fn outlets_from_source(source: &str) -> u32 {
        // "… 8 outlets …" — the outlet count is in the source.
        let words: Vec<&str> = source.split_whitespace().collect();
        for w in words.windows(2) {
            if w[1].starts_with("outlet")
                && let Ok(n) = w[0].parse::<u32>()
            {
                return n;
            }
        }
        6
    }
}

/// A thumbnail variant of a finished canvas: the line work is
/// dilated (per-channel 3x3 maximum) before downscaling, so the
/// schematic stays legible at row size instead of averaging away.
fn thumb_of(img: &RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let mut dilated = img.clone();
    for y in 0..h {
        for x in 0..w {
            let mut px = *img.get_pixel(x, y);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                        let q = img.get_pixel(nx as u32, ny as u32);
                        for c in 0..3 {
                            px.0[c] = px.0[c].max(q.0[c]);
                        }
                    }
                }
            }
            dilated.put_pixel(x, y, px);
        }
    }
    image::imageops::resize(&dilated, 160, 120, image::imageops::FilterType::Triangle)
}

fn save_thumb(canvas: &Canvas, path: &Path) -> Result<(), String> {
    thumb_of(&canvas.img)
        .save(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn part_tag(part: &Part) -> String {
    match &part.spec {
        Spec::Cpu(s) => format!("{}C {}W", s.cores, s.tdp_w),
        Spec::Motherboard(s) => s.chipset.clone(),
        Spec::Memory(s) => format!("{} {}", capacity_tag(s.capacity_gb), s.generation.label()),
        Spec::Gpu(s) => format!("{}GB {}W", s.vram_gb, s.tdp_w),
        Spec::Storage(s) => capacity_tag(s.capacity_gb),
        Spec::Cooler(s) => format!("{}W {}MM", s.tdp_rating_w, s.height_mm),
        Spec::PowerSupply(s) => format!("{}W", s.wattage),
        Spec::Case(s) => match s.max_form_factor {
            FormFactor::MiniItx => "MINI-ITX".to_string(),
            FormFactor::MicroAtx => "MICRO-ATX".to_string(),
            FormFactor::Atx => "ATX".to_string(),
            FormFactor::Eatx => "E-ATX".to_string(),
        },
        Spec::Nic(s) => speed_tag(s.port_speed),
        Spec::NetworkSwitch(s) => format!("{} PORTS", s.ports),
        Spec::Transceiver(s) => speed_tag(s.port_speed),
        Spec::Ups(s) => format!("{}VA", s.va_rating),
        Spec::LaptopModule(s) => s.module_kind.to_uppercase(),
        Spec::Plain => match part.category {
            Category::Monitor => "4K".to_string(),
            Category::OperatingSystem => "OS".to_string(),
            _ => part.category.label().to_uppercase(),
        },
    }
}

fn draw_part(part: &Part) -> Canvas {
    let mut c = Canvas::new(1.0);
    match &part.spec {
        Spec::Cpu(s) => art::cpu(&mut c, s),
        Spec::Motherboard(s) => art::motherboard(&mut c, s),
        Spec::Memory(s) => art::memory(&mut c, s),
        Spec::Gpu(s) => art::gpu(&mut c, s),
        Spec::Storage(s) => art::storage(&mut c, s),
        Spec::Cooler(s) => art::cooler(&mut c, s),
        Spec::PowerSupply(s) => art::psu(&mut c, s),
        Spec::Case(s) => art::case(&mut c, s),
        Spec::Nic(s) => art::nic(&mut c, s),
        Spec::NetworkSwitch(s) => art::switch_(&mut c, s),
        Spec::Transceiver(s) => art::transceiver(&mut c, s),
        Spec::Ups(s) => art::ups(&mut c, s),
        Spec::LaptopModule(s) => art::module(&mut c, s),
        Spec::Plain => art::plain(&mut c, part.category, part),
    }
    tag(&mut c, &part_tag(part));
    c
}

fn draw_plate(category: Option<Category>, catalog: &Catalog) -> Canvas {
    let mut c = Canvas::new(1.5);
    // A representative part of the category carries the glyph; the
    // plate is the category's face, not one part's schematic.
    match category {
        None => {
            art::laptop(&mut c);
            c.text(240.0, 300.0, 3.4, "LAPTOPS", LINE);
        }
        Some(cat) => {
            if let Some(part) = catalog.parts_in(cat).first() {
                let mut small = Canvas::new(1.0);
                match &part.spec {
                    Spec::Cpu(s) => art::cpu(&mut small, s),
                    Spec::Motherboard(s) => art::motherboard(&mut small, s),
                    Spec::Memory(s) => art::memory(&mut small, s),
                    Spec::Gpu(s) => art::gpu(&mut small, s),
                    Spec::Storage(s) => art::storage(&mut small, s),
                    Spec::Cooler(s) => art::cooler(&mut small, s),
                    Spec::PowerSupply(s) => art::psu(&mut small, s),
                    Spec::Case(s) => art::case(&mut small, s),
                    Spec::Nic(s) => art::nic(&mut small, s),
                    Spec::NetworkSwitch(s) => art::switch_(&mut small, s),
                    Spec::Transceiver(s) => art::transceiver(&mut small, s),
                    Spec::Ups(s) => art::ups(&mut small, s),
                    Spec::LaptopModule(s) => art::module(&mut small, s),
                    Spec::Plain => art::plain(&mut small, cat, part),
                }
                // Blit the 480x360 glyph canvas up into the plate.
                let (sw, sh) = small.img.dimensions();
                let (dw, dh) = c.img.dimensions();
                for y in 0..dh {
                    for x in 0..dw {
                        let sx = (x * sw / dw).min(sw - 1);
                        let sy = (y * sh / dh).min(sh - 1);
                        let p = small.img.get_pixel(sx, sy);
                        if *p != BG {
                            c.img.put_pixel(x, y, *p);
                        }
                    }
                }
            }
            c.text(240.0, 300.0, 3.4, &cat.label().to_uppercase(), LINE);
        }
    }
    c
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let mut catalog_dir = PathBuf::from("catalog");
    let mut out_dir = PathBuf::from("crates/qudit-gui/assets");
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--catalog" => {
                if let Some(v) = iter.next() {
                    catalog_dir = PathBuf::from(v);
                }
            }
            "--out" => {
                if let Some(v) = iter.next() {
                    out_dir = PathBuf::from(v);
                }
            }
            other => {
                eprintln!("gen-part-images: unknown argument {other}");
                return ExitCode::from(2);
            }
        }
    }
    let catalog = match Catalog::load_dir(&catalog_dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("gen-part-images: catalog: {e}");
            return ExitCode::from(2);
        }
    };
    let parts_dir = out_dir.join("parts");
    let plates_dir = out_dir.join("categories");
    for dir in [&parts_dir, &plates_dir] {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("gen-part-images: mkdir {}: {e}", dir.display());
            return ExitCode::from(2);
        }
    }
    let mut count = 0usize;
    for part in catalog.all_parts() {
        let canvas = draw_part(part);
        if let Err(e) = canvas.save(&parts_dir.join(format!("{}.png", part.id))) {
            eprintln!("gen-part-images: {e}");
            return ExitCode::from(2);
        }
        if let Err(e) = save_thumb(&canvas, &parts_dir.join(format!("{}.thumb.png", part.id))) {
            eprintln!("gen-part-images: {e}");
            return ExitCode::from(2);
        }
        count += 1;
    }
    for laptop in catalog.all_laptops() {
        let mut canvas = Canvas::new(1.0);
        art::laptop(&mut canvas);
        tag(&mut canvas, &laptop.maker.to_uppercase());
        if let Err(e) = canvas.save(&parts_dir.join(format!("{}.png", laptop.id))) {
            eprintln!("gen-part-images: {e}");
            return ExitCode::from(2);
        }
        if let Err(e) = save_thumb(&canvas, &parts_dir.join(format!("{}.thumb.png", laptop.id))) {
            eprintln!("gen-part-images: {e}");
            return ExitCode::from(2);
        }
        count += 1;
    }
    for category in Category::ALL {
        let canvas = draw_plate(Some(category), &catalog);
        if let Err(e) = canvas.save(&plates_dir.join(format!("{}.png", category.slug()))) {
            eprintln!("gen-part-images: {e}");
            return ExitCode::from(2);
        }
        count += 1;
    }
    let canvas = draw_plate(None, &catalog);
    if let Err(e) = canvas.save(&plates_dir.join("laptops.png")) {
        eprintln!("gen-part-images: {e}");
        return ExitCode::from(2);
    }
    count += 1;
    println!(
        "gen-part-images: wrote {count} images under {}",
        out_dir.display()
    );
    ExitCode::SUCCESS
}

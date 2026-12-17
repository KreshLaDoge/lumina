#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod devtools;
mod parsers;
mod telemetry;
mod theme;

use std::sync::Arc;

use app::LuminaApp;
use eframe::egui;

/// Generates a crisp 32x32 RGBA icon featuring a blue-to-violet Gemini/Lumina star.
fn generate_app_icon() -> egui::IconData {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let center = (SIZE as f32 - 1.0) * 0.5;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            let dx = (x as f32 - center).abs();
            let dy = (y as f32 - center).abs();
            let dist = dx + dy;

            let box_dist = dx.max(dy);
            if box_dist <= 14.5 {
                let mut r = 13.0f32;
                let mut g = 19.0f32;
                let mut b = 36.0f32;
                let mut a = 255.0f32;

                if box_dist > 13.5 {
                    a *= (14.5 - box_dist).clamp(0.0, 1.0);
                }

                let star = (dx.powf(0.75) + dy.powf(0.75)).powf(1.0 / 0.75);
                if star <= 11.5 || dist <= 10.5 {
                    let t = ((x + y) as f32 / (2.0 * SIZE as f32)).clamp(0.0, 1.0);
                    r = 78.0 * (1.0 - t) + 139.0 * t;
                    g = 141.0 * (1.0 - t) + 92.0 * t;
                    b = 245.0 * (1.0 - t) + 246.0 * t;
                }

                rgba[idx] = r.round() as u8;
                rgba[idx + 1] = g.round() as u8;
                rgba[idx + 2] = b.round() as u8;
                rgba[idx + 3] = a.round() as u8;
            }
        }
    }

    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn main() -> eframe::Result<()> {
    let icon = Arc::new(generate_app_icon());

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Lumina")
            .with_inner_size([440.0, 760.0])
            .with_min_inner_size([380.0, 320.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "Lumina",
        native_options,
        Box::new(|cc| Ok(Box::new(LuminaApp::new(cc)))),
    )
}

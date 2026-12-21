mod audio;
mod config;
mod dsp;
mod hotkeys;
#[cfg(target_os = "linux")]
mod pulse;
mod state;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_app_id("voicerust")
            .with_title("VoiceRust — Real-Time Voice Changer")
            .with_inner_size([960.0, 720.0])
            .with_min_inner_size([740.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "VoiceRust",
        options,
        Box::new(|cc| Ok(Box::new(ui::VoiceChangerApp::new(cc)))),
    )
}

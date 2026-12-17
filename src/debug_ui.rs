use crate::note::{AIR_BIT, OCTAVE_BIT};
use crate::transport::{EspClient, LIVE_HEARTBEAT_INTERVAL, LiveSession};
use eframe::egui::{self, Color32, Event, Key, RichText, Stroke, Vec2, ViewportCommand};
use std::fmt;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const REPAINT_POLL_INTERVAL: Duration = Duration::from_millis(50);

const HOLE_KEYS: [(Key, &str); 6] = [
    (Key::A, "A"),
    (Key::S, "S"),
    (Key::D, "D"),
    (Key::J, "J"),
    (Key::K, "K"),
    (Key::L, "L"),
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AirState {
    #[default]
    Off,
    On,
}

impl AirState {
    pub fn toggle(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Off,
        }
    }
}

impl fmt::Display for AirState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str("OFF"),
            Self::On => f.write_str("ON"),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Octave {
    #[default]
    Low,
    High,
}

impl fmt::Display for Octave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Low => f.write_str("LOW"),
            Self::High => f.write_str("HIGH"),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardMaskState {
    pub holes: [bool; 6],
    pub air: AirState,
    pub octave: Octave,
}

impl KeyboardMaskState {
    pub fn to_mask(self) -> u8 {
        let mut mask = 0u8;
        for (bit, &closed) in self.holes.iter().enumerate() {
            if closed {
                mask |= 1 << bit;
            }
        }
        if self.air == AirState::On {
            mask |= AIR_BIT;
            if self.octave == Octave::High {
                mask |= OCTAVE_BIT;
            }
        }
        mask
    }
}

pub fn run_live_debug(addr: &str) -> Result<(), String> {
    let client = EspClient::from_addr_str(addr).map_err(|e| e.to_string())?;
    let target = client.addr();
    eprintln!("Connecting to ESP32 live debug mode at {target}...");
    let session = client.connect_live().map_err(|e| e.to_string())?;
    eprintln!("Connected (ACK). Focus the window and hold A/S/D/J/K/L.");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 260.0])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "Stark Bard — Live Debug",
        options,
        Box::new(move |_cc| Ok(Box::new(LiveDebugApp::new(target, session)))),
    )
    .map_err(|e| format!("failed to launch debug window: {e}"))
}

struct LiveDebugApp {
    target: SocketAddr,
    session: LiveSession,
    state: KeyboardMaskState,
    octave_locked: bool,
    last_sent_mask: u8,
    last_tx: Instant,
    error: Option<String>,
}

impl LiveDebugApp {
    fn new(target: SocketAddr, session: LiveSession) -> Self {
        Self {
            target,
            session,
            state: KeyboardMaskState::default(),
            octave_locked: false,
            last_sent_mask: 0x00,
            last_tx: Instant::now(),
            error: None,
        }
    }

    fn poll_keyboard(&mut self, ctx: &egui::Context) {
        let mut should_close = false;
        ctx.input(|input| {
            for event in &input.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } = event
                {
                    match key {
                        Key::Escape => should_close = true,
                        Key::Space => self.state.air = self.state.air.toggle(),
                        Key::O => self.octave_locked = !self.octave_locked,
                        _ => {}
                    }
                }
            }
            for (idx, &(key, _)) in HOLE_KEYS.iter().enumerate() {
                self.state.holes[idx] = input.key_down(key);
            }
            self.state.octave = if input.modifiers.shift || self.octave_locked {
                Octave::High
            } else {
                Octave::Low
            };
        });

        if should_close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn sync_with_esp(&mut self) {
        if self.error.is_some() {
            return;
        }

        let mask = self.state.to_mask();
        let changed = mask != self.last_sent_mask;
        let heartbeat_due = self.last_tx.elapsed() >= LIVE_HEARTBEAT_INTERVAL;

        if !changed && !heartbeat_due {
            return;
        }

        match self.session.send_mask(mask) {
            Ok(()) => {
                self.last_sent_mask = mask;
                self.last_tx = Instant::now();
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
    }

    fn render_holes(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (idx, &(_, label)) in HOLE_KEYS.iter().enumerate() {
                if idx == 3 {
                    ui.add_space(16.0);
                }
                draw_hole_indicator(ui, label, self.state.holes[idx]);
            }
        });
    }

    fn render_status(&self, ui: &mut egui::Ui) {
        let mask = self.state.to_mask();
        ui.label(
            RichText::new(format!("Mask: 0b{mask:08b}  (0x{mask:02X})"))
                .monospace()
                .size(16.0),
        );
        ui.horizontal(|ui| {
            ui.label(format!("Air [Space]: {}", self.state.air));
            ui.separator();
            ui.label(format!("Octave [Shift / O]: {}", self.state.octave));
        });
    }
}

impl eframe::App for LiveDebugApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_keyboard(ctx);
        self.sync_with_esp();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Stark Bard — Live ESP32 Debug");
            ui.label(format!("Connected: {}", self.target));
            ui.add_space(12.0);

            self.render_holes(ui);
            ui.add_space(12.0);
            self.render_status(ui);

            if let Some(err) = &self.error {
                ui.add_space(8.0);
                ui.colored_label(Color32::LIGHT_RED, format!("Connection error: {err}"));
            }

            ui.add_space(12.0);
            ui.small("Hold A S D  J K L to close holes | Space: toggle air | Shift/O: octave | Esc: quit");
        });

        ctx.request_repaint_after(REPAINT_POLL_INTERVAL);
    }
}

fn draw_hole_indicator(ui: &mut egui::Ui, label: &str, closed: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
    let painter = ui.painter();
    let fill = if closed {
        Color32::from_rgb(46, 160, 67)
    } else {
        Color32::from_gray(45)
    };
    let stroke = Stroke::new(2.0_f32, Color32::from_gray(180));
    painter.circle(rect.center(), 20.0, fill, stroke);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(16.0),
        Color32::WHITE,
    );
}

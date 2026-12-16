#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, pos2, vec2, Color32, Sense, Shape, Stroke};
use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::Event;
use sdl2::joystick::PowerLevel;
use sdl2::sys;
use sdl2::{EventPump, GameControllerSubsystem, JoystickSubsystem};
use std::time::{Duration, Instant};

// None = analog trigger (SDL reports triggers as axes)
const BUTTONS: [(Option<Button>, &str); 17] = [
    (Some(Button::A), "A / Cross"), (Some(Button::B), "B / Circle"),
    (Some(Button::X), "X / Square"), (Some(Button::Y), "Y / Triangle"),
    (Some(Button::LeftShoulder), "LB / L1"), (Some(Button::RightShoulder), "RB / R1"),
    (None, "LT / L2"), (None, "RT / R2"),
    (Some(Button::Back), "Share / View"), (Some(Button::Start), "Options / Menu"),
    (Some(Button::LeftStick), "L3"), (Some(Button::RightStick), "R3"),
    (Some(Button::DPadUp), "Up"), (Some(Button::DPadDown), "Down"),
    (Some(Button::DPadLeft), "Left"), (Some(Button::DPadRight), "Right"),
    (Some(Button::Guide), "PS / Home"),
];
const BINS: usize = 32;
const DRIFT_LIMIT: f32 = 0.10;

/// One row: axis id, name, bar filled from the center, value.
fn axis_row(ui: &mut egui::Ui, id: &str, name: &str, value: f32) {
    ui.horizontal(|ui| {
        ui.add_sized([24.0, 18.0], egui::Label::new(id));
        ui.add_sized([90.0, 18.0], egui::Label::new(name));
        let (rect, _) = ui.allocate_exact_size(vec2(240.0, 8.0), Sense::hover());
        let p = ui.painter();
        let c = rect.center();
        p.rect_filled(rect, 3.0, Color32::from_gray(128).gamma_multiply(0.3));
        let end = c.x + value * rect.width() / 2.0;
        let bar = egui::Rect::from_x_y_ranges(c.x.min(end)..=c.x.max(end), rect.y_range());
        p.rect_filled(bar, 0.0, Color32::LIGHT_BLUE);
        p.vline(c.x, rect.y_range().expand(3.0), Stroke::new(1.0_f32, Color32::GRAY));
        ui.monospace(format!("{value:+.4}"));
    });
}

// sdl2 0.37's sensor wrapper does not compile against newer SDL,
// so the gyroscope is read through the C API.
const GYRO: sys::SDL_SensorType = sys::SDL_SensorType::SDL_SENSOR_GYRO;

fn enable_gyro(id: u32) {
    unsafe {
        let c = sys::SDL_GameControllerFromInstanceID(id as i32);
        if !c.is_null() {
            sys::SDL_GameControllerSetSensorEnabled(c, GYRO, sys::SDL_bool::SDL_TRUE);
        }
    }
}

/// Angular speed in rad/s, or None without a gyroscope.
fn read_gyro(id: u32) -> Option<[f32; 3]> {
    let mut data = [0.0f32; 3];
    unsafe {
        let c = sys::SDL_GameControllerFromInstanceID(id as i32);
        if c.is_null() || sys::SDL_GameControllerHasSensor(c, GYRO) != sys::SDL_bool::SDL_TRUE {
            return None;
        }
        if sys::SDL_GameControllerGetSensorData(c, GYRO, data.as_mut_ptr(), 3) != 0 {
            return None;
        }
    }
    Some(data)
}

/// True for PS3, PS4 and PS5 controllers.
fn is_playstation(id: u32) -> bool {
    use sys::SDL_GameControllerType as Kind;
    unsafe {
        let c = sys::SDL_GameControllerFromInstanceID(id as i32);
        !c.is_null()
            && matches!(
                sys::SDL_GameControllerGetType(c),
                Kind::SDL_CONTROLLER_TYPE_PS3
                    | Kind::SDL_CONTROLLER_TYPE_PS4
                    | Kind::SDL_CONTROLLER_TYPE_PS5
            )
    }
}

/// Controller drawing: green = held, blue = already tested.
fn draw_pad(ui: &mut egui::Ui, values: &[f32; 17], pad: &Pad, ps: bool) {
    let pick = |xbox: &'static str, sony: &'static str| if ps { sony } else { xbox };
    let (area, _) = ui.allocate_exact_size(vec2(480.0, 290.0), Sense::hover());
    let p = ui.painter();
    let at = |x: f32, y: f32| area.min + vec2(x, y);
    let color = |i: usize| {
        if values[i] > 0.05 {
            Color32::from_rgb(30, 170, 60)
        } else if pad.tested[i] {
            Color32::from_rgb(40, 90, 160)
        } else {
            Color32::from_gray(75)
        }
    };
    let text = |pos: egui::Pos2, t: &str| {
        p.text(pos, egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(12.0), Color32::WHITE);
    };
    let key = |x: f32, y: f32, w: f32, h: f32, i: usize, t: &str| {
        let r = egui::Rect::from_center_size(at(x, y), vec2(w, h));
        p.rect_filled(r, 5.0, color(i));
        text(r.center(), t);
    };
    let round = |x: f32, y: f32, rad: f32, i: usize, t: &str| {
        p.circle_filled(at(x, y), rad, color(i));
        text(at(x, y), t);
    };

    // Body: two grips and the middle
    let body = Color32::from_gray(45);
    p.circle_filled(at(105.0, 200.0), 75.0, body);
    p.circle_filled(at(375.0, 200.0), 75.0, body);
    p.rect_filled(egui::Rect::from_min_max(at(55.0, 70.0), at(425.0, 220.0)), 55.0, body);

    key(115.0, 18.0, 70.0, 24.0, 6, pick("LT", "L2"));
    key(365.0, 18.0, 70.0, 24.0, 7, pick("RT", "R2"));
    key(115.0, 52.0, 90.0, 20.0, 4, pick("LB", "L1"));
    key(365.0, 52.0, 90.0, 20.0, 5, pick("RB", "R1"));

    // Face buttons
    round(375.0, 160.0, 14.0, 0, pick("A", ""));
    round(405.0, 130.0, 14.0, 1, pick("B", ""));
    round(345.0, 130.0, 14.0, 2, pick("X", ""));
    round(375.0, 100.0, 14.0, 3, pick("Y", ""));
    if ps {
        // Symbols are drawn as shapes so they don't depend on the font
        let line = Stroke::new(2.0_f32, Color32::WHITE);
        let c = at(375.0, 160.0); // cross
        p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], line);
        p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], line);
        p.circle_stroke(at(405.0, 130.0), 6.0, line);
        let c = at(345.0, 130.0); // square
        let corners = [vec2(-5.0, -5.0), vec2(5.0, -5.0), vec2(5.0, 5.0), vec2(-5.0, 5.0)];
        p.add(Shape::closed_line(corners.map(|v| c + v).to_vec(), line));
        let c = at(375.0, 100.0); // triangle
        let corners = [vec2(0.0, -7.0), vec2(6.0, 4.0), vec2(-6.0, 4.0)];
        p.add(Shape::closed_line(corners.map(|v| c + v).to_vec(), line));
    }

    // D-pad
    key(105.0, 106.0, 22.0, 24.0, 12, "U");
    key(105.0, 154.0, 22.0, 24.0, 13, "D");
    key(81.0, 130.0, 24.0, 22.0, 14, "L");
    key(129.0, 130.0, 24.0, 22.0, 15, "R");

    key(202.0, 105.0, 42.0, 18.0, 8, pick("View", "Share"));
    key(278.0, 105.0, 42.0, 18.0, 9, pick("Menu", "Options"));
    round(240.0, 140.0, 14.0, 16, pick("Xbox", "PS"));

    // Sticks move with their axes; press = L3 / R3
    for (x, stick, i, t) in [(185.0, &pad.left, 10, "L3"), (295.0, &pad.right, 11, "R3")] {
        p.circle_stroke(at(x, 195.0), 32.0, Stroke::new(2.0_f32, Color32::GRAY));
        round(x + stick.x * 14.0, 195.0 - stick.y * 14.0, 20.0, i, t);
    }
}

#[derive(Default)]
struct Stick {
    x: f32,
    y: f32,
    outer: [f32; BINS], // max radius reached per direction
    sum: f32,
    samples: u32,
    drift: Option<f32>,
}

impl Stick {
    fn feed(&mut self, x: f32, y: f32, measuring: bool) {
        self.x = x;
        self.y = y;
        let r = x.hypot(y);
        if r > 0.5 {
            let turn = y.atan2(x) / std::f32::consts::TAU + 0.5;
            let i = (turn * BINS as f32) as usize % BINS;
            self.outer[i] = self.outer[i].max(r);
        }
        if measuring {
            self.sum += r;
            self.samples += 1;
        }
    }

    /// Average distance from a perfect circle, once every direction was visited.
    fn circularity_error(&self) -> Option<f32> {
        if self.outer.iter().any(|&r| r == 0.0) {
            return None;
        }
        Some(self.outer.iter().map(|r| (1.0 - r).abs()).sum::<f32>() / BINS as f32 * 100.0)
    }

    fn ui(&self, ui: &mut egui::Ui, name: &str) {
        ui.vertical(|ui| {
            ui.strong(name);
            let (rect, _) = ui.allocate_exact_size(vec2(200.0, 200.0), Sense::hover());
            let p = ui.painter();
            let (c, rad) = (rect.center(), 85.0);
            let grid = Stroke::new(1.0_f32, Color32::GRAY);
            p.circle_stroke(c, rad, grid);
            p.circle_stroke(c, rad * DRIFT_LIMIT, grid);
            let trace: Vec<_> = (0..BINS)
                .filter(|&i| self.outer[i] > 0.0)
                .map(|i| {
                    let a = ((i as f32 + 0.5) / BINS as f32 - 0.5) * std::f32::consts::TAU;
                    pos2(c.x + a.cos() * self.outer[i] * rad, c.y - a.sin() * self.outer[i] * rad)
                })
                .collect();
            if trace.len() > 2 {
                p.add(Shape::closed_line(trace, Stroke::new(1.5_f32, Color32::LIGHT_BLUE)));
            }
            p.circle_filled(pos2(c.x + self.x * rad, c.y - self.y * rad), 6.0, Color32::GREEN);
            ui.monospace(format!("X {:+.3}  Y {:+.3}", self.x, self.y));
            match self.circularity_error() {
                Some(e) => ui.label(format!("Circularity error: {e:.1}%")),
                None => ui.label("Circularity: rotate at full tilt"),
            };
            match self.drift {
                Some(d) if d > DRIFT_LIMIT => ui.colored_label(Color32::RED, format!("Possible drift: {d:.3}")),
                Some(d) => ui.colored_label(Color32::GREEN, format!("Centers normally: {d:.3}")),
                None => ui.label("Drift: not tested"),
            };
        });
    }
}

#[derive(Default)]
struct Pad {
    tested: [bool; 17],
    left: Stick,
    right: Stick,
    peak: [f32; 2],
    touch: [Option<(f32, f32)>; 2],
    touch_used: bool,
    gyro: Option<[f32; 3]>,
    gyro_sum: f32,
    gyro_drift: Option<f32>,
    rate: String,
}

struct App {
    subsystem: GameControllerSubsystem,
    events: EventPump,
    joysticks: JoystickSubsystem,
    rate_start: Option<Instant>,
    controllers: Vec<GameController>,
    selected: Option<u32>,
    pad: Pad,
    drift_start: Option<Instant>,
    message: String,
}

impl App {
    /// Drop unplugged controllers and open new ones.
    fn refresh(&mut self) {
        for ev in self.events.poll_iter() {
            match ev {
                Event::ControllerTouchpadDown { which, finger, x, y, .. }
                | Event::ControllerTouchpadMotion { which, finger, x, y, .. }
                    if Some(which) == self.selected =>
                {
                    if let Some(t) = self.pad.touch.get_mut(finger as usize) {
                        *t = Some((x, y));
                        self.pad.touch_used = true;
                    }
                }
                Event::ControllerTouchpadUp { which, finger, .. } if Some(which) == self.selected => {
                    if let Some(t) = self.pad.touch.get_mut(finger as usize) {
                        *t = None;
                    }
                }
                _ => {}
            }
        }
        self.controllers.retain(|c| c.attached());
        for i in 0..self.subsystem.num_joysticks().unwrap_or(0) {
            if self.subsystem.is_game_controller(i) {
                if let Ok(c) = self.subsystem.open(i) {
                    // opening twice returns the same device, so skip duplicates
                    if !self.controllers.iter().any(|o| o.instance_id() == c.instance_id()) {
                        // fails harmlessly on pads without a gyroscope
                        enable_gyro(c.instance_id());
                        self.controllers.push(c);
                    }
                }
            }
        }
    }

    /// Connection type and battery of one controller.
    fn info(&self, id: u32) -> String {
        for i in 0..self.joysticks.num_joysticks().unwrap_or(0) {
            let Ok(j) = self.joysticks.open(i) else { continue };
            if j.instance_id() != id {
                continue;
            }
            // The first GUID byte is the bus type
            let guid = j.guid().string();
            let link = match guid.get(..2) {
                Some("03") => "USB / dongle",
                Some("05") => "Bluetooth",
                _ => "Unknown",
            };
            let battery = match j.power_level() {
                Ok(PowerLevel::Empty) => "empty",
                Ok(PowerLevel::Low) => "low",
                Ok(PowerLevel::Medium) => "medium",
                Ok(PowerLevel::Full) => "full",
                Ok(PowerLevel::Wired) => "wired power",
                _ => "unknown",
            };
            return format!("Connection: {link}   Battery: {battery}");
        }
        String::new()
    }

    /// Busy-polls for 2 s and uses the median gap between reports.
    fn measure_rate(&mut self, id: u32) {
        for _ in self.events.poll_iter() {}
        let start = Instant::now();
        let mut last: Option<Instant> = None;
        let mut gaps = Vec::new();
        while start.elapsed() < Duration::from_secs(2) {
            let mut moved = false;
            for ev in self.events.poll_iter() {
                if matches!(ev, Event::ControllerAxisMotion { which, .. } if which == id) {
                    moved = true;
                }
            }
            if moved {
                let now = Instant::now();
                if let Some(t) = last {
                    gaps.push((now - t).as_secs_f64());
                }
                last = Some(now);
            }
            std::thread::yield_now();
        }
        gaps.sort_by(f64::total_cmp);
        self.pad.rate = if gaps.len() < 20 {
            "Not enough data: keep rotating the stick".into()
        } else {
            let median = gaps[gaps.len() / 2];
            format!("Polling rate: about {:.0} Hz ({:.1} ms)", 1.0 / median, median * 1000.0)
        };
    }

    fn save_report(&self, id: u32) -> String {
        let pad = &self.pad;
        let name = self.controllers.iter().find(|c| c.instance_id() == id).map(|c| c.name());
        let missing: Vec<&str> = BUTTONS
            .iter()
            .zip(pad.tested)
            .filter(|(_, t)| !t)
            .map(|(b, _)| b.1)
            .collect();
        let mut r = format!("Gamepad test report\n\nController: {}\n{}\n", name.unwrap_or_default(), self.info(id));
        r += &format!("Buttons tested: {} / 17\nNot tested: {}\n", 17 - missing.len(), missing.join(", "));
        for (n, stick) in [("Left", &pad.left), ("Right", &pad.right)] {
            let drift = stick.drift.map_or("not tested".into(), |d| {
                format!("{d:.3} ({})", if d > DRIFT_LIMIT { "possible drift" } else { "ok" })
            });
            let circ = stick.circularity_error().map_or("not tested".into(), |e| format!("{e:.1}%"));
            r += &format!("{n} stick: drift {drift}, circularity error {circ}\n");
        }
        r += &format!("Trigger peaks: left {:.0}%, right {:.0}%\n", pad.peak[0] * 100.0, pad.peak[1] * 100.0);
        r += &format!("Touchpad: {}\n", if pad.touch_used { "touch detected" } else { "not tested" });
        let gyro = pad.gyro_drift.map_or("not tested".into(), |d| format!("{d:.2} deg/s at rest"));
        r += &format!("Gyroscope: {gyro}\n");
        r += if pad.rate.is_empty() { "Polling rate: not tested" } else { &pad.rate };

        let file = std::env::current_dir().unwrap_or_default().join("padtest-report.txt");
        match std::fs::write(&file, r) {
            Ok(()) => format!("Saved: {}", file.display()),
            Err(e) => format!("Could not save: {e}"),
        }
    }

    fn rumble(&mut self, id: u32, low: u16, high: u16) {
        if let Some(c) = self.controllers.iter_mut().find(|c| c.instance_id() == id) {
            self.message = match c.set_rumble(low, high, 600) {
                Ok(()) => String::new(),
                Err(e) => format!("Rumble failed: {e}"),
            };
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.refresh();
        let pads: Vec<(u32, String)> =
            self.controllers.iter().map(|c| (c.instance_id(), c.name())).collect();
        if !pads.iter().any(|(id, _)| Some(*id) == self.selected) {
            self.selected = pads.first().map(|p| p.0);
            self.pad = Pad::default();
            self.drift_start = None;
        }

        // Read the selected controller
        let measuring = self.drift_start.is_some();
        let mut values = [0.0f32; 17];
        if let Some(g) = self.controllers.iter().find(|c| Some(c.instance_id()) == self.selected) {
            let axis = |a: Axis| (g.axis(a) as f32 / 32767.0).clamp(-1.0, 1.0);
            for (i, (b, _)) in BUTTONS.iter().enumerate() {
                values[i] = match b {
                    Some(b) => g.button(*b) as u8 as f32,
                    None if i == 6 => axis(Axis::TriggerLeft),
                    None => axis(Axis::TriggerRight),
                };
                self.pad.tested[i] |= values[i] > 0.05;
            }
            if let Some(rad) = read_gyro(g.instance_id()) {
                let deg = rad.map(f32::to_degrees);
                self.pad.gyro = Some(deg);
                if measuring {
                    self.pad.gyro_sum += deg.iter().map(|v| v * v).sum::<f32>().sqrt();
                }
            }
            // SDL's Y axis points down
            self.pad.left.feed(axis(Axis::LeftX), -axis(Axis::LeftY), measuring);
            self.pad.right.feed(axis(Axis::RightX), -axis(Axis::RightY), measuring);
            self.pad.peak = [self.pad.peak[0].max(values[6]), self.pad.peak[1].max(values[7])];
        }
        if self.drift_start.is_some_and(|t| t.elapsed() >= Duration::from_secs(3)) {
            self.drift_start = None;
            if self.pad.gyro.is_some() {
                self.pad.gyro_drift = Some(self.pad.gyro_sum / self.pad.left.samples.max(1) as f32);
            }
            for s in [&mut self.pad.left, &mut self.pad.right] {
                s.drift = Some(s.sum / s.samples.max(1) as f32);
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Gamepad Tester");
                let Some(id) = self.selected else {
                    ui.label("Connect a controller (USB or Bluetooth) and press any button.");
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    for (pid, name) in &pads {
                        if ui.selectable_label(*pid == id, name).clicked() && *pid != id {
                            self.selected = Some(*pid);
                            self.pad = Pad::default();
                            self.drift_start = None;
                        }
                    }
                });
                ui.separator();
                let done = self.pad.tested.iter().filter(|&&t| t).count();
                ui.strong(format!("Buttons tested: {done} / 17"));
                draw_pad(ui, &values, &self.pad, is_playstation(id));
                ui.separator();
                ui.horizontal(|ui| {
                    self.pad.left.ui(ui, "Left stick");
                    self.pad.right.ui(ui, "Right stick");
                });
                if self.drift_start.is_some() {
                    ui.label("Measuring... do not touch the sticks");
                } else if ui.button("Test drift (3 s, hands off sticks)").clicked() {
                    for s in [&mut self.pad.left, &mut self.pad.right] {
                        (s.sum, s.samples, s.drift) = (0.0, 0, None);
                    }
                    (self.pad.gyro_sum, self.pad.gyro_drift) = (0.0, None);
                    self.drift_start = Some(Instant::now());
                }
                ui.separator();
                for (n, i) in [("LT", 0), ("RT", 1)] {
                    let v = values[6 + i];
                    ui.add(egui::ProgressBar::new(v).text(format!(
                        "{n}  {:.0}%  (peak {:.0}%)", v * 100.0, self.pad.peak[i] * 100.0)));
                }
                ui.separator();
                ui.strong("Raw data");
                // Y is flipped back to match the browser (down = positive)
                let (l, r) = (&self.pad.left, &self.pad.right);
                axis_row(ui, "A0", "Left stick X", l.x);
                axis_row(ui, "A1", "Left stick Y", -l.y);
                axis_row(ui, "A2", "Right stick X", r.x);
                axis_row(ui, "A3", "Right stick Y", -r.y);
                ui.separator();
                ui.label(self.info(id));
                if let Some(t) = self.rate_start {
                    ui.strong("Rotate the left stick continuously now...");
                    // wait 1 s so the message is on screen, then measure
                    if t.elapsed() >= Duration::from_secs(1) {
                        self.rate_start = None;
                        self.measure_rate(id);
                    }
                } else if ui.button("Measure polling rate (3 s)").clicked() {
                    self.rate_start = Some(Instant::now());
                }
                ui.label(&self.pad.rate);
                ui.separator();
                ui.strong("Touchpad");
                let (area, _) = ui.allocate_exact_size(vec2(300.0, 140.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(area, 8.0, Color32::from_gray(60));
                for t in self.pad.touch.iter().flatten() {
                    let pos = area.min + vec2(t.0 * area.width(), t.1 * area.height());
                    p.circle_filled(pos, 9.0, Color32::GREEN);
                }
                ui.strong("Gyroscope (deg/s)");
                match self.pad.gyro {
                    Some([x, y, z]) => ui.monospace(format!("X {x:+8.1}  Y {y:+8.1}  Z {z:+8.1}")),
                    None => ui.label("Not available on this controller"),
                };
                if let Some(d) = self.pad.gyro_drift {
                    ui.label(format!("At rest (from drift test): {d:.2} deg/s"));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Heavy motor").clicked() {
                        self.rumble(id, u16::MAX, 0);
                    }
                    if ui.button("Light motor").clicked() {
                        self.rumble(id, 0, u16::MAX);
                    }
                    if ui.button("Both").clicked() {
                        self.rumble(id, u16::MAX, u16::MAX);
                    }
                });
                ui.label(&self.message);
                if ui.button("Save test report").clicked() {
                    self.message = self.save_report(id);
                }
                if ui.button("Reset").clicked() {
                    self.pad = Pad::default();
                    self.message.clear();
                }
            });
        });
        ctx.request_repaint_after(Duration::from_millis(8));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Needed for rumble on PlayStation pads over Bluetooth
    sdl2::hint::set("SDL_JOYSTICK_HIDAPI_PS4_RUMBLE", "1");
    sdl2::hint::set("SDL_JOYSTICK_HIDAPI_PS5_RUMBLE", "1");
    sdl2::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    let sdl = sdl2::init()?;
    let app = App {
        subsystem: sdl.game_controller()?,
        events: sdl.event_pump()?,
        joysticks: sdl.joystick()?,
        rate_start: None,
        controllers: Vec::new(),
        selected: None,
        pad: Pad::default(),
        drift_start: None,
        message: String::new(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([520.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native("Gamepad Tester", options, Box::new(|_| Ok(Box::new(app))))?;
    Ok(())
}

use crate::accessibility::key_step;
use crate::deesser::{BandFilters, FilterMode, FLOOR_DB};
use crate::display::{self, Smoother};
use crate::presets::{current, KEPT, PRESETS};
use crate::update_check::{self, Notice, Updates};
use crate::user_presets::{Factory, PresetMenu};
use crate::{DeEsserParams, DeEsserPlugin, Filter, Mode, Shared};
use egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const GRAPH: Color32 = Color32::from_rgb(13, 17, 23);
const GRID: Color32 = Color32::from_rgb(38, 46, 57);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const ACCENT: Color32 = Color32::from_rgb(72, 176, 235);
/// The detection band and everything about the reduction.
const BAND: Color32 = Color32::from_rgb(255, 150, 60);
const METER: Color32 = Color32::from_rgb(90, 200, 120);

/// The spectrum's level scale, from 0 dBFS at the top down to this.
const SPECTRUM_FLOOR_DB: f32 = -90.0;
const SPECTRUM_SMOOTHING_OCTAVES: f32 = 1.0 / 12.0;
/// Tilt that makes pink noise, and most program material, look roughly flat.
const SPECTRUM_SLOPE: f32 = 3.0;
/// The cut curve's scale: this much reduction reaches halfway down the spectrum.
const CUT_RANGE_DB: f32 = 24.0;
/// The reduction history: how many columns, and how many a second.
const HISTORY_COLUMNS: usize = 600;
const HISTORY_PER_SECOND: f32 = 60.0;
/// The level meter's range and how fast the meters fall, in dB per second.
const LEVEL_FLOOR_DB: f32 = -60.0;
const METER_FALL_DB: f32 = 30.0;
const METERS_WIDTH: f32 = 150.0;
const HISTORY_HEIGHT: f32 = 130.0;

/// What the display remembers between frames.
struct State {
    smoother: Smoother,
    input: Vec<f32>,
    output: Vec<f32>,
    bin_hz: f32,
    generation: u64,
    /// One frequency per pixel column of the spectrum, and the levels there.
    freqs: Vec<f32>,
    input_curve: Vec<f32>,
    output_curve: Vec<f32>,

    /// Gain reduction in dB per column, oldest first.
    history: Vec<f32>,
    /// The most reduction since the last history column.
    pending: f32,
    /// History columns owed, as a fraction.
    owed: f32,

    reduction_db: f32,
    level_db: f32,
    max_reduction: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            smoother: Smoother::default(),
            input: Vec::new(),
            output: Vec::new(),
            bin_hz: 0.0,
            generation: 0,
            freqs: Vec::new(),
            input_curve: Vec::new(),
            output_curve: Vec::new(),
            history: vec![0.0; HISTORY_COLUMNS],
            pending: 0.0,
            owed: 0.0,
            reduction_db: 0.0,
            level_db: LEVEL_FLOOR_DB,
            max_reduction: 0.0,
        }
    }
}

impl State {
    /// Copies the latest spectra from the audio thread.
    fn take_frame(&mut self, shared: &Shared) {
        let Ok(frame) = shared.spectrum.lock() else {
            return;
        };
        if frame.generation == self.generation || frame.bins == 0 {
            return;
        }
        self.generation = frame.generation;
        self.input.clear();
        self.input.extend_from_slice(&frame.input[..frame.bins]);
        self.output.clear();
        self.output.extend_from_slice(&frame.output[..frame.bins]);
        self.bin_hz = frame.bin_hz;
    }

    /// Takes the meter readings since the last frame and scrolls the history.
    fn update_meters(&mut self, shared: &Shared, dt: f32) {
        let reduction = shared.reduction.swap(0.0, Ordering::Relaxed);
        let level = shared.level.swap(FLOOR_DB, Ordering::Relaxed).max(LEVEL_FLOOR_DB);
        self.reduction_db = reduction.max(self.reduction_db - METER_FALL_DB * dt);
        self.level_db = level.max(self.level_db - METER_FALL_DB * dt);
        self.max_reduction = self.max_reduction.max(reduction);

        self.pending = self.pending.max(reduction);
        self.owed += dt * HISTORY_PER_SECOND;
        let n = (self.owed.floor() as usize).min(HISTORY_COLUMNS);
        if n > 0 {
            self.owed -= n as f32;
            self.history.copy_within(n.., 0);
            let len = self.history.len();
            self.history[len - n..].fill(self.pending);
            self.pending = 0.0;
        }
    }
}

/// The window's size when it first opens.
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1060.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(900.0, 520.0);

pub type Editor = EguiEditor<DeEsserEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<DeEsserParams>,
    shared: Arc<Shared>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        DeEsserEditor {
            presets: PresetMenu::new(DeEsserPlugin::NAME, DeEsserPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            state: State::default(),
            updates: Updates::new(),
        },
    )
}

pub struct DeEsserEditor {
    params: Arc<DeEsserParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    state: State,
    presets: PresetMenu,
    updates: Updates,
}

impl NiceEguiApp for DeEsserEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0016).
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state, presets) = (&*self.params, &*self.shared, &mut self.state, &mut self.presets);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        let updates = &mut self.updates;

        // The display moves all the time, so draw every frame.
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.take_frame(shared);
        state.update_meters(shared, dt);

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, setter, params, state, presets, advanced);
                    ui.add_space(6.0);
                    knobs(ui, setter, params, advanced);
                    ui.add_space(8.0);

                    let full = ui.available_rect_before_wrap();
                    let meters_rect = Rect::from_min_max(Pos2::new(full.right() - METERS_WIDTH, full.top()), full.max);
                    let left = Rect::from_min_max(full.min, Pos2::new(meters_rect.left() - 10.0, full.bottom()));
                    let history_rect = Rect::from_min_max(Pos2::new(left.left(), left.bottom() - HISTORY_HEIGHT), left.max);
                    let spectrum_rect =
                        Rect::from_min_max(left.min, Pos2::new(left.right(), history_rect.top() - 8.0));
                    ui.allocate_rect(full, Sense::hover());

                    spectrum(ui, spectrum_rect, setter, params, shared, state);
                    history(ui, history_rect, params, state);
                    // In the history's corner, where it stays on screen at every size.
                    let corner = Rect::from_min_size(history_rect.min + Vec2::new(160.0, 9.0), Vec2::new(110.0, 20.0));
                    update_menu(&mut ui.new_child(egui::UiBuilder::new().max_rect(corner)), updates);
                    meters(ui, meters_rect, shared, state);
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &DeEsserParams,
    state: &mut State,
    presets: &mut PresetMenu,
    advanced: bool,
) {
    // Two rows: with every advanced control, one is wider than the window. Both views use two, so
    // the spectrum doesn't move when switching.
    ui.horizontal(|ui| {
        ui.label(RichText::new("OPEN DE-ESSER").size(17.0).strong().color(Color32::from_gray(225)));
        ui.add_space(8.0);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: mode, filter, Q, ratio, attack, release and stereo link"),
        ] {
            if ui.add_sized([64.0, 20.0], egui::Button::selectable(advanced == value, text)).on_hover_text(hover).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(6.0);

        if advanced {
            let mode = params.mode.value();
            for (option, tip) in [
                (Mode::Split, "Turns down only the sibilant band and leaves the rest alone"),
                (Mode::Wide, "Turns down the whole signal while sibilance is over the threshold"),
            ] {
                if ui.selectable_label(mode == option, Mode::variants()[option.to_index()]).on_hover_text(tip).clicked() {
                    set(setter, &params.mode, option);
                }
            }
            ui.separator();
            let filter = params.filter.value();
            for (option, tip) in [
                (Filter::Band, "Listens to a band around the frequency, as wide as the Q"),
                (Filter::HighPass, "Listens to everything above the frequency"),
            ] {
                if ui.selectable_label(filter == option, Filter::variants()[option.to_index()]).on_hover_text(tip).clicked() {
                    set(setter, &params.filter, option);
                }
            }
            ui.separator();
        }
        let relative = params.relative.value();
        if ui
            .selectable_label(relative, "Relative")
            .on_hover_text(
                "The threshold follows the overall level, so the same setting works on loud and \
                 quiet passages",
            )
            .clicked()
        {
            set(setter, &params.relative, !relative);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let listen = params.listen.value();
            let text = RichText::new("🎧 Listen").color(if listen { BAND } else { Color32::from_gray(210) });
            if ui
                .selectable_label(listen, text)
                .on_hover_text("Plays what the detector hears, to find the sibilance")
                .clicked()
            {
                set(setter, &params.listen, !listen);
            }
            if ui.button("⟲ Reset").on_hover_text("Clears the history and the most reduction").clicked() {
                state.history.fill(0.0);
                state.max_reduction = 0.0;
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("PRESET").color(LABEL));
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
    });
}

/// The update menu (ADR 0016), in the history's top left corner: the notice when a newer release is out, and the opt-in
/// setting. The text says exactly what is sent. Nothing is downloaded or installed.
fn update_menu(ui: &mut egui::Ui, updates: &mut Updates) {
    let notice: Option<Notice> = updates.visible();
    // A new release colours the menu's text, and the words change, so it isn't colour alone.
    let label = match &notice {
        Some(_) => RichText::new("New version").color(BAND).strong(),
        None => RichText::new("Updates"),
    };
    egui::ComboBox::from_id_salt("update-menu").width(96.0).selected_text(label).show_ui(ui, |ui| {
        ui.set_min_width(240.0);
        if let Some(n) = &notice {
            ui.label(format!("{} is out.", n.tag));
            if ui.button("Open release page").clicked() {
                update_check::open_release_page(&n.url);
            }
            if ui.button("Skip this version").clicked() {
                updates.skip(&n.tag);
            }
            if ui.button("Dismiss").clicked() {
                updates.dismiss();
            }
            ui.separator();
        }
        let mut on = updates.state.enabled;
        if ui.checkbox(&mut on, "Check for updates").changed() {
            updates.set_enabled(on);
        }
        let note = "Off by default. When on, at most once a day, it asks GitHub for the latest release. Sent: your IP address and this plugin's version. Nothing is downloaded or installed.";
        ui.add(egui::Label::new(RichText::new(note).small()).wrap());
    });
}

/// A ring round the control that has keyboard focus (ADR 0019).
fn focus_ring(painter: &egui::Painter, centre: Pos2, radius: f32) {
    painter.circle_stroke(centre, radius + 2.0, Stroke::new(2.0_f32, Color32::WHITE));
}

/// The knob row. Both views keep it at the same height, so the spectrum doesn't move when
/// switching; the simple view uses the room its hidden knobs leave for the hidden-settings note.
fn knobs(ui: &mut egui::Ui, setter: &ParamSetter, params: &DeEsserParams, advanced: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, PANEL);
    let band = params.filter.value() == Filter::Band;
    let threshold = if params.relative.value() { &params.relative_threshold } else { &params.threshold };
    let knobs: Vec<(&FloatParam, &str, bool)> = if advanced {
        vec![
            (&params.freq, "FREQ", true),
            (&params.q, "Q", band),
            (threshold, "THRESH", true),
            (&params.ratio, "RATIO", true),
            (&params.depth, "DEPTH", true),
            (&params.attack, "ATTACK", true),
            (&params.release, "RELEASE", true),
            (&params.link, "LINK", true),
        ]
    } else {
        vec![(&params.freq, "FREQ", true), (threshold, "THRESH", true), (&params.depth, "DEPTH", true)]
    };
    // The same cell width in both views, so the simple view's knobs sit where they were.
    let cell = rect.width() / 8.0;
    if !advanced {
        hidden_note(ui, Rect::from_min_max(Pos2::new(rect.left() + cell * 3.0 + 8.0, rect.top()), rect.max), params);
    }
    for (i, &(param, label, enabled)) in knobs.iter().enumerate() {
        let area = Rect::from_min_size(
            Pos2::new(rect.left() + cell * i as f32 + 8.0, rect.top() + 7.0),
            Vec2::new(cell - 12.0, 48.0),
        );
        knob(ui, setter, param, label, area, enabled);
    }
}

/// In the simple view, says which hidden controls are away from their defaults and still
/// shaping the sound. Clicking it opens the advanced view.
fn hidden_note(ui: &mut egui::Ui, rect: Rect, params: &DeEsserParams) {
    let hidden = params.hidden_changes();
    let (text, color) = if hidden.is_empty() {
        ("Mode, filter, Q, ratio, attack, release and stereo link are in Advanced".to_owned(), LABEL)
    } else {
        (format!("Also set in Advanced: {}", hidden.join(", ")), BAND)
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 0.0))).layout(
        egui::Layout::left_to_right(egui::Align::Center),
    ));
    let label = egui::Label::new(RichText::new(text).size(12.0).color(color)).truncate().sense(Sense::click());
    let hover = if hidden.is_empty() {
        "Click to show every control"
    } else {
        "These controls are hidden here but still shape the sound. Click to show them"
    };
    if child.add(label).on_hover_text(hover).clicked() {
        params.advanced_view.store(true, Ordering::Relaxed);
    }
}

/// A knob with its name and value beside it. Drag up and down to turn it (hold Shift for fine
/// steps), double-click to reset it.
fn knob(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, area: Rect, enabled: bool) {
    let knob_rect = Rect::from_min_size(area.min, Vec2::splat(area.height()));
    let id = ui.scope_id().with(label);
    let response = ui.interact(knob_rect, id, if enabled { Sense::click_and_drag() } else { Sense::hover() });

    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        let start = param.unmodulated_normalized_value();
        ui.data_mut(|d| d.insert_temp(id, start));
    } else if response.dragged() {
        // Accumulate the drag separately, since the parameter rounds to its step size.
        let fine = ui.input(|i| i.modifiers.shift);
        let delta = -response.drag_delta().y / if fine { 1000.0 } else { 200.0 };
        let normalized = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(id, param.unmodulated_normalized_value());
            *value = (*value + delta).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, enabled, format!("{label}: {param}")));
    // With focus, the arrow keys and Page Up and Down turn the knob (ADR 0019).
    if enabled && response.has_focus() {
        let step = key_step(ui);
        if step != 0.0 {
            // The parameters round to their step size, so move at least one step.
            let now = param.unmodulated_normalized_value();
            let mut next = param.preview_plain((now + step).clamp(0.0, 1.0));
            let plain = param.unmodulated_plain_value();
            if next == plain {
                next = if step > 0.0 { param.next_step(plain, false) } else { param.previous_step(plain, false) };
            }
            set(setter, param, next);
        }
    }

    let painter = ui.painter();
    let dim = if enabled { 1.0 } else { 0.35 };
    let center = knob_rect.center();
    let radius = knob_rect.width() / 2.0 - 3.0;
    let (start, sweep) = (0.75 * std::f32::consts::PI, 1.5 * std::f32::consts::PI);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=32)
            .map(|i| {
                let a = start + sweep * (from + (to - from) * i as f32 / 32.0);
                center + Vec2::angled(a) * radius
            })
            .collect()
    };
    let value = param.unmodulated_normalized_value();
    painter.add(Shape::line(arc(0.0, 1.0), Stroke::new(4.0_f32, GRID)));
    painter.add(Shape::line(arc(0.0, value), Stroke::new(4.0_f32, ACCENT.gamma_multiply(dim))));
    let hovered = enabled && (response.hovered() || response.dragged());
    painter.circle_filled(center, radius - 6.0, Color32::from_gray(if hovered { 70 } else { 55 }));
    let angle = start + sweep * value;
    painter.line_segment(
        [center + Vec2::angled(angle) * (radius - 16.0), center + Vec2::angled(angle) * (radius - 7.0)],
        Stroke::new(3.0_f32, Color32::WHITE.gamma_multiply(dim)),
    );

    if response.has_focus() {
        focus_ring(painter, center, radius);
    }

    let text_x = knob_rect.right() + 8.0;
    painter.text(
        Pos2::new(text_x, area.center().y - 2.0),
        Align2::LEFT_BOTTOM,
        label,
        FontId::proportional(14.0),
        Color32::from_gray(225).gamma_multiply(dim),
    );
    painter.text(
        Pos2::new(text_x, area.center().y + 2.0),
        Align2::LEFT_TOP,
        param.to_string(),
        FontId::proportional(13.0),
        LABEL.gamma_multiply(dim),
    );
}

fn x_of(rect: Rect, freq: f32) -> f32 {
    rect.left() + display::position_of(freq) * rect.width()
}

fn y_of(rect: Rect, db: f32, floor: f32) -> f32 {
    rect.top() + (db / floor).clamp(0.0, 1.0) * rect.height()
}

fn hz_text(freq: f32) -> String {
    if freq >= 1000.0 {
        format!("{}k", freq / 1000.0)
    } else {
        format!("{freq}")
    }
}

/// Gridlines at 1, 2, 3 … 9 times each power of ten, labelled at 1, 2 and 5.
fn frequency_grid(painter: &egui::Painter, plot: Rect, labels: Rect) {
    for decade in [10.0, 100.0, 1000.0, 10_000.0] {
        for m in 1..10 {
            let freq = decade * m as f32;
            if !(display::MIN_HZ..=display::MAX_HZ).contains(&freq) {
                continue;
            }
            let x = x_of(plot, freq);
            let major = m == 1;
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0_f32, if major { GRID.gamma_multiply(1.6) } else { GRID }),
            );
            if matches!(m, 1 | 2 | 5) {
                painter.text(
                    Pos2::new(x, labels.bottom() - 2.0),
                    Align2::CENTER_BOTTOM,
                    hz_text(freq),
                    FontId::proportional(12.0),
                    LABEL,
                );
            }
        }
    }
}

/// The input spectrum, the output over it, the detection band, and the cut being made now.
/// Drag the band sideways to move it; scroll over the graph to change the Q.
fn spectrum(
    ui: &mut egui::Ui,
    rect: Rect,
    setter: &ParamSetter,
    params: &DeEsserParams,
    shared: &Shared,
    state: &mut State,
) {
    let plot = Rect::from_min_max(rect.min + Vec2::new(48.0, 8.0), rect.max - Vec2::new(8.0, 22.0));
    let response = ui.interact(plot, ui.scope_id().with("band"), Sense::click_and_drag());
    if response.drag_started() {
        setter.begin_set_parameter(&params.freq);
    }
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let freq = display::freq_at((pos.x - plot.left()) / plot.width());
            if response.clicked() {
                set(setter, &params.freq, freq);
            } else {
                setter.set_parameter(&params.freq, freq);
            }
        }
    }
    if response.drag_stopped() {
        setter.end_set_parameter(&params.freq);
    }
    let filter = params.filter.value();
    if response.hovered() && filter == Filter::Band {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let normalized = (params.q.unmodulated_normalized_value() + scroll / 600.0).clamp(0.0, 1.0);
            set(setter, &params.q, params.q.preview_plain(normalized));
        }
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    painter.rect_filled(plot, 0.0, GRAPH);
    let floor = SPECTRUM_FLOOR_DB;
    let mut db = 0;
    while db as f32 >= floor {
        let y = y_of(plot, db as f32, floor);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0_f32, GRID));
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{db} dB"),
            FontId::proportional(12.0),
            LABEL,
        );
        db -= 15;
    }
    frequency_grid(&painter, plot, rect);

    // One point per pixel column.
    let columns = plot.width().max(2.0) as usize;
    if state.freqs.len() != columns {
        state.freqs = (0..columns).map(|i| display::freq_at(i as f32 / (columns - 1) as f32)).collect();
    }
    let x_at = |i: usize| plot.left() + i as f32 / (columns - 1) as f32 * plot.width();

    // The detection band, shaded by the detector's filter gain.
    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
    let mode = match filter {
        Filter::Band => FilterMode::Band,
        Filter::HighPass => FilterMode::HighPass,
    };
    let freq = params.freq.value();
    let filters = BandFilters::new(mode, freq, params.q.value(), sample_rate);
    let mut mesh = Mesh::default();
    for (i, &f) in state.freqs.iter().enumerate() {
        let alpha = if f < sample_rate / 2.0 { filters.detect_gain(f, sample_rate).clamp(0.0, 1.0) } else { 0.0 };
        let color = BAND.gamma_multiply(0.22 * alpha);
        mesh.colored_vertex(Pos2::new(x_at(i), plot.top()), color);
        mesh.colored_vertex(Pos2::new(x_at(i), plot.bottom()), color);
    }
    for i in 0..columns as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));

    // The spectra.
    if state.input.is_empty() {
        painter.text(plot.center(), Align2::CENTER_CENTER, "Waiting for audio", FontId::proportional(18.0), LABEL);
    } else {
        state.smoother.curve(
            &state.input,
            state.bin_hz,
            &state.freqs,
            SPECTRUM_SMOOTHING_OCTAVES,
            SPECTRUM_SLOPE,
            &mut state.input_curve,
        );
        state.smoother.curve(
            &state.output,
            state.bin_hz,
            &state.freqs,
            SPECTRUM_SMOOTHING_OCTAVES,
            SPECTRUM_SLOPE,
            &mut state.output_curve,
        );
        let points = |curve: &[f32]| -> Vec<Pos2> {
            curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), y_of(plot, db, floor))).collect()
        };
        let input = points(&state.input_curve);
        let mut mesh = Mesh::default();
        let top = ACCENT.gamma_multiply(0.45);
        let bottom = ACCENT.gamma_multiply(0.08);
        for p in &input {
            mesh.colored_vertex(*p, top);
            mesh.colored_vertex(Pos2::new(p.x, plot.bottom()), bottom);
        }
        for i in 0..input.len() as u32 - 1 {
            let (a, b) = (2 * i, 2 * i + 2);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(input, Stroke::new(1.2_f32, ACCENT.gamma_multiply(0.7))));
        painter.add(Shape::line(points(&state.output_curve), Stroke::new(1.6_f32, Color32::from_gray(235))));
    }

    // The cut being made now, hanging from the top of the graph on its own scale: 0 dB at the
    // top down to -CUT_RANGE_DB halfway.
    let gain = 10f32.powf(-state.reduction_db / 20.0);
    let cut_top = plot.top() + 2.0;
    let cut: Vec<Pos2> = state
        .freqs
        .iter()
        .enumerate()
        .map(|(i, &f)| {
            let g = match params.mode.value() {
                Mode::Split if f < sample_rate / 2.0 => filters.split_gain(f, sample_rate, gain),
                Mode::Split => 1.0,
                Mode::Wide => gain,
            };
            let db = 20.0 * g.max(1e-6).log10();
            Pos2::new(x_at(i), cut_top + (-db / CUT_RANGE_DB).clamp(0.0, 1.0) * plot.height() / 2.0)
        })
        .collect();
    for db in [6.0, 12.0, 18.0, 24.0] {
        let y = cut_top + db / CUT_RANGE_DB * plot.height() / 2.0;
        painter.text(Pos2::new(plot.right() - 4.0, y), Align2::RIGHT_CENTER, format!("-{db:.0}"), FontId::proportional(10.0), BAND.gamma_multiply(0.6));
    }
    painter.add(Shape::line(cut, Stroke::new(2.0_f32, BAND)));

    // The handle on the band's frequency.
    let x = x_of(plot, freq);
    painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0_f32, BAND.gamma_multiply(0.7)));
    let label = params.freq.to_string();
    let galley = painter.layout_no_wrap(label, FontId::proportional(13.0), Color32::BLACK);
    let tag = Align2::CENTER_BOTTOM.anchor_size(Pos2::new(x, plot.bottom() - 4.0), galley.size() + Vec2::new(10.0, 4.0));
    let tag = tag.translate(Vec2::new((plot.left() + 4.0 - tag.left()).max(0.0) + (plot.right() - 4.0 - tag.right()).min(0.0), 0.0));
    painter.rect_filled(tag, 4.0, BAND);
    painter.galley(tag.min + Vec2::new(5.0, 2.0), galley, Color32::BLACK);

    // Legend.
    let legend = [("Input", ACCENT), ("Output", Color32::from_gray(235)), ("Cut", BAND)];
    let mut lx = plot.right() - 8.0;
    for (name, color) in legend.iter().rev() {
        let r = painter.text(Pos2::new(lx, plot.top() + 6.0), Align2::RIGHT_TOP, *name, FontId::proportional(12.0), LABEL);
        painter.line_segment(
            [Pos2::new(r.left() - 18.0, r.center().y), Pos2::new(r.left() - 4.0, r.center().y)],
            Stroke::new(2.0_f32, *color),
        );
        lx = r.left() - 30.0;
    }
}

/// The gain reduction over the last ten seconds, newest on the right.
fn history(ui: &mut egui::Ui, rect: Rect, params: &DeEsserParams, state: &State) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    let plot = Rect::from_min_max(rect.min + Vec2::new(48.0, 8.0), rect.max - Vec2::new(8.0, 20.0));
    painter.rect_filled(plot, 0.0, GRAPH);
    // The scale fits the depth, in steps of 6 dB.
    let range = (params.depth.value() / 6.0).ceil().max(1.0) * 6.0;
    let step = if range > 12.0 { 6 } else { 3 };
    let mut db = 0;
    while db as f32 <= range {
        let y = plot.top() + db as f32 / range * plot.height();
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0_f32, GRID));
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            if db == 0 { "0 dB".to_owned() } else { format!("-{db}") },
            FontId::proportional(11.0),
            LABEL,
        );
        db += step;
    }
    let seconds = HISTORY_COLUMNS as f32 / HISTORY_PER_SECOND;
    for s in 0..=seconds as usize {
        let x = plot.right() - s as f32 / seconds * plot.width();
        painter.line_segment([Pos2::new(x, plot.bottom()), Pos2::new(x, plot.bottom() + 4.0)], Stroke::new(1.0_f32, LABEL));
        if s % 2 == 0 {
            let text = if s == 0 { "now".to_owned() } else { format!("-{s}s") };
            let anchor = if s == 0 { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
            painter.text(Pos2::new(x, plot.bottom() + 4.0), anchor, text, FontId::proportional(11.0), LABEL);
        }
    }

    let n = state.history.len();
    let x_at = |i: usize| plot.left() + i as f32 / (n - 1) as f32 * plot.width();
    let y_at = |db: f32| plot.top() + (db / range).clamp(0.0, 1.0) * plot.height();
    let mut mesh = Mesh::default();
    for (i, &db) in state.history.iter().enumerate() {
        mesh.colored_vertex(Pos2::new(x_at(i), plot.top()), BAND.gamma_multiply(0.15));
        mesh.colored_vertex(Pos2::new(x_at(i), y_at(db)), BAND.gamma_multiply(0.55));
    }
    for i in 0..n as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));
    let line: Vec<Pos2> = state.history.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), y_at(db))).collect();
    painter.add(Shape::line(line, Stroke::new(1.5_f32, BAND)));
    painter.text(plot.left_top() + Vec2::new(8.0, 4.0), Align2::LEFT_TOP, "Gain reduction", FontId::proportional(12.0), LABEL);
}

/// The detection level against the threshold, and the gain reduction.
fn meters(ui: &mut egui::Ui, rect: Rect, shared: &Shared, state: &mut State) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    let inner = rect.shrink(10.0);
    let top = inner.top() + 24.0;
    let bottom = inner.bottom() - 30.0;
    let half = inner.width() / 2.0;

    // Detection level, with the threshold in force.
    let level_bar = Rect::from_min_max(Pos2::new(inner.left() + 28.0, top), Pos2::new(inner.left() + half - 6.0, bottom));
    painter.text(Pos2::new(level_bar.center().x, inner.top()), Align2::CENTER_TOP, "Level", FontId::proportional(14.0), Color32::from_gray(220));
    let y_level = |db: f32| top + (db / LEVEL_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);
    for db in (0..=60).step_by(10) {
        let label = if db == 0 { "0".to_owned() } else { format!("-{db}") };
        let db = -(db as f32);
        painter.text(
            Pos2::new(level_bar.left() - 5.0, y_level(db)),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(11.0),
            LABEL,
        );
    }
    painter.rect_filled(level_bar, 2.0, GRAPH);
    let threshold = shared.threshold.load(Ordering::Relaxed);
    let over = state.level_db > threshold;
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(level_bar.left(), y_level(state.level_db)), level_bar.max),
        2.0,
        if over { BAND } else { METER },
    );
    let yt = y_level(threshold);
    painter.line_segment(
        [Pos2::new(level_bar.left() - 3.0, yt), Pos2::new(level_bar.right() + 3.0, yt)],
        Stroke::new(2.0_f32, Color32::WHITE),
    );
    painter.text(
        Pos2::new(level_bar.center().x, inner.bottom() - 12.0),
        Align2::CENTER_CENTER,
        format!("{threshold:.1}"),
        FontId::monospace(13.0),
        Color32::from_gray(220),
    );

    // Gain reduction, growing down from the top.
    let gr_bar = Rect::from_min_max(Pos2::new(inner.left() + half + 18.0, top), Pos2::new(inner.right() - 4.0, bottom));
    painter.text(Pos2::new(gr_bar.center().x, inner.top()), Align2::CENTER_TOP, "GR", FontId::proportional(14.0), Color32::from_gray(220));
    let gr_range = 24.0;
    let y_gr = |db: f32| top + (db / gr_range).clamp(0.0, 1.0) * (bottom - top);
    for db in (0..=24).step_by(6) {
        painter.text(
            Pos2::new(gr_bar.left() - 5.0, y_gr(db as f32)),
            Align2::RIGHT_CENTER,
            format!("{db}"),
            FontId::proportional(11.0),
            LABEL,
        );
    }
    painter.rect_filled(gr_bar, 2.0, GRAPH);
    painter.rect_filled(Rect::from_min_max(gr_bar.min, Pos2::new(gr_bar.right(), y_gr(state.reduction_db))), 2.0, BAND);
    let max_rect = Rect::from_center_size(Pos2::new(gr_bar.center().x, inner.bottom() - 12.0), Vec2::new(60.0, 20.0));
    let response = ui.interact(max_rect, ui.scope_id().with("max"), Sense::click());
    painter.text(
        max_rect.center(),
        Align2::CENTER_CENTER,
        format!("-{:.1}", state.max_reduction),
        FontId::monospace(13.0),
        Color32::from_gray(220),
    );
    if response.on_hover_text("Most reduction so far. Click to reset.").clicked() {
        state.max_reduction = 0.0;
    }
}

#[cfg(test)]
mod tests {
    //! The palette's contrast (ADR 0019), checked on the real constants.

    use super::*;
    use crate::accessibility::contrast;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    #[test]
    fn text_passes_aa_on_every_background() {
        for bg in [BACKGROUND, PANEL, GRAPH] {
            for fg in [LABEL, BAND, ACCENT] {
                let ratio = contrast(rgb(fg), rgb(bg));
                assert!(ratio >= 4.5, "{fg:?} on {bg:?} is {ratio:.2}");
            }
        }
    }

    #[test]
    fn the_frequency_tag_and_the_marks_pass() {
        assert!(contrast([0, 0, 0], rgb(BAND)) >= 4.5);
        for bg in [PANEL, GRAPH] {
            assert!(contrast(rgb(METER), rgb(bg)) >= 3.0);
        }
    }
}

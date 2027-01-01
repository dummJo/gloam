// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Companion window for player-written notes, checklist and links.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::Error;
use crate::book::{Book, NOTES_MAX};
use crate::text;

/// Smallest zoom factor allowed in the companion window.
pub const ZOOM_MIN: f32 = 0.7;

/// Largest zoom factor allowed in the companion window.
pub const ZOOM_MAX: f32 = 2.0;

const SIZE: [f32; 2] = [520.0, 640.0];
const SMALLEST: [f32; 2] = [380.0, 300.0];

/// State and editing logic for the companion window.
#[derive(Debug, Clone)]
pub struct App {
    /// Current in-memory companion book.
    pub book: Book,
    /// Latest status or validation message for the player.
    pub status: String,
    /// Draft text for a new checklist item.
    pub new_item: String,
    /// Draft title for a new reference link.
    pub new_title: String,
    /// Draft URL for a new reference link.
    pub new_link: String,
    /// Current zoom factor.
    pub zoom: f32,
    applied_zoom: Option<u32>,
    on_top: bool,
    preview: Option<(PathBuf, PreviewResult)>,
    preview_only: bool,
    preview_at: Instant,
    path: PathBuf,
    saved: Book,
    section: Section,
    close_state: CloseState,
    focus_close: bool,
}

type PreviewResult = Arc<Mutex<Option<Result<(), String>>>>;

/// Companion tab, also used for synthetic design previews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Preparation checklist.
    Prepare,
    /// Local notes.
    Notes,
    /// Editable checklist.
    Checklist,
    /// Saved reference links.
    References,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseState {
    Active,
    Confirm,
    Closing,
}
use crate::text::{PREP_STEPS, REFLECTION};

fn with_prep_checklist(book: &Book) -> Result<Book, crate::Problem> {
    let mut draft = book.clone();
    for step in PREP_STEPS {
        if !draft.checklist.iter().any(|item| item.text == step) {
            draft.add_item(step)?;
        }
    }
    Ok(draft)
}

enum ListAction {
    Toggle(usize),
    Move(usize, bool),
    Remove(usize),
}

impl App {
    /// Create window state from a loaded `book` and its file `path`.
    #[must_use]
    pub fn new(book: Book, path: PathBuf) -> Self {
        let saved = book.clone();
        Self {
            book,
            status: String::new(),
            new_item: String::new(),
            new_title: String::new(),
            new_link: String::new(),
            zoom: 1.0,
            applied_zoom: None,
            on_top: true,
            preview: None,
            preview_only: false,
            preview_at: Instant::now(),
            path,
            saved,
            section: Section::Prepare,
            close_state: CloseState::Active,
            focus_close: false,
        }
    }

    /// Whether [`Self::book`] differs from what was last loaded or saved.
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.book != self.saved || self.draft_pending()
    }

    fn draft_pending(&self) -> bool {
        [&self.new_item, &self.new_title, &self.new_link]
            .iter()
            .any(|text| !text.trim().is_empty())
    }

    /// Save [`Self::book`] to disk and update [`Self::status`].
    pub fn save(&mut self) {
        if self.preview_only {
            return;
        }
        if self.draft_pending() {
            text::DRAFT_PENDING.clone_into(&mut self.status);
            return;
        }
        match self.book.save_if_unchanged(&self.path, &self.saved) {
            Ok(()) => {
                self.saved.clone_from(&self.book);
                text::SAVED.clone_into(&mut self.status);
            }
            Err(Error::File { reason, .. } | Error::Window(reason)) => {
                let reason = reason.trim_end_matches('.');
                self.status = format!(
                    "{}{reason}. {}",
                    text::SAVE_FAILED_PREFIX,
                    text::SAVE_FAILED_SUFFIX
                );
            }
        }
    }

    /// Clear [`Book::notes`] in memory without writing to disk.
    pub fn clear_notes(&mut self) {
        self.book.notes.clear();
        self.status.clear();
    }

    /// Add [`Self::new_item`] to the checklist, updating [`Self::status`] on error.
    pub fn add_item_from_input(&mut self) {
        match self.book.add_item(&self.new_item) {
            Ok(()) => {
                self.new_item.clear();
                self.status.clear();
            }
            Err(problem) => {
                self.status = problem.to_string();
            }
        }
    }

    /// Add [`Self::new_title`] and [`Self::new_link`] to the references, updating [`Self::status`]
    /// on error.
    pub fn add_reference_from_input(&mut self) {
        match self.book.add_reference(&self.new_title, &self.new_link) {
            Ok(()) => {
                self.new_title.clear();
                self.new_link.clear();
                self.status.clear();
            }
            Err(problem) => {
                self.status = problem.to_string();
            }
        }
    }

    /// Increase [`Self::zoom`] by one step within [`ZOOM_MIN`]..=[`ZOOM_MAX`].
    pub fn zoom_in(&mut self) {
        self.step_zoom(1);
    }

    /// Decrease [`Self::zoom`] by one step within [`ZOOM_MIN`]..=[`ZOOM_MAX`].
    pub fn zoom_out(&mut self) {
        self.step_zoom(-1);
    }

    fn step_zoom(&mut self, delta: i8) {
        let base = if self.zoom.is_finite() {
            self.zoom
        } else {
            1.0
        };
        let tenths = (base * 10.0).round();
        let next = (tenths + f32::from(delta)) / 10.0;
        self.zoom = next.clamp(ZOOM_MIN, ZOOM_MAX);
    }

    fn clear_saved_status(&mut self) {
        if self.status == text::SAVED {
            self.status.clear();
        }
    }

    fn visible_status(&self) -> Option<&str> {
        (!(self.status.is_empty() || self.status == text::SAVED && self.dirty()))
            .then_some(self.status.as_str())
    }

    fn draw_banner(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(text::BANNER).wrap());
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.on_top, text::PIN).changed() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    }));
            }
            if ui.button(text::ZOOM_OUT).clicked() {
                self.zoom_out();
            }
            if ui.button(text::ZOOM_IN).clicked() {
                self.zoom_in();
            }
        });
    }

    fn save_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.dirty(), egui::Button::new(text::SAVE_ALL))
                .clicked()
            {
                self.save();
            }
            if self.dirty() {
                ui.label(text::UNSAVED);
                if ui.button(text::COPY_WORK).clicked() {
                    match toml::to_string(&self.book) {
                        Ok(book) => {
                            ui.ctx().copy_text(format!(
                                "{book}\nDraft checklist: {}\nDraft title: {}\nDraft link: {}",
                                self.new_item, self.new_title, self.new_link
                            ));
                            text::COPIED.clone_into(&mut self.status);
                        }
                        Err(error) => self.status = error.to_string(),
                    }
                }
            }
        });
        if let Some(status) = self.visible_status() {
            ui.add(egui::Label::new(status).wrap());
        }
        ui.separator();
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (section, label) in [
                (Section::Prepare, text::PREPARE),
                (Section::Notes, text::NOTES_HEADING),
                (Section::Checklist, text::CHECKLIST_HEADING),
                (Section::References, text::REFERENCES),
            ] {
                let selected = self.section == section;
                let color = if selected {
                    egui::Color32::from_rgb(22, 17, 13)
                } else {
                    egui::Color32::from_rgb(255, 243, 220)
                };
                let button =
                    egui::Button::selectable(selected, egui::RichText::new(label).color(color))
                        .frame_when_inactive(true);
                if ui.add_sized([86.0, 30.0], button).clicked() {
                    self.section = section;
                }
            }
        });
        ui.separator();
    }

    fn draw_prepare(&mut self, ui: &mut egui::Ui) {
        ui.heading(text::BEFORE_QUEUE);
        ui.label(text::PREP_NOTICE);
        ui.add_space(8.0);
        let done = self.book.checklist.iter().filter(|item| item.done).count();
        ui.label(format!(
            "{} {done} / {} complete",
            text::CHECKLIST_PROGRESS,
            self.book.checklist.len()
        ));
        ui.label(text::PREP_SUGGESTIONS);
        for step in PREP_STEPS {
            ui.label(format!("• {step}"));
        }
        if ui.button(text::ADD_PREP).clicked() {
            match with_prep_checklist(&self.book) {
                Ok(draft) => {
                    let changed = draft != self.book;
                    self.book = draft;
                    self.section = Section::Checklist;
                    self.status = if changed {
                        text::PREP_ADDED
                    } else {
                        text::PREP_PRESENT
                    }
                    .into();
                }
                Err(problem) => self.status = problem.to_string(),
            }
        }
        ui.add_space(12.0);
        ui.separator();
        ui.heading(text::AFTER_MATCH);
        ui.label(text::REFLECT_NOTICE);
        if ui.button(text::COPY_REFLECTION).clicked() {
            ui.ctx().copy_text(REFLECTION.into());
            text::COPIED.clone_into(&mut self.status);
        }
        ui.add_space(8.0);
        ui.label(text::REFERENCE_NOTICE);
    }

    fn intercept_close(&mut self, ctx: &egui::Context) {
        if !self.preview_only
            && self.close_state != CloseState::Closing
            && self.dirty()
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.clear_saved_status();
            self.close_state = CloseState::Confirm;
            self.focus_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.request_repaint();
        }
    }

    fn handle_close(&mut self, ui: &mut egui::Ui) {
        if self.close_state == CloseState::Confirm {
            let dialog =
                egui::Modal::new(egui::Id::unique("companion-close")).show(ui.ctx(), |ui| {
                    ui.set_max_width((ui.ctx().content_rect().width() - 32.0).max(100.0));
                    egui::ScrollArea::vertical()
                        .max_height((ui.ctx().content_rect().height() - 32.0).max(80.0))
                        .show(ui, |ui| {
                            ui.heading(text::CLOSE_TITLE);
                            ui.label(text::CLOSE_NOTICE);
                            ui.horizontal_wrapped(|ui| {
                                let keep = ui.button(text::KEEP_EDITING);
                                if self.focus_close {
                                    keep.request_focus();
                                    self.focus_close = false;
                                }
                                if keep.clicked() {
                                    self.close_state = CloseState::Active;
                                }
                                if ui.button(text::SAVE_CLOSE).clicked() {
                                    self.save();
                                    if !self.dirty() {
                                        self.close_state = CloseState::Closing;
                                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                                if ui.button(text::DISCARD).clicked() {
                                    self.close_state = CloseState::Closing;
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                            if self.dirty()
                                && let Some(status) = self.visible_status()
                            {
                                ui.label(status);
                            }
                        });
                });
            if dialog.should_close() && self.close_state == CloseState::Confirm {
                self.close_state = CloseState::Active;
            }
        }
    }
    fn draw_notes(&mut self, ui: &mut egui::Ui) {
        ui.heading(text::NOTES_HEADING);
        ui.add(egui::Label::new(text::NOTES_NOTE).wrap());
        let mut notes = self.book.notes.clone();
        let edit = egui::TextEdit::multiline(&mut notes)
            .desired_rows(8)
            .desired_width(f32::INFINITY)
            .char_limit(NOTES_MAX);
        if ui.add(edit).changed() && notes != self.book.notes {
            match self.book.set_notes(&notes) {
                Ok(()) => self.clear_saved_status(),
                Err(problem) => self.status = problem.to_string(),
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(text::SAVE_NOTES).clicked() {
                self.save();
            }
            if ui.button(text::CLEAR).clicked() {
                self.clear_notes();
            }
        });
    }

    fn draw_checklist(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading(text::CHECKLIST_HEADING);
        ui.add(egui::Label::new(text::LIST_NOTE).wrap());

        let mut action = None;
        let len = self.book.checklist.len();
        for (index, item) in self.book.checklist.iter().enumerate() {
            ui.push_id(index, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut done = item.done;
                    if ui.checkbox(&mut done, item.text.as_str()).changed() {
                        action = Some(ListAction::Toggle(index));
                    }
                    if ui
                        .add_enabled(index > 0, egui::Button::new(text::UP))
                        .clicked()
                    {
                        action = Some(ListAction::Move(index, true));
                    }
                    if ui
                        .add_enabled(index + 1 < len, egui::Button::new(text::DOWN))
                        .clicked()
                    {
                        action = Some(ListAction::Move(index, false));
                    }
                    if ui.button(text::DELETE).clicked() {
                        action = Some(ListAction::Remove(index));
                    }
                });
            });
        }
        if let Some(action) = action {
            let result = match action {
                ListAction::Toggle(index) => self.book.toggle(index),
                ListAction::Move(index, up) => self.book.move_item(index, up),
                ListAction::Remove(index) => self.book.remove_item(index),
            };
            match result {
                Ok(()) => self.clear_saved_status(),
                Err(problem) => self.status = problem.to_string(),
            }
        }

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let input = ui
                .add(egui::TextEdit::singleline(&mut self.new_item).hint_text(text::NEW_ITEM_HINT));
            let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.button(text::ADD_ITEM).clicked();
            if enter || clicked {
                self.add_item_from_input();
            }
        });
    }

    fn draw_links(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading(text::LINKS_HEADING);
        ui.add(egui::Label::new(text::LINKS_NOTE).wrap());

        let mut remove = None;
        let mut copied = false;
        for (index, reference) in self.book.references.iter().enumerate() {
            ui.push_id(("ref", index), |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(reference.title.as_str()).strong()).wrap(),
                );
                ui.add(egui::Label::new(reference.link.as_str()).wrap());
                ui.horizontal_wrapped(|ui| {
                    if ui.button(text::COPY).clicked() {
                        ui.ctx().copy_text(reference.link.clone());
                        copied = true;
                    }
                    if ui.button(text::DELETE).clicked() {
                        remove = Some(index);
                    }
                });
                ui.add_space(4.0);
            });
        }
        if copied {
            text::COPIED.clone_into(&mut self.status);
        }
        if let Some(index) = remove {
            match self.book.remove_reference(index) {
                Ok(()) => self.clear_saved_status(),
                Err(problem) => self.status = problem.to_string(),
            }
        }

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_title).hint_text(text::TITLE_HINT));
            let link_input =
                ui.add(egui::TextEdit::singleline(&mut self.new_link).hint_text(text::LINK_HINT));
            let enter = link_input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.button(text::ADD_LINK).clicked();
            if enter || clicked {
                self.add_reference_from_input();
            }
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.intercept_close(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let save_pressed = ui.ctx().input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
        });
        if save_pressed && !self.preview_only && self.close_state == CloseState::Active {
            self.save();
        }

        let page = egui::Frame::new()
            .fill(egui::Color32::from_rgb(22, 17, 13))
            .inner_margin(egui::Margin::same(12));
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            ui.add_enabled_ui(
                !self.preview_only && self.close_state == CloseState::Active,
                |ui| self.save_bar(ui),
            );
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.add_enabled_ui(
                        !self.preview_only && self.close_state == CloseState::Active,
                        |ui| {
                            ui.label(egui::RichText::new(text::HEADING).size(25.0).strong());
                            ui.label(
                                egui::RichText::new(text::WORKSPACE)
                                    .small()
                                    .color(egui::Color32::from_rgb(227, 205, 167)),
                            );
                            ui.add_space(3.0);
                            self.draw_banner(ui);
                            ui.add_space(8.0);
                            self.navigation(ui);
                            ui.add_space(8.0);
                            match self.section {
                                Section::Prepare => self.draw_prepare(ui),
                                Section::Notes => self.draw_notes(ui),
                                Section::Checklist => self.draw_checklist(ui),
                                Section::References => self.draw_links(ui),
                            }
                        },
                    );
                });
        });

        self.handle_close(ui);
        let zoom_bits = self.zoom.to_bits();
        if self.applied_zoom != Some(zoom_bits) {
            ui.ctx().set_zoom_factor(self.zoom);
            self.applied_zoom = Some(zoom_bits);
        }
        if self.preview.is_some() {
            if self.preview_at.elapsed() >= Duration::from_millis(700)
                && let Some((path, result)) = self.preview.take()
            {
                let ctx = ui.ctx().clone();
                ui.ctx().request_screenshot(move |image| {
                    let saved = (|| {
                        let mut file = std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(path)?;
                        write!(
                            &mut file,
                            "P6\n{} {}\n255\n",
                            image.resolution()[0],
                            image.resolution()[1]
                        )?;
                        let rgb: Vec<_> = image
                            .pixels()
                            .iter()
                            .flat_map(|p| [p.r(), p.g(), p.b()])
                            .collect();
                        file.write_all(&rgb)
                    })()
                    .map_err(|e| e.to_string());
                    *result.lock().unwrap_or_else(PoisonError::into_inner) = Some(saved);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                });
                ui.ctx().request_repaint();
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
            }
        }
    }
}

/// Open the companion window with `book`, saving changes to `path`.
///
/// # Errors
///
/// Returns [`Error::Window`] if the window cannot be opened.
pub fn open(book: Book, path: PathBuf) -> Result<(), Error> {
    show(App::new(book, path))
}

/// Render a synthetic preview only; no file containing personal notes is read.
/// # Errors
/// Returns an error if the screenshot cannot be saved or the window cannot open.
pub fn preview(path: PathBuf, section: Section) -> Result<(), Error> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    if path.exists() || !parent.is_dir() {
        return Err(Error::Window(
            "Choose a new screenshot filename in an existing folder.".into(),
        ));
    }
    let result = Arc::new(Mutex::new(None));
    let mut book = Book {
        notes: "My notes\nReview the finished match later.".into(),
        ..Book::default()
    };
    book.add_item("Review completed match")
        .map_err(|e| Error::Window(e.to_string()))?;
    book.add_item("Take a break")
        .map_err(|e| Error::Window(e.to_string()))?;
    book.add_reference("Example study link", "https://example.org/study")
        .map_err(|e| Error::Window(e.to_string()))?;
    let mut app = App::new(book, PathBuf::new());
    app.section = section;
    app.preview = Some((path, Arc::clone(&result)));
    app.preview_only = true;
    app.on_top = false;
    show(app)?;
    let saved = result.lock().unwrap_or_else(PoisonError::into_inner).take();
    saved
        .ok_or_else(|| Error::Window("Companion preview closed before capture.".into()))?
        .map_err(Error::Window)
}

fn system_fonts() -> Result<egui::FontDefinitions, Error> {
    let paths = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    let bytes = paths
        .iter()
        .find_map(|path| std::fs::read(path).ok())
        .ok_or_else(|| Error::Window("No supported interface font found.".into()))?;
    let mut fonts = egui::FontDefinitions::empty();
    fonts.font_data.insert(
        "companion-body".into(),
        Arc::new(egui::FontData::from_owned(bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.insert(family, vec!["companion-body".into()]);
    }
    Ok(fonts)
}

fn show(mut app: App) -> Result<(), Error> {
    let fonts = system_fonts()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(text::WINDOW_TITLE)
            .with_inner_size(SIZE)
            .with_min_inner_size(SMALLEST)
            .with_window_level(if app.on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }),
        ..Default::default()
    };
    eframe::run_native(
        text::WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = egui::Color32::from_rgb(22, 17, 13);
            visuals.window_fill = visuals.panel_fill;
            visuals.extreme_bg_color = egui::Color32::from_rgb(48, 35, 26);
            visuals.override_text_color = Some(egui::Color32::from_rgb(255, 243, 220));
            visuals.selection.bg_fill = egui::Color32::from_rgb(244, 164, 123);
            visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(22, 17, 13));
            for widget in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
                &mut visuals.widgets.open,
            ] {
                widget.fg_stroke.color = egui::Color32::from_rgb(255, 243, 220);
                widget.bg_fill = egui::Color32::from_rgb(73, 57, 42);
                widget.weak_bg_fill = egui::Color32::from_rgb(48, 35, 26);
                widget.bg_stroke = egui::Stroke::new(1.1, egui::Color32::from_rgb(183, 147, 109));
            }
            if app.preview_only {
                visuals.disabled_alpha = 1.0;
            }
            app.preview_at = Instant::now();
            cc.egui_ctx.set_fonts(fonts);
            cc.egui_ctx.set_visuals(visuals);
            cc.egui_ctx.set_zoom_factor(app.zoom);
            app.applied_zoom = Some(app.zoom.to_bits());
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| Error::Window(e.to_string()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::book::{Item, Problem, Reference};

    #[test]
    fn save_writes_book_and_clears_dirty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path.clone());
        app.book.notes = "Check level timings.".into();

        app.save();

        assert!(path.is_file());
        let loaded = Book::load(&path).unwrap();
        assert_eq!(loaded, app.book);
        assert_eq!(app.status, "Saved.");
        assert!(!app.dirty());
    }

    #[test]
    fn stale_window_cannot_overwrite_first_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut a = App::new(Book::default(), path.clone());
        let mut b = App::new(Book::default(), path.clone());
        a.book.notes = "first".into();
        a.save();
        b.book.notes = "second".into();
        b.save();
        assert_eq!(Book::load(&path).unwrap().notes, "first");
        assert!(b.dirty());
        assert_eq!(b.book.notes, "second");
        assert!(b.status.contains("another window"));
    }

    #[test]
    fn stale_saved_status_hidden_and_close_request_restores_minimized_window() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(Book::default(), dir.path().join("companion.toml"));
        app.save();
        assert_eq!(app.visible_status(), Some(text::SAVED));
        app.new_item = "new draft".into();
        assert_eq!(app.visible_status(), None);
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        viewport.minimized = Some(true);
        viewport.events.push(egui::ViewportEvent::Close);
        let mut out = ctx.run_ui(input, |ui| app.intercept_close(ui.ctx()));
        out.textures_delta.clear();
        assert_eq!(app.close_state, CloseState::Confirm);
        assert_eq!(app.visible_status(), None);
        let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(
            commands
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::CancelClose))
        );
        assert!(
            commands
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::Minimized(false)))
        );
    }

    #[test]
    fn unadded_draft_stays_dirty_and_prevents_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path.clone());
        app.new_item = "draft".into();
        assert!(app.dirty());
        app.save();
        assert!(!path.exists());
        assert_eq!(app.new_item, "draft");
        assert_eq!(app.status, text::DRAFT_PENDING);
        app.add_item_from_input();
        app.save();
        assert!(!app.dirty());
        assert_eq!(Book::load(&path).unwrap().checklist[0].text, "draft");
    }

    #[test]
    fn lock_contention_preserves_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        Book::default().save(&path).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.path().join("companion.toml.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        let mut app = App::new(Book::default(), path.clone());
        app.book.notes = "keep".into();
        app.save();
        assert!(app.dirty());
        assert_eq!(Book::load(&path).unwrap(), Book::default());
        drop(lock);
        app.save();
        assert!(!app.dirty());
    }

    #[test]
    fn preparation_template_preserves_existing_notes_and_is_idempotent() {
        let mut book = Book {
            notes: "Existing".into(),
            ..Book::default()
        };
        book.add_item("My own item").unwrap();
        book.toggle(0).unwrap();
        let first = with_prep_checklist(&book).unwrap();
        assert_eq!(first.notes, book.notes);
        assert_eq!(first.checklist[0], book.checklist[0]);
        assert_eq!(first.checklist.len(), 5);
        assert_eq!(with_prep_checklist(&first).unwrap(), first);
    }

    #[test]
    fn preparation_template_does_not_modify_a_full_book() {
        let mut book = Book::default();
        for i in 0..crate::book::ITEMS_MAX {
            book.add_item(&format!("Item {i}")).unwrap();
        }
        let before = book.clone();
        assert!(with_prep_checklist(&book).is_err());
        assert_eq!(book, before);
    }

    #[test]
    fn save_into_missing_folder_keeps_book_dirty_and_reports_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("does-not-exist").join("companion.toml");
        let mut app = App::new(Book::default(), path.clone());
        app.book.notes = "Keep this text.".into();
        let before = app.book.clone();

        app.save();

        assert!(
            app.status.starts_with("Could not save: "),
            "status: {}",
            app.status
        );
        assert!(
            app.status.ends_with("Your text is still here."),
            "status: {}",
            app.status
        );
        assert!(!app.status.contains(&path.display().to_string()));
        assert!(app.dirty());
        assert_eq!(app.book, before);
    }

    #[test]
    fn clear_notes_leaves_file_unchanged_until_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let initial = Book {
            notes: "Saved notes.".into(),
            checklist: Vec::new(),
            references: Vec::new(),
        };
        initial.save(&path).unwrap();
        let on_disk = fs::read_to_string(&path).unwrap();

        let mut app = App::new(initial, path.clone());
        app.clear_notes();

        assert_eq!(app.book.notes, "");
        assert!(app.dirty());
        assert_eq!(fs::read_to_string(&path).unwrap(), on_disk);

        app.save();
        let reloaded = Book::load(&path).unwrap();
        assert_eq!(reloaded.notes, "");
        assert!(!app.dirty());
    }

    #[test]
    fn add_item_from_input_empty_sets_status_and_keeps_list_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path);

        app.add_item_from_input();

        assert_eq!(app.status, "Nothing was typed.");
        assert_eq!(app.book.checklist, []);
        assert!(!app.dirty());
    }

    #[test]
    fn add_item_from_input_stores_item_and_clears_input() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path);
        app.status = "Nothing was typed.".into();
        app.new_item = "buy nothing".into();

        app.add_item_from_input();

        assert_eq!(
            app.book.checklist,
            vec![Item {
                text: "buy nothing".into(),
                done: false,
            }]
        );
        assert_eq!(app.new_item, "");
        assert_eq!(app.status, "");
    }

    #[test]
    fn add_reference_from_input_bad_link_sets_status_and_keeps_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path);
        app.new_title = "Example".into();
        app.new_link = "javascript:x".into();

        app.add_reference_from_input();

        assert_eq!(app.status, Problem::Link.to_string());
        assert_eq!(app.book.references, []);
        assert_eq!(app.new_title, "Example");
        assert_eq!(app.new_link, "javascript:x");
    }

    #[test]
    fn add_reference_from_input_stores_reference_and_clears_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path);
        app.status = Problem::Link.to_string();
        app.new_title = "Guide".into();
        app.new_link = "https://example.org/guide".into();

        app.add_reference_from_input();

        assert_eq!(
            app.book.references,
            vec![Reference {
                title: "Guide".into(),
                link: "https://example.org/guide".into(),
            }]
        );
        assert_eq!(app.new_title, "");
        assert_eq!(app.new_link, "");
        assert_eq!(app.status, "");
    }

    #[test]
    fn zoom_clamps_to_bounds_without_drift() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path);
        assert!((app.zoom - 1.0).abs() < 1e-3);

        app.zoom_in();
        assert!((app.zoom - 1.1).abs() < 1e-3);

        for _ in 0..20 {
            app.zoom_in();
            assert!((ZOOM_MIN..=ZOOM_MAX).contains(&app.zoom));
        }
        assert!((app.zoom - 2.0).abs() < 1e-3);

        for _ in 0..30 {
            app.zoom_out();
            assert!((ZOOM_MIN..=ZOOM_MAX).contains(&app.zoom));
        }
        assert!((app.zoom - 0.7).abs() < 1e-3);

        for _ in 0..3 {
            app.zoom_in();
            assert!((ZOOM_MIN..=ZOOM_MAX).contains(&app.zoom));
        }
        assert!((app.zoom - 1.0).abs() < 1e-3);
    }

    #[test]
    fn fresh_app_is_clean_and_becomes_dirty_after_add() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let mut app = App::new(Book::default(), path);

        assert!(!app.dirty());
        assert_eq!(app.status, "");
        assert!((app.zoom - 1.0).abs() < 1e-3);

        app.new_item = "buy nothing".into();
        app.add_item_from_input();
        assert!(app.dirty());
    }
}

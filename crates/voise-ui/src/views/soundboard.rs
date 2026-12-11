use crate::file_picker;
use crate::icons::{draw_dots, draw_plus, draw_stop, draw_waveform};
use crate::state::UiState;
use crate::theme::{ThemeTokens, font_medium, font_regular, font_semibold};
use crate::views::shortcuts_tab::poll_in_window_key_fallback;
use crate::widgets::cards::{KeybindAction, card_frame, ghost_button_styled, keybind_chip};
use crate::widgets::slider::{slider_only, styled_slider};
use crossbeam_channel::{Receiver, Sender};
use egui::epaint::text::LayoutJob;
use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, Frame, Key, Margin, Popup,
    PopupCloseBehavior, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::thread;
use voise_core::soundboard::{
    DEFAULT_SOUND_VOLUME, MAX_SOUNDS, import_file, is_supported_image, is_supported_sound,
    next_sound_id, sound_name_from_path,
};
use voise_core::{EngineCommand, PlayMode, SoundEntry, VoiseConfig};

const MIN_TILE_W: f32 = 156.0;
const TILE_GAP: f32 = 12.0;
const TILE_PAD: f32 = 8.0;
const ART_H: f32 = 84.0;
const NAME_H: f32 = 22.0;
const CHIP_H: f32 = 28.0;
const TILE_H: f32 = TILE_PAD + ART_H + 6.0 + NAME_H + 6.0 + CHIP_H + TILE_PAD;
const MENU_W: f32 = 220.0;
const THUMB_MAX: u32 = 320;
const MAX_IMAGE_SIDE: u32 = 4096;
const MAX_IMAGE_ALLOC: u64 = 96 * 1024 * 1024;

struct ImportedSound {
    file: String,
    name: String,
}

enum Message {
    SoundsImported {
        imported: Vec<ImportedSound>,
        failures: Vec<String>,
    },
    ImageImported {
        id: String,
        result: Result<String, String>,
    },
    Thumb {
        file: String,
        image: Option<egui::ColorImage>,
    },
}

enum Thumb {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct SoundboardState {
    pub errors: HashMap<String, String>,
    notice: Option<String>,
    renaming: Option<(String, String)>,
    thumbs: HashMap<String, Thumb>,
    picker_busy: bool,
    tx: Sender<Message>,
    rx: Receiver<Message>,
}

impl Default for SoundboardState {
    fn default() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        Self {
            errors: HashMap::new(),
            notice: None,
            renaming: None,
            thumbs: HashMap::new(),
            picker_busy: false,
            tx,
            rx,
        }
    }
}

impl SoundboardState {
    fn ensure_thumb(&mut self, ctx: &Context, file: &str) {
        if self.thumbs.contains_key(file) {
            return;
        }
        let Some(dir) = VoiseConfig::sound_images_dir() else {
            self.thumbs.insert(file.to_owned(), Thumb::Failed);
            return;
        };
        self.thumbs.insert(file.to_owned(), Thumb::Loading);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let file = file.to_owned();
        let path = dir.join(&file);
        let _ = thread::Builder::new()
            .name("voise-thumb".to_owned())
            .spawn(move || {
                let image = load_thumbnail(&path);
                let _ = tx.send(Message::Thumb { file, image });
                ctx.request_repaint();
            });
    }

}

fn texture_of<'a>(thumbs: &'a HashMap<String, Thumb>, file: &str) -> Option<&'a TextureHandle> {
    match thumbs.get(file) {
        Some(Thumb::Ready(handle)) => Some(handle),
        Some(Thumb::Loading | Thumb::Failed) | None => None,
    }
}

fn image_limits() -> image::Limits {
    let mut limits = image::Limits::no_limits();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC);
    limits
}

fn image_reader(path: &Path) -> Result<image::ImageReader<std::io::BufReader<std::fs::File>>, String> {
    let mut reader = image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|err| err.to_string())?;
    reader.limits(image_limits());
    Ok(reader)
}

fn check_image_size(path: &Path) -> Result<(), String> {
    let (width, height) = image_reader(path)?
        .into_dimensions()
        .map_err(|err| err.to_string())?;
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(format!(
            "image is {width}x{height}, the limit is {MAX_IMAGE_SIDE}x{MAX_IMAGE_SIDE}"
        ));
    }
    Ok(())
}

fn load_thumbnail(path: &Path) -> Option<egui::ColorImage> {
    let decoded = image_reader(path).ok()?.decode().ok()?;
    let small = decoded.thumbnail(THUMB_MAX, THUMB_MAX).to_rgba8();
    drop(decoded);
    let size = [small.width() as usize, small.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        small.as_raw(),
    ))
}

fn display_file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn spawn_sound_picker(state: &mut UiState, ctx: &Context) {
    let Some(dir) = VoiseConfig::sounds_dir() else {
        state.soundboard.notice = Some("Voise could not find its data folder.".to_owned());
        return;
    };
    state.soundboard.picker_busy = true;
    let tx = state.soundboard.tx.clone();
    let ctx = ctx.clone();
    let spawned = thread::Builder::new()
        .name("voise-sound-picker".to_owned())
        .spawn(move || {
            let mut imported = Vec::new();
            let mut failures = Vec::new();
            for path in file_picker::pick_sounds() {
                if !is_supported_sound(&path) {
                    failures.push(format!(
                        "{}: unsupported file type",
                        display_file_name(&path)
                    ));
                    continue;
                }
                match import_file(&path, &dir) {
                    Ok(file) => imported.push(ImportedSound {
                        file,
                        name: sound_name_from_path(&path),
                    }),
                    Err(err) => {
                        failures.push(format!("{}: {err}", display_file_name(&path)));
                    }
                }
            }
            let _ = tx.send(Message::SoundsImported { imported, failures });
            ctx.request_repaint();
        });
    if spawned.is_err() {
        state.soundboard.picker_busy = false;
    }
}

fn spawn_image_picker(state: &mut UiState, ctx: &Context, sound_id: String) {
    let Some(dir) = VoiseConfig::sound_images_dir() else {
        state.soundboard.notice = Some("Voise could not find its data folder.".to_owned());
        return;
    };
    state.soundboard.picker_busy = true;
    let tx = state.soundboard.tx.clone();
    let ctx = ctx.clone();
    let spawned = thread::Builder::new()
        .name("voise-image-picker".to_owned())
        .spawn(move || {
            let result = match file_picker::pick_image() {
                None => Err(String::new()),
                Some(path) if !is_supported_image(&path) => {
                    Err(format!("{}: unsupported image type", display_file_name(&path)))
                }
                Some(path) => check_image_size(&path)
                    .and_then(|()| import_file(&path, &dir).map_err(|err| err.to_string()))
                    .map_err(|err| format!("{}: {err}", display_file_name(&path))),
            };
            let _ = tx.send(Message::ImageImported {
                id: sound_id,
                result,
            });
            ctx.request_repaint();
        });
    if spawned.is_err() {
        state.soundboard.picker_busy = false;
    }
}

fn remove_files(dir: Option<PathBuf>, file: &str, still_used: bool) {
    if still_used || file.is_empty() {
        return;
    }
    if let Some(dir) = dir {
        let _ = std::fs::remove_file(dir.join(file));
    }
}

fn poll_messages(ctx: &Context, state: &mut UiState) {
    while let Ok(message) = state.soundboard.rx.try_recv() {
        match message {
            Message::SoundsImported { imported, failures } => {
                state.soundboard.picker_busy = false;
                let mut new_ids = Vec::new();
                for sound in imported {
                    if state.config.soundboard.len() >= MAX_SOUNDS {
                        state.soundboard.notice =
                            Some(format!("The soundboard is full ({MAX_SOUNDS} sounds)."));
                        break;
                    }
                    let id = next_sound_id(&state.config.soundboard);
                    state.config.soundboard.push(SoundEntry {
                        id: id.clone(),
                        name: sound.name,
                        file: sound.file,
                        image: None,
                        play_mode: PlayMode::Toggle,
                        volume: DEFAULT_SOUND_VOLUME,
                    });
                    new_ids.push(id);
                }
                if !failures.is_empty() {
                    state.soundboard.notice = Some(failures.join(" | "));
                }
                if !new_ids.is_empty() {
                    state.send_sound_defs();
                    for id in new_ids {
                        state.send_engine(EngineCommand::PreloadSound(id));
                    }
                    state.mark_config_dirty();
                }
            }
            Message::ImageImported { id, result } => {
                state.soundboard.picker_busy = false;
                match result {
                    Ok(file) => {
                        let previous = state
                            .config
                            .soundboard
                            .iter_mut()
                            .find(|entry| entry.id == id)
                            .map(|entry| entry.image.replace(file));
                        if let Some(Some(old)) = previous {
                            let still_used = state
                                .config
                                .soundboard
                                .iter()
                                .any(|entry| entry.image.as_deref() == Some(old.as_str()));
                            state.soundboard.thumbs.remove(&old);
                            remove_files(VoiseConfig::sound_images_dir(), &old, still_used);
                        }
                        state.mark_config_dirty();
                    }
                    Err(message) if !message.is_empty() => {
                        state.soundboard.notice = Some(message);
                    }
                    Err(_) => {}
                }
            }
            Message::Thumb { file, image } => {
                let thumb = match image {
                    Some(image) => Thumb::Ready(ctx.load_texture(
                        format!("sound-image-{file}"),
                        image,
                        TextureOptions::LINEAR,
                    )),
                    None => Thumb::Failed,
                };
                state.soundboard.thumbs.insert(file, thumb);
            }
        }
    }
}

enum TileAction {
    Play(String),
    StartRename(String),
    CommitRename(String, String),
    CancelRename,
    SetImage(String),
    SetMode(String, PlayMode),
    SetVolume(String, f32),
    Remove(String),
    Record(String),
    CancelRecord,
    ClearShortcut(String),
}

fn apply_action(state: &mut UiState, ctx: &Context, action: TileAction) {
    match action {
        TileAction::Play(id) => {
            state.soundboard.errors.remove(&id);
            state.send_engine(EngineCommand::PlaySound(id));
        }
        TileAction::StartRename(id) => {
            if let Some(entry) = state.config.soundboard.iter().find(|e| e.id == id) {
                state.soundboard.renaming = Some((id, entry.name.clone()));
            }
        }
        TileAction::CommitRename(id, name) => {
            state.soundboard.renaming = None;
            let trimmed = name.trim();
            if !trimmed.is_empty()
                && let Some(entry) = state.config.soundboard.iter_mut().find(|e| e.id == id)
                && entry.name != trimmed
            {
                entry.name = trimmed.to_owned();
                state.mark_config_dirty();
            }
        }
        TileAction::CancelRename => {
            state.soundboard.renaming = None;
        }
        TileAction::SetImage(id) => {
            if !state.soundboard.picker_busy {
                spawn_image_picker(state, ctx, id);
            }
        }
        TileAction::SetMode(id, mode) => {
            if let Some(entry) = state.config.soundboard.iter_mut().find(|e| e.id == id)
                && entry.play_mode != mode
            {
                entry.play_mode = mode;
                state.send_sound_defs();
                state.mark_config_dirty();
            }
        }
        TileAction::SetVolume(id, volume) => {
            if let Some(entry) = state.config.soundboard.iter_mut().find(|e| e.id == id) {
                entry.volume = volume;
                state.send_sound_defs();
                state.mark_config_dirty();
            }
        }
        TileAction::Remove(id) => remove_sound(state, &id),
        TileAction::Record(id) => state.set_recording_sound(Some(id)),
        TileAction::CancelRecord => state.set_recording_sound(None),
        TileAction::ClearShortcut(id) => {
            state.config.shortcuts.clear_sound_binding(&id);
            state.shortcut_conflict_notice = None;
            state.mark_config_dirty();
        }
    }
}

fn remove_sound(state: &mut UiState, id: &str) {
    let Some(index) = state.config.soundboard.iter().position(|e| e.id == id) else {
        return;
    };
    let entry = state.config.soundboard.remove(index);
    state.config.shortcuts.clear_sound_binding(id);
    state.soundboard.errors.remove(id);
    if state.recording_sound.as_deref() == Some(id) {
        state.set_recording_sound(None);
    }
    if state
        .soundboard
        .renaming
        .as_ref()
        .is_some_and(|(rename_id, _)| rename_id == id)
    {
        state.soundboard.renaming = None;
    }
    let file_used = state
        .config
        .soundboard
        .iter()
        .any(|other| other.file == entry.file);
    remove_files(VoiseConfig::sounds_dir(), &entry.file, file_used);
    if let Some(image) = entry.image.as_deref() {
        let image_used = state
            .config
            .soundboard
            .iter()
            .any(|other| other.image.as_deref() == Some(image));
        state.soundboard.thumbs.remove(image);
        remove_files(VoiseConfig::sound_images_dir(), image, image_used);
    }
    state.send_sound_defs();
    state.mark_config_dirty();
}

fn menu_row(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    selected: Option<bool>,
    danger: bool,
) -> bool {
    let width = ui.available_width().max(MENU_W);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), tokens.surface_hover);
    }
    if selected == Some(true) {
        ui.painter()
            .circle_filled(pos2(rect.left() + 13.0, rect.center().y), 3.0, tokens.accent);
    }
    ui.painter().text(
        pos2(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font_medium(13.0),
        if danger { tokens.red } else { tokens.fg },
    );
    resp.clicked()
}

fn menu_heading(ui: &mut Ui, tokens: &ThemeTokens, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text)
            .font(font_semibold(11.5))
            .color(tokens.faint),
    );
}

fn tile_menu(ui: &mut Ui, tokens: &ThemeTokens, entry: &SoundEntry) -> Option<TileAction> {
    ui.set_min_width(MENU_W);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut action = None;

    if menu_row(ui, tokens, "Rename", None, false) {
        action = Some(TileAction::StartRename(entry.id.clone()));
    }
    if menu_row(ui, tokens, "Set image", None, false) {
        action = Some(TileAction::SetImage(entry.id.clone()));
    }

    menu_heading(ui, tokens, "Play mode");
    for mode in PlayMode::ALL {
        if menu_row(
            ui,
            tokens,
            mode.display_label(),
            Some(entry.play_mode == mode),
            false,
        ) {
            action = Some(TileAction::SetMode(entry.id.clone(), mode));
        }
    }

    menu_heading(ui, tokens, "Volume");
    let mut volume = entry.volume;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let slider_w = (ui.available_width() - 56.0).max(80.0);
        ui.allocate_ui(vec2(slider_w, 22.0), |ui| {
            if slider_only(ui, tokens, &mut volume, 0.0..=100.0).changed() {
                action = Some(TileAction::SetVolume(entry.id.clone(), volume.round()));
            }
        });
        ui.label(
            RichText::new(format!("{:.0}%", volume))
                .font(font_medium(12.5))
                .color(tokens.muted),
        );
    });

    ui.add_space(4.0);
    if menu_row(ui, tokens, "Remove", None, true) {
        action = Some(TileAction::Remove(entry.id.clone()));
    }
    action
}

struct TileView<'a> {
    tokens: ThemeTokens,
    thumb: Option<&'a TextureHandle>,
    playing: bool,
    recording: bool,
    has_error: bool,
    shortcut: Option<String>,
}

fn cover_uv(texture: &TextureHandle, target: Rect) -> Rect {
    let size = texture.resolution_vec2();
    let tex_aspect = size.x / size.y.max(1.0);
    let target_aspect = target.width() / target.height().max(1.0);
    if tex_aspect > target_aspect {
        let span = target_aspect / tex_aspect;
        let left = (1.0 - span) * 0.5;
        Rect::from_min_max(pos2(left, 0.0), pos2(left + span, 1.0))
    } else {
        let span = tex_aspect / target_aspect;
        let top = (1.0 - span) * 0.5;
        Rect::from_min_max(pos2(0.0, top), pos2(1.0, top + span))
    }
}

fn single_line_galley(
    ui: &Ui,
    text: &str,
    width: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font_medium(13.0), color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

fn draw_tile(
    ui: &mut Ui,
    view: &TileView,
    entry: &SoundEntry,
    rect: Rect,
    rename: Option<&mut String>,
) -> Option<TileAction> {
    let tokens = view.tokens;
    let base_id = ui.scope_id().with("sound_tile").with(&entry.id);
    let tile_resp = ui.interact(rect, base_id, Sense::click());
    if tile_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let tile_radius = CornerRadius::same(14);
    let fill = if view.playing {
        tokens.accent_soft
    } else if tile_resp.hovered() {
        tokens.surface_hover
    } else {
        tokens.surface
    };
    let stroke = if view.playing {
        Stroke::new(1.5, tokens.accent)
    } else if view.has_error {
        Stroke::new(1.0, tokens.red)
    } else {
        Stroke::new(1.0, tokens.border)
    };
    ui.painter().rect_filled(rect, tile_radius, fill);
    ui.painter()
        .rect_stroke(rect, tile_radius, stroke, StrokeKind::Inside);

    let art = Rect::from_min_size(
        pos2(rect.left() + TILE_PAD, rect.top() + TILE_PAD),
        vec2(rect.width() - TILE_PAD * 2.0, ART_H),
    );
    let art_radius = CornerRadius::same(10);
    ui.painter().rect_filled(art, art_radius, tokens.surface_2);
    match view.thumb {
        Some(texture) => {
            egui::Image::from_texture(texture)
                .corner_radius(art_radius)
                .uv(cover_uv(texture, art))
                .paint_at(ui, art);
        }
        None => {
            let color = if view.playing {
                tokens.accent
            } else {
                tokens.muted
            };
            draw_waveform(
                ui.painter(),
                Rect::from_center_size(art.center(), vec2(30.0, 30.0)),
                color,
                2.0,
            );
        }
    }
    ui.painter()
        .rect_stroke(art, art_radius, Stroke::new(1.0, tokens.border_subtle), StrokeKind::Inside);

    if view.playing {
        let label = "Playing";
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font_semibold(10.5), tokens.accent_fg);
        let badge = Rect::from_min_size(
            pos2(art.left() + 6.0, art.top() + 6.0),
            vec2(galley.size().x + 14.0, 18.0),
        );
        ui.painter()
            .rect_filled(badge, CornerRadius::same(9), tokens.accent);
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            label,
            font_semibold(10.5),
            tokens.accent_fg,
        );
    }

    let dots_rect = Rect::from_center_size(
        pos2(art.right() - 16.0, art.top() + 16.0),
        vec2(26.0, 26.0),
    );
    let dots_resp = ui.interact(dots_rect, base_id.with("menu"), Sense::click());
    if dots_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let dots_fill = if dots_resp.hovered() {
        tokens.surface_hover
    } else {
        tokens.surface
    };
    ui.painter().circle_filled(
        dots_rect.center(),
        13.0,
        dots_fill.gamma_multiply(if view.thumb.is_some() || dots_resp.hovered() {
            0.92
        } else {
            0.0
        }),
    );
    draw_dots(
        ui.painter(),
        Rect::from_center_size(dots_rect.center(), vec2(16.0, 16.0)),
        if dots_resp.hovered() {
            tokens.fg
        } else {
            tokens.muted
        },
        1.6,
    );

    let mut action = None;

    let name_rect = Rect::from_min_size(
        pos2(rect.left() + TILE_PAD, art.bottom() + 6.0),
        vec2(rect.width() - TILE_PAD * 2.0, NAME_H),
    );
    if let Some(buffer) = rename {
        let edit = ui.put(
            name_rect,
            TextEdit::singleline(&mut *buffer)
                .font(font_medium(13.0))
                .margin(Margin::symmetric(6, 2))
                .desired_width(name_rect.width()),
        );
        if !edit.has_focus() && !edit.lost_focus() {
            edit.request_focus();
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            action = Some(TileAction::CancelRename);
        } else if edit.lost_focus() {
            action = Some(TileAction::CommitRename(entry.id.clone(), buffer.clone()));
        }
    } else {
        let galley = single_line_galley(ui, &entry.name, name_rect.width() - 4.0, tokens.fg);
        let pos = pos2(
            name_rect.left() + 2.0,
            name_rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(pos, galley, tokens.fg);
    }

    let chip_rect = Rect::from_min_size(
        pos2(rect.left() + TILE_PAD, rect.bottom() - TILE_PAD - CHIP_H),
        vec2(rect.width() - TILE_PAD * 2.0, CHIP_H),
    );
    match keybind_chip(
        ui,
        &tokens,
        chip_rect,
        base_id.with("chip"),
        view.shortcut.as_deref(),
        view.recording,
        false,
    ) {
        KeybindAction::None => {}
        KeybindAction::StartRecording => action = Some(TileAction::Record(entry.id.clone())),
        KeybindAction::CancelRecording => action = Some(TileAction::CancelRecord),
        KeybindAction::Clear => action = Some(TileAction::ClearShortcut(entry.id.clone())),
    }

    if tile_resp.clicked() && action.is_none() {
        action = Some(TileAction::Play(entry.id.clone()));
    }

    let from_context = Popup::context_menu(&tile_resp)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| tile_menu(ui, &tokens, entry))
        .and_then(|response| response.inner);
    let from_button = Popup::menu(&dots_resp)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| tile_menu(ui, &tokens, entry))
        .and_then(|response| response.inner);
    if let Some(chosen) = from_context.or(from_button) {
        if !matches!(chosen, TileAction::SetVolume(..)) {
            Popup::close_all(ui.ctx());
        }
        action = Some(chosen);
    }

    action
}

fn accent_button(ui: &mut Ui, tokens: &ThemeTokens, label: &str, enabled: bool) -> bool {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_semibold(13.0), tokens.accent_fg);
    let width = galley.size().x + 28.0 + 16.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let radius = CornerRadius::same(17);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let alpha = if enabled { 1.0 } else { 0.45 };
    let fill = if hovered {
        tokens.accent.gamma_multiply(0.88)
    } else {
        tokens.accent.gamma_multiply(alpha)
    };
    ui.painter().rect_filled(rect, radius, fill);
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + 18.0, rect.center().y),
        vec2(14.0, 14.0),
    );
    draw_plus(ui.painter(), icon_rect, tokens.accent_fg, 2.0);
    ui.painter().text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font_semibold(13.0),
        tokens.accent_fg,
    );
    enabled && resp.clicked()
}

fn stop_all_button(ui: &mut Ui, tokens: &ThemeTokens) -> bool {
    let label = "Stop all";
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_medium(13.0), tokens.fg);
    let width = galley.size().x + 28.0 + 16.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let radius = CornerRadius::same(17);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if resp.hovered() {
        tokens.surface_hover
    } else {
        tokens.surface
    };
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(1.0, tokens.border), StrokeKind::Inside);
    draw_stop(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0)),
        tokens.fg,
        1.7,
    );
    ui.painter().text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font_medium(13.0),
        tokens.fg,
    );
    resp.clicked()
}

fn volume_row(ui: &mut Ui, tokens: &ThemeTokens, label: &str, value: &mut f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.add_sized(
            vec2(40.0, 24.0),
            egui::Label::new(
                RichText::new(label)
                    .font(font_medium(12.5))
                    .color(tokens.muted),
            ),
        );
        let text = format!("{:.0}%", *value);
        if styled_slider(ui, tokens, value, 0.0..=100.0, &text, 48.0, 24.0).changed() {
            *value = value.round();
            changed = true;
        }
    });
    changed
}

fn header(ui: &mut Ui, state: &mut UiState, ctx: &Context) {
    let tokens = state.tokens;
    let wide = ui.available_width() >= 760.0;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let can_add = !state.soundboard.picker_busy;
        if accent_button(ui, &tokens, "Add sound", can_add) {
            spawn_sound_picker(state, ctx);
        }
        if stop_all_button(ui, &tokens) {
            state.send_engine(EngineCommand::StopAllSounds);
        }
        if wide {
            ui.add_space(16.0);
            sfx_sliders(ui, state, &tokens);
        }
    });
    if !wide {
        ui.horizontal(|ui| {
            sfx_sliders(ui, state, &tokens);
        });
    }
}

fn sfx_sliders(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens) {
    let mut changed = false;
    let slot_w = ((ui.available_width() - 24.0) * 0.5).clamp(170.0, 260.0);
    ui.allocate_ui(vec2(slot_w, 34.0), |ui| {
        changed |= volume_row(ui, tokens, "Ears", &mut state.config.mixer.sfx_monitor);
    });
    ui.allocate_ui(vec2(slot_w, 34.0), |ui| {
        changed |= volume_row(ui, tokens, "Mic", &mut state.config.mixer.sfx_virtual);
    });
    if changed {
        state.send_engine(EngineCommand::SetMixerGains(state.config.mixer));
        state.mark_config_dirty();
    }
}

fn notices(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    let mut lines: Vec<String> = Vec::new();
    for entry in &state.config.soundboard {
        if let Some(message) = state.soundboard.errors.get(&entry.id) {
            lines.push(format!("{}: {message}", entry.name));
        }
    }
    if let Some(notice) = state.soundboard.notice.as_ref() {
        lines.push(notice.clone());
    }
    if lines.is_empty() {
        return;
    }

    let full_w = ui.available_width();
    let mut dismiss = false;
    Frame::new()
        .fill(tokens.red_soft)
        .stroke(Stroke::new(1.0, tokens.red))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width((full_w - 26.0).max(200.0));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((full_w - 26.0 - 90.0).max(120.0));
                    for line in &lines {
                        ui.label(
                            RichText::new(line.as_str())
                                .font(font_medium(12.5))
                                .color(tokens.fg),
                        );
                    }
                });
                if ghost_button_styled(ui, &tokens, "Dismiss", false) {
                    dismiss = true;
                }
            });
        });
    if dismiss {
        state.soundboard.errors.clear();
        state.soundboard.notice = None;
    }
}

fn empty_state(ui: &mut Ui, state: &mut UiState, ctx: &Context) {
    let tokens = state.tokens;
    let full_w = ui.available_width();
    card_frame(&tokens).show(ui, |ui| {
        ui.set_width((full_w - 34.0).max(200.0));
        ui.label(
            RichText::new("No sounds yet")
                .font(font_semibold(14.0))
                .color(tokens.fg),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Add wav, mp3, ogg or flac files, up to 60 seconds each. Click a tile to play it for Discord and your headphones.",
            )
            .font(font_regular(13.0))
            .color(tokens.muted),
        );
        ui.add_space(12.0);
        if accent_button(ui, &tokens, "Add sound", !state.soundboard.picker_busy) {
            spawn_sound_picker(state, ctx);
        }
    });
}

fn grid(ui: &mut Ui, state: &mut UiState, ctx: &Context) {
    let tokens = state.tokens;
    let avail = ui.available_width().floor();
    let columns = (((avail + TILE_GAP) / (MIN_TILE_W + TILE_GAP)).floor() as usize).max(1);
    let tile_w = ((avail - TILE_GAP * (columns - 1) as f32) / columns as f32).floor();
    let count = state.config.soundboard.len();
    let rows = count.div_ceil(columns);
    let total_h = rows as f32 * TILE_H + rows.saturating_sub(1) as f32 * TILE_GAP;
    let (area, _) = ui.allocate_exact_size(vec2(avail, total_h), Sense::hover());

    let images: Vec<String> = state
        .config
        .soundboard
        .iter()
        .filter_map(|entry| entry.image.clone())
        .collect();
    for file in &images {
        state.soundboard.ensure_thumb(ctx, file);
    }

    let mut pending: Option<TileAction> = None;
    for (index, entry) in state.config.soundboard.iter().enumerate() {
        let row = index / columns;
        let col = index % columns;
        let min = pos2(
            area.left() + col as f32 * (tile_w + TILE_GAP),
            area.top() + row as f32 * (TILE_H + TILE_GAP),
        );
        let rect = Rect::from_min_size(min, vec2(tile_w, TILE_H));
        let view = TileView {
            tokens,
            thumb: entry
                .image
                .as_deref()
                .and_then(|file| texture_of(&state.soundboard.thumbs, file)),
            playing: state.telemetry.is_sound_playing(entry.key()),
            recording: state.recording_sound.as_deref() == Some(entry.id.as_str()),
            has_error: state.soundboard.errors.contains_key(&entry.id),
            shortcut: state
                .config
                .shortcuts
                .sound_bindings
                .get(&entry.id)
                .map(|combo| combo.display_string()),
        };
        let rename = match state.soundboard.renaming.as_mut() {
            Some((id, buffer)) if *id == entry.id => Some(buffer),
            _ => None,
        };
        if let Some(action) = draw_tile(ui, &view, entry, rect, rename) {
            pending = Some(action);
        }
    }

    if let Some(action) = pending {
        apply_action(state, ctx, action);
    }
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let ctx = ui.ctx().clone();
    poll_messages(&ctx, state);
    poll_in_window_key_fallback(ui, state);

    header(ui, state, &ctx);
    notices(ui, state);

    if let Some(notice) = state.shortcut_conflict_notice.clone() {
        let tokens = state.tokens;
        let full_w = ui.available_width();
        Frame::new()
            .fill(tokens.amber_soft)
            .stroke(Stroke::new(1.0, tokens.amber))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width((full_w - 26.0).max(200.0));
                ui.label(
                    RichText::new(notice)
                        .font(font_medium(12.5))
                        .color(tokens.fg),
                );
            });
    }

    if state.config.soundboard.is_empty() {
        empty_state(ui, state, &ctx);
        return;
    }

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            grid(ui, state, &ctx);
        });
}

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Key, Layout, Margin, Pos2, Rect,
    ResizeDirection, RichText, Sense, Stroke, StrokeKind, Vec2, ViewportCommand, WindowLevel,
};

use crate::config::{
    format_short_countdown, gemini_tier_presets, safe_ratio, AppConfig, LinkCategory, ProductLink,
};
use crate::devtools::{self, DevSnippet};
use crate::parsers::parse_gemini_plan_clipboard;
use crate::telemetry::{
    self, format_reset_eta, AgyLiveState, ColabLiveState, GcloudState, ServiceStatus,
    TelemetrySnapshot,
};
use crate::theme::{
    apply_theme, card_frame, card_frame_accent, draw_brand_star, draw_color_dot, draw_progress_bar,
    draw_radial_gauge, draw_resize_grip, icon_button, paint_icon, parse_hex_color, pill_badge,
    Icon, Palette,
};

const COMPACT_SIZE: Vec2 = Vec2::new(440.0, 420.0);
const EXPANDED_SIZE: Vec2 = Vec2::new(440.0, 760.0);
const GCLOUD_INSTALL_URL: &str = "https://cloud.google.com/sdk/docs/install";
const GEMINI_WEB_URL: &str = "https://gemini.google.com";
const AI_STUDIO_URL: &str = "https://aistudio.google.com";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainTab {
    Hub,
    Toolkit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CategoryFilter {
    All,
    Category(LinkCategory),
}

impl CategoryFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Category(c) => c.label(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Quotas,
    Links,
}

#[derive(Debug, Clone)]
struct Toast {
    message: String,
    expires_at: Instant,
}

#[derive(Debug, Clone)]
struct NewLinkDraft {
    name: String,
    subtitle: String,
    url: String,
    category: LinkCategory,
    accent_hex: String,
    pinned: bool,
}

impl Default for NewLinkDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            subtitle: String::new(),
            url: "https://".to_string(),
            category: LinkCategory::Custom,
            accent_hex: "#4E8DF5".to_string(),
            pinned: true,
        }
    }
}

#[derive(Debug, Clone)]
enum PaletteAction {
    OpenLink { name: String, url: String },
    SwitchProject { binary_path: String, project_id: String },
    CopySnippet { label: String, command: String },
    RefreshNow,
    ToggleCompact,
    TogglePin,
    ToggleTheme,
    OpenSettings,
    SwitchTab(MainTab),
    StopAllColabVms(String),
}

#[derive(Debug, Clone)]
struct PaletteEntry {
    title: String,
    subtitle: String,
    category: &'static str,
    accent: Color32,
    icon: Icon,
    action: PaletteAction,
}

pub struct LuminaApp {
    config: AppConfig,
    telemetry: TelemetrySnapshot,
    telemetry_rx: Option<Receiver<TelemetrySnapshot>>,
    auth_rx: Option<Receiver<Result<String, String>>>,
    auth_busy: bool,
    active_tab: MainTab,
    search_query: String,
    category_filter: CategoryFilter,
    show_settings: bool,
    settings_tab: SettingsTab,
    edit_draft: AppConfig,
    new_link: NewLinkDraft,
    show_palette: bool,
    palette_query: String,
    palette_selected: usize,
    palette_just_opened: bool,
    toast: Option<Toast>,
    copied_snippet: Option<(String, Instant)>,
    scratchpad_dirty_since: Option<Instant>,
    last_refresh_started: Instant,
    initialized_window: bool,
    focus_search_requested: bool,
}

impl LuminaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        apply_theme(&cc.egui_ctx, config.dark_mode);
        let rx = telemetry::spawn_refresh(
            cc.egui_ctx.clone(),
            config.gcloud_path.clone(),
            config.agy_path.clone(),
        );
        let edit_draft = config.clone();

        Self {
            config,
            telemetry: TelemetrySnapshot::default(),
            telemetry_rx: Some(rx),
            auth_rx: None,
            auth_busy: false,
            active_tab: MainTab::Hub,
            search_query: String::new(),
            category_filter: CategoryFilter::All,
            show_settings: false,
            settings_tab: SettingsTab::Quotas,
            edit_draft,
            new_link: NewLinkDraft::default(),
            show_palette: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_just_opened: false,
            toast: None,
            copied_snippet: None,
            scratchpad_dirty_since: None,
            last_refresh_started: Instant::now(),
            initialized_window: false,
            focus_search_requested: false,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(Toast {
            message: msg.into(),
            expires_at: Instant::now() + Duration::from_secs(3),
        });
    }

    fn trigger_refresh(&mut self, ctx: &egui::Context) {
        self.telemetry.gcp_status = ServiceStatus::Checking;
        self.last_refresh_started = Instant::now();
        self.telemetry_rx = Some(telemetry::spawn_refresh(
            ctx.clone(),
            self.config.gcloud_path.clone(),
            self.config.agy_path.clone(),
        ));
    }

    fn active_project(&self) -> Option<&str> {
        match &self.telemetry.gcloud {
            GcloudState::Authenticated { project, .. } => project.as_deref(),
            _ => None,
        }
    }

    fn active_account(&self) -> Option<&str> {
        match &self.telemetry.gcloud {
            GcloudState::Authenticated { account, .. } => Some(account.as_str()),
            _ => None,
        }
    }

    fn open_url(&mut self, name: &str, url: &str) {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            self.show_toast("URL is empty");
            return;
        }
        match open::that(trimmed) {
            Ok(()) => self.show_toast(format!("Opened {name}")),
            Err(err) => self.show_toast(format!("Failed to open {name}: {err}")),
        }
    }

    fn save_config(&mut self, silent: bool) {
        match self.config.save() {
            Ok(_) => {
                if !silent {
                    self.show_toast("Saved configuration");
                }
            }
            Err(err) => self.show_toast(err),
        }
    }

    fn sync_window_flags(&mut self, ctx: &egui::Context) {
        if self.initialized_window {
            return;
        }
        self.initialized_window = true;
        let level = if self.config.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        if self.config.compact_mode {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(COMPACT_SIZE));
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        let mut disconnect_telemetry = false;
        if let Some(rx) = &self.telemetry_rx {
            loop {
                match rx.try_recv() {
                    Ok(snapshot) => self.telemetry = snapshot,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnect_telemetry = true;
                        break;
                    }
                }
            }
        }
        if disconnect_telemetry {
            self.telemetry_rx = None;
        }

        if let Some(rx) = &self.auth_rx {
            if let Ok(result) = rx.try_recv() {
                self.auth_rx = None;
                self.auth_busy = false;
                match result {
                    Ok(msg) => {
                        self.show_toast(msg);
                        self.trigger_refresh(ctx);
                    }
                    Err(err) => self.show_toast(err),
                }
            }
        }

        // Persist scratchpad edits after brief debounce so typing stays smooth
        if let Some(dirty_at) = self.scratchpad_dirty_since {
            if dirty_at.elapsed() >= Duration::from_millis(800) {
                self.scratchpad_dirty_since = None;
                self.save_config(true);
            } else {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
        }

        // Clear copied-snippet checkmark after 2s
        if let Some((_, expires)) = &self.copied_snippet {
            if Instant::now() >= *expires {
                self.copied_snippet = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }

        // Periodic auto-refresh
        if self.config.auto_refresh_secs > 0 {
            let interval = Duration::from_secs(self.config.auto_refresh_secs);
            let elapsed = self.last_refresh_started.elapsed();
            if elapsed >= interval && self.telemetry_rx.is_none() {
                self.trigger_refresh(ctx);
            } else if let Some(rem) = interval.checked_sub(elapsed) {
                ctx.request_repaint_after(rem.min(Duration::from_secs(30)));
            }
        }

        // Repaint to expire active toast cleanly
        if let Some(toast) = &self.toast {
            if let Some(rem) = toast.expires_at.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(rem + Duration::from_millis(50));
            }
        }
    }

    fn open_command_palette(&mut self) {
        self.show_settings = false;
        self.show_palette = true;
        self.palette_query.clear();
        self.palette_selected = 0;
        self.palette_just_opened = true;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let cmd_k = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K));
        if cmd_k {
            if self.show_palette {
                self.show_palette = false;
            } else {
                self.open_command_palette();
            }
            return;
        }

        if self.show_palette {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.show_palette = false;
            }
            return;
        }

        if self.show_settings {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.show_settings = false;
            }
            return;
        }

        let slash = ctx.input(|i| i.key_pressed(Key::Slash) && !i.modifiers.any());
        if slash && !ctx.wants_keyboard_input() {
            if self.config.compact_mode {
                self.toggle_compact_mode(ctx);
            }
            self.active_tab = MainTab::Hub;
            self.focus_search_requested = true;
        }
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if esc && !self.search_query.is_empty() {
            self.search_query.clear();
        }
    }

    fn handle_window_resize(&self, ctx: &egui::Context) {
        if self.show_settings || self.show_palette {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let screen = ctx.screen_rect();
        if !screen.contains(pos) {
            return;
        }

        let edge = 6.0_f32;
        let corner = 14.0_f32;
        let ne_corner = 4.0_f32;

        let left_e = pos.x - screen.min.x <= edge;
        let right_e = screen.max.x - pos.x <= edge;
        let top_e = pos.y - screen.min.y <= edge;
        let bottom_e = screen.max.y - pos.y <= edge;

        let left_c = pos.x - screen.min.x <= corner;
        let right_c = screen.max.x - pos.x <= corner;
        let top_c = pos.y - screen.min.y <= corner;
        let bottom_c = screen.max.y - pos.y <= corner;

        let ne_hit =
            (screen.max.x - pos.x <= ne_corner) && (pos.y - screen.min.y <= ne_corner);

        let dir = if right_c && bottom_c {
            Some(ResizeDirection::SouthEast)
        } else if left_c && bottom_c {
            Some(ResizeDirection::SouthWest)
        } else if left_c && top_c {
            Some(ResizeDirection::NorthWest)
        } else if ne_hit {
            Some(ResizeDirection::NorthEast)
        } else if right_e {
            Some(ResizeDirection::East)
        } else if left_e {
            Some(ResizeDirection::West)
        } else if bottom_e {
            Some(ResizeDirection::South)
        } else if top_e {
            Some(ResizeDirection::North)
        } else {
            None
        };

        if let Some(dir) = dir {
            let cursor = match dir {
                ResizeDirection::SouthEast | ResizeDirection::NorthWest => CursorIcon::ResizeNwSe,
                ResizeDirection::SouthWest | ResizeDirection::NorthEast => CursorIcon::ResizeNeSw,
                ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
                ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
            };
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn toggle_compact_mode(&mut self, ctx: &egui::Context) {
        self.config.compact_mode = !self.config.compact_mode;
        let target = if self.config.compact_mode {
            COMPACT_SIZE
        } else {
            EXPANDED_SIZE
        };
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(target));
        self.save_config(true);
    }

    fn toggle_always_on_top(&mut self, ctx: &egui::Context) {
        self.config.always_on_top = !self.config.always_on_top;
        let level = if self.config.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        self.save_config(true);
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.config.dark_mode = !self.config.dark_mode;
        apply_theme(ctx, self.config.dark_mode);
        self.save_config(true);
    }

    fn next_refresh_summary(&self) -> String {
        if self.config.auto_refresh_secs == 0 {
            return format!("Refresh now (last: {} · auto off)", self.telemetry.last_updated);
        }
        let interval = Duration::from_secs(self.config.auto_refresh_secs);
        let rem = interval
            .checked_sub(self.last_refresh_started.elapsed())
            .unwrap_or_default()
            .as_secs();
        let next = if rem >= 60 {
            format!("{}m {}s", rem / 60, rem % 60)
        } else {
            format!("{rem}s")
        };
        format!(
            "Refresh telemetry (last: {} · next in {next})",
            self.telemetry.last_updated
        )
    }

    fn draw_title_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let bar_frame = egui::Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(10, 6));

        bar_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Left brand area (draggable, no buttons inside)
                let brand_resp = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (mark_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    draw_brand_star(
                        ui.painter(),
                        mark_rect.center(),
                        7.5,
                        p.gemini_blue,
                        p.violet,
                    );
                    ui.label(
                        RichText::new("Lumina")
                            .size(14.5)
                            .strong()
                            .color(p.text_primary),
                    );

                    let status_color = match self.telemetry.gcp_status {
                        ServiceStatus::Operational => p.emerald,
                        ServiceStatus::ActiveIncidents(_) => p.amber,
                        ServiceStatus::Checking => p.gemini_blue,
                        ServiceStatus::Offline => p.rose,
                    };
                    let (dot_rect, dot_resp) =
                        ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                    draw_color_dot(ui.painter(), dot_rect.center(), 3.0, status_color);
                    dot_resp.on_hover_text(format!(
                        "{} · Synced {}",
                        self.telemetry.gcp_status.label(),
                        self.telemetry.last_updated
                    ));
                });

                let left_drag = ui.interact(
                    brand_resp.response.rect,
                    ui.id().with("brand_drag"),
                    Sense::click_and_drag(),
                );
                if left_drag.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if left_drag.double_clicked() {
                    self.toggle_compact_mode(ctx);
                }
                if left_drag.hovered() {
                    ctx.set_cursor_icon(CursorIcon::Grab);
                }

                // Right-aligned crisp vector controls + Command Palette pill + middle drag spacer
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.5;

                    if icon_button(ui, Icon::Close, "Close Lumina", p.rose, false, p).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    if icon_button(ui, Icon::Minimize, "Minimize", p.text_muted, false, p)
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    if icon_button(
                        ui,
                        Icon::Settings,
                        "Settings (Quotas, Auto-Refresh, CLI paths & Links)",
                        if self.show_settings {
                            p.gemini_blue
                        } else {
                            p.text_muted
                        },
                        self.show_settings,
                        p,
                    )
                    .clicked()
                    {
                        self.show_settings = !self.show_settings;
                        if self.show_settings {
                            self.show_palette = false;
                            self.edit_draft = self.config.clone();
                            self.settings_tab = SettingsTab::Quotas;
                        }
                    }

                    let theme_icon = if self.config.dark_mode {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    };
                    if icon_button(
                        ui,
                        theme_icon,
                        "Toggle Obsidian Dark / Frost Light",
                        p.text_muted,
                        false,
                        p,
                    )
                    .clicked()
                    {
                        self.toggle_theme(ctx);
                    }

                    let (mode_icon, mode_tip) = if self.config.compact_mode {
                        (Icon::Expand, "Expand full dashboard")
                    } else {
                        (Icon::Collapse, "Compact widget mode")
                    };
                    if icon_button(ui, mode_icon, mode_tip, p.text_muted, false, p).clicked() {
                        self.toggle_compact_mode(ctx);
                    }

                    if icon_button(
                        ui,
                        Icon::Pin,
                        "Toggle always-on-top",
                        if self.config.always_on_top {
                            p.amber
                        } else {
                            p.text_muted
                        },
                        self.config.always_on_top,
                        p,
                    )
                    .clicked()
                    {
                        self.toggle_always_on_top(ctx);
                    }

                    let refresh_tip = self.next_refresh_summary();
                    if icon_button(ui, Icon::Refresh, &refresh_tip, p.gemini_blue, false, p)
                        .clicked()
                    {
                        self.trigger_refresh(ctx);
                        self.show_toast("Refreshing live quotas, Colab & environment...");
                    }

                    // Sleek Ctrl+K Command Palette trigger pill (adapts when very narrow)
                    let avail = ui.available_width();
                    if avail >= 66.0 {
                        if command_palette_pill(ui, self.show_palette, p)
                            .on_hover_text("Open Command Palette (Ctrl+K)")
                            .clicked()
                        {
                            if self.show_palette {
                                self.show_palette = false;
                            } else {
                                self.open_command_palette();
                            }
                        }
                    } else if avail >= 28.0
                        && icon_button(
                            ui,
                            Icon::Command,
                            "Open Command Palette (Ctrl+K)",
                            p.gemini_blue,
                            self.show_palette,
                            p,
                        )
                        .clicked()
                    {
                        if self.show_palette {
                            self.show_palette = false;
                        } else {
                            self.open_command_palette();
                        }
                    }

                    // Middle empty gap serves as a drag handle without overlapping any button
                    let spacer_w = ui.available_width().max(0.0);
                    if spacer_w > 4.0 {
                        let (_, spacer_resp) = ui.allocate_exact_size(
                            Vec2::new(spacer_w, 24.0),
                            Sense::click_and_drag(),
                        );
                        if spacer_resp.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                        if spacer_resp.double_clicked() {
                            self.toggle_compact_mode(ctx);
                        }
                        if spacer_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::Grab);
                        }
                    }
                });
            });
        });
    }

    fn gcloud_binary_path(&self) -> Option<String> {
        match &self.telemetry.gcloud {
            GcloudState::NotAuthenticated { binary_path }
            | GcloudState::Authenticated { binary_path, .. } => Some(binary_path.clone()),
            _ => telemetry::find_gcloud_binary(&self.config.gcloud_path)
                .map(|p| p.display().to_string()),
        }
    }

    fn apply_pasted_gemini(
        target: &mut crate::config::GeminiSubConfig,
        text: &str,
    ) -> Result<String, String> {
        let parsed = parse_gemini_plan_clipboard(text).ok_or_else(|| {
            "No Google AI plan found in clipboard — copy text from one.google.com/ai first."
                .to_string()
        })?;
        target.configured = true;
        target.plan_name = parsed.plan_name.clone();
        if let Some(rem) = parsed.credits_remaining {
            target.ai_credits_remaining = rem;
        }
        if let Some(tot) = parsed.credits_total {
            target.ai_credits_total = tot;
        } else if let Some(preset) = gemini_tier_presets()
            .iter()
            .find(|pr| pr.name == parsed.plan_name)
        {
            if target.ai_credits_total <= 0.0 {
                target.ai_credits_total = preset.monthly_credits;
            }
            if target.notes.trim().is_empty() {
                target.notes = preset.notes.to_string();
            }
        }
        Ok(format!("Synced plan: {}", parsed.plan_name))
    }

    fn open_settings_on_quotas(&mut self) {
        self.edit_draft = self.config.clone();
        self.settings_tab = SettingsTab::Quotas;
        self.show_settings = true;
    }

    fn draw_hero_cards(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        self.draw_antigravity_card(ctx, ui, p);
        ui.add_space(6.0);
        self.draw_colab_card(ctx, ui, p);
    }

    fn draw_antigravity_card(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let gemini = self.config.gemini.clone();
        let agy_state = self.telemetry.agy.clone();
        let mut trigger_agy_login: Option<String> = None;
        let mut trigger_paste_gemini = false;

        card_frame_accent(ui, p, Some(p.gemini_blue), |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ic_r, Icon::Sparkles, p.gemini_blue);

                ui.label(
                    RichText::new("Antigravity & Gemini")
                        .size(13.0)
                        .strong()
                        .color(p.text_primary),
                );

                match &agy_state {
                    AgyLiveState::Connected(info) => {
                        pill_badge(ui, "LIVE · agy", p.emerald);
                        if gemini.configured && !gemini.plan_name.trim().is_empty() {
                            pill_badge(ui, &gemini.plan_name, p.gemini_blue);
                        } else if info.paid_models_unlocked {
                            pill_badge(ui, "Paid AI Plan", p.gemini_blue);
                        } else {
                            pill_badge(ui, "Free / Starter", p.text_muted);
                        }
                    }
                    _ if gemini.configured && !gemini.plan_name.trim().is_empty() => {
                        pill_badge(ui, &gemini.plan_name, p.gemini_blue);
                    }
                    _ => {}
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if action_link_btn(ui, "Manage", p.gemini_blue, p).clicked() {
                        self.open_url("Gemini Subscription", &gemini.manage_url);
                    }
                    if mini_icon_btn(
                        ui,
                        Icon::Edit,
                        "Configure Gemini & agy Settings",
                        p.text_muted,
                        p,
                    )
                    .clicked()
                    {
                        self.open_settings_on_quotas();
                    }
                });
            });

            ui.add_space(6.0);
            match &agy_state {
                AgyLiveState::Connected(info) => {
                    for (idx, group) in info.groups.iter().enumerate() {
                        let short_name = if group.name.contains("Claude") {
                            "Claude & GPT"
                        } else {
                            group.name.as_str()
                        };

                        let bucket_5h = group.buckets.iter().find(|b| b.window == "5h");
                        let bucket_wk = group.buckets.iter().find(|b| b.window == "weekly");
                        let primary = bucket_wk.or_else(|| group.buckets.first());
                        let frac = primary.map(|b| b.remaining_fraction).unwrap_or(1.0);

                        let base_color = if idx == 0 { p.gemini_blue } else { p.teal };
                        let bar_color = if frac < 0.10 {
                            p.rose
                        } else if frac < 0.25 {
                            p.amber
                        } else {
                            base_color
                        };

                        let mut summary_parts = Vec::new();
                        if let Some(b) = bucket_5h {
                            let pct = (b.remaining_fraction * 100.0).round() as u32;
                            if let Some(rt) = &b.reset_time {
                                summary_parts.push(format!("5h {pct}% ({})", format_reset_eta(rt)));
                            } else {
                                summary_parts.push(format!("5h {pct}%"));
                            }
                        }
                        if let Some(b) = bucket_wk {
                            let pct = (b.remaining_fraction * 100.0).round() as u32;
                            if let Some(rt) = &b.reset_time {
                                summary_parts.push(format!("Wk {pct}% ({})", format_reset_eta(rt)));
                            } else {
                                summary_parts.push(format!("Wk {pct}%"));
                            }
                        }
                        let summary_text = summary_parts.join(" · ");
                        let tooltip = if group.description.is_empty() {
                            group.name.clone()
                        } else {
                            group.description.clone()
                        };

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(short_name)
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_primary),
                            )
                            .on_hover_text(&tooltip);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(summary_text)
                                        .size(10.5)
                                        .color(if frac < 0.25 {
                                            bar_color
                                        } else {
                                            p.text_muted
                                        }),
                                )
                                .on_hover_text(&tooltip);
                            });
                        });
                        draw_progress_bar(ui, frac, bar_color, p.track, 6.5);
                        ui.add_space(4.0);
                    }

                    if gemini.configured && gemini.ai_credits_total > 0.0 {
                        let ratio =
                            safe_ratio(gemini.ai_credits_remaining, gemini.ai_credits_total);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Flow / Whisk / Veo Credits: {:.0} / {:.0}",
                                    gemini.ai_credits_remaining, gemini.ai_credits_total
                                ))
                                .size(11.0)
                                .color(p.text_secondary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if !gemini.renews_on.trim().is_empty() {
                                    ui.label(
                                        RichText::new(format_short_countdown(
                                            &gemini.renews_on,
                                            "Renews",
                                        ))
                                        .size(10.5)
                                        .color(p.violet),
                                    );
                                }
                            });
                        });
                        draw_progress_bar(ui, ratio, p.violet, p.track, 6.0);
                    } else if !self.config.compact_mode {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                            if let Some(acct) = &info.account {
                                ui.label(
                                    RichText::new(format!("agy: {acct}"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                            }
                            if self.telemetry.gemini_api_key_set {
                                pill_badge(ui, "API Key Env", p.emerald);
                            }
                            if self.telemetry.vertex_ai_enabled {
                                pill_badge(ui, "Vertex AI", p.teal);
                            }
                            if self.telemetry.gemini_api_enabled {
                                pill_badge(ui, "Gemini API", p.violet);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if pill_text_btn(ui, "Set Tier", p.gemini_blue, p).clicked() {
                                    self.open_settings_on_quotas();
                                }
                                if pill_text_btn(ui, "Paste Sync", p.violet, p).clicked() {
                                    trigger_paste_gemini = true;
                                }
                            });
                        });
                    }
                }
                AgyLiveState::NotAuthenticated { binary_path } => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Antigravity CLI detected — sign in for live quotas.")
                                .size(11.0)
                                .color(p.text_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.auth_busy {
                                pill_badge(ui, "Signing in...", p.amber);
                            } else if primary_icon_text_btn(
                                ui,
                                Icon::SignIn,
                                "Sign in (agy)",
                                p.gemini_blue,
                            )
                            .clicked()
                            {
                                trigger_agy_login = Some(binary_path.clone());
                            }
                        });
                    });
                }
                AgyLiveState::Checking => {
                    ui.label(
                        RichText::new("Syncing live Antigravity (agy) model quotas...")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                }
                AgyLiveState::NotInstalled | AgyLiveState::Error { .. } => {
                    let msg = match &agy_state {
                        AgyLiveState::Error { message, .. } => message.as_str(),
                        _ => "agy CLI not found — paste from Google One or pick a plan.",
                    };
                    if gemini.configured && gemini.ai_credits_total > 0.0 {
                        let ratio =
                            safe_ratio(gemini.ai_credits_remaining, gemini.ai_credits_total);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Flow / Whisk / Veo Credits: {:.0} / {:.0}",
                                    gemini.ai_credits_remaining, gemini.ai_credits_total
                                ))
                                .size(11.5)
                                .color(p.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                pill_badge(ui, "Manual", p.text_muted);
                            });
                        });
                        ui.add_space(3.0);
                        draw_progress_bar(ui, ratio, p.violet, p.track, 6.5);
                    } else {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(msg).size(10.5).color(p.text_muted),
                                )
                                .truncate(),
                            )
                            .on_hover_text(msg);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if pill_text_btn(ui, "Select Plan", p.gemini_blue, p).clicked() {
                                    self.open_settings_on_quotas();
                                }
                                if pill_text_btn(ui, "Paste Sync", p.violet, p).clicked() {
                                    trigger_paste_gemini = true;
                                }
                            });
                        });
                    }
                }
            }
        });

        if let Some(bin) = trigger_agy_login {
            self.auth_busy = true;
            self.auth_rx = Some(telemetry::spawn_agy_login(ctx.clone(), bin));
            self.show_toast("Opening browser to sign in with Antigravity (agy)...");
        }
        if trigger_paste_gemini {
            match read_clipboard_text()
                .and_then(|txt| Self::apply_pasted_gemini(&mut self.config.gemini, &txt))
            {
                Ok(msg) => {
                    self.save_config(true);
                    self.show_toast(msg);
                }
                Err(err) => self.show_toast(err),
            }
        }
    }

    fn draw_colab_card(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let colab_cfg = self.config.colab.clone();
        let colab_live = self.telemetry.colab.clone();
        let colab_cli = self.telemetry.colab_cli_path.clone();
        let gcloud_bin = self.gcloud_binary_path();
        let accent = p.orange;

        let mut trigger_colab_connect = false;
        let mut trigger_stop_all: Option<String> = None;

        let is_live = matches!(colab_live, ColabLiveState::Connected(_));
        let cap = match &colab_live {
            ColabLiveState::Connected(info) => {
                colab_cfg.total_units.max(info.current_balance).max(100.0)
            }
            _ => colab_cfg.total_units.max(100.0),
        };
        let ratio = match &colab_live {
            ColabLiveState::Connected(info) => safe_ratio(info.current_balance, cap),
            _ if colab_cfg.manual_override => {
                safe_ratio(colab_cfg.remaining_units, colab_cfg.total_units)
            }
            _ => 0.0,
        };
        let pct = (ratio * 100.0).round() as u32;

        card_frame_accent(ui, p, Some(accent), |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ic_r, Icon::Cpu, accent);

                ui.label(
                    RichText::new("Google Colab Compute")
                        .size(13.0)
                        .strong()
                        .color(p.text_primary),
                );
                if let ColabLiveState::Connected(info) = &colab_live {
                    pill_badge(ui, "LIVE", p.emerald);
                    if let Some(tier) = &info.subscription_tier {
                        pill_badge(ui, tier, accent);
                    }
                } else if colab_cfg.manual_override {
                    pill_badge(ui, "Manual", p.text_muted);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if action_link_btn(ui, "Open", accent, p).clicked() {
                        self.open_url("Google Colab", &colab_cfg.url);
                    }
                    if mini_icon_btn(ui, Icon::Edit, "Colab settings & cap", p.text_muted, p)
                        .clicked()
                    {
                        self.open_settings_on_quotas();
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                let center_lbl = if is_live || colab_cfg.manual_override {
                    format!("{pct}%")
                } else {
                    "--".to_string()
                };
                draw_radial_gauge(ui, 72.0, ratio, accent, p, &center_lbl, "CU");

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    match &colab_live {
                        ColabLiveState::Connected(info) => {
                            let active_burn = info.assignments_count > 0
                                || info.consumption_rate_hourly > 0.0;

                            // Balance headline + Stop All VMs CTA when active
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{:.2} CU", info.current_balance))
                                        .size(18.5)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    RichText::new(format!("/ {:.0} cap", cap))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );

                                if info.assignments_count > 0 {
                                    if let Some(bin) = &colab_cli {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if self.auth_busy {
                                                pill_badge(ui, "Stopping...", p.amber);
                                            } else if stop_vms_btn(ui, p).clicked() {
                                                trigger_stop_all = Some(bin.clone());
                                            }
                                        });
                                    }
                                }
                            });

                            // Burn rate & estimated hours remaining
                            if active_burn {
                                let eta_str = if info.consumption_rate_hourly > 0.0 {
                                    let hrs = info.current_balance / info.consumption_rate_hourly;
                                    format!(" · ~{hrs:.1}h left")
                                } else {
                                    String::new()
                                };
                                let vm_label = if info.assignments_count == 1 {
                                    "1 VM"
                                } else {
                                    "VMs"
                                };
                                let count_part = if info.assignments_count == 1 {
                                    vm_label.to_string()
                                } else {
                                    format!("{} {vm_label}", info.assignments_count)
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (dr, _) =
                                        ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                    draw_color_dot(ui.painter(), dr.center(), 2.8, p.amber);
                                    ui.label(
                                        RichText::new(format!(
                                            "Active · {:.2} CU/hr · {count_part}{eta_str}",
                                            info.consumption_rate_hourly
                                        ))
                                        .size(11.0)
                                        .strong()
                                        .color(p.amber),
                                    );
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (ic, _) =
                                        ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                                    paint_icon(ui.painter(), ic, Icon::Check, p.emerald);
                                    ui.label(
                                        RichText::new("Idle · 0 active VMs · 0.00 CU/hr")
                                            .size(11.0)
                                            .color(p.text_muted),
                                    );
                                });
                            }

                            // Color-coded eligible GPU / TPU chips
                            if !info.eligible_gpus.is_empty() || !info.eligible_tpus.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                    for gpu in &info.eligible_gpus {
                                        let chip_color = gpu_chip_color(gpu, p);
                                        pill_badge(ui, gpu, chip_color);
                                    }
                                    for tpu in &info.eligible_tpus {
                                        pill_badge(ui, tpu, p.amber);
                                    }
                                });
                            } else {
                                ui.label(
                                    RichText::new("Standard CPU runtime tier")
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                            }
                        }
                        _ if colab_cfg.manual_override => {
                            ui.label(
                                RichText::new(format!("{:.1} CU", colab_cfg.remaining_units))
                                    .size(18.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            let sub = if colab_cfg.plan.trim().is_empty() {
                                format!("{:.0} CU reference cap", colab_cfg.total_units)
                            } else {
                                format!("{} · {:.0} CU cap", colab_cfg.plan, colab_cfg.total_units)
                            };
                            ui.label(RichText::new(sub).size(11.0).color(p.text_muted));
                            if !colab_cfg.renews_on.trim().is_empty() {
                                ui.label(
                                    RichText::new(format_short_countdown(
                                        &colab_cfg.renews_on,
                                        "Renews",
                                    ))
                                    .size(10.5)
                                    .color(accent),
                                );
                            }
                        }
                        ColabLiveState::Checking => {
                            ui.label(
                                RichText::new("Syncing live Colab CU...")
                                    .size(12.5)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new("Querying Colab compute balance & eligible GPUs")
                                    .size(10.5)
                                    .color(p.text_muted),
                            );
                        }
                        ColabLiveState::NeedsAuth => {
                            ui.label(
                                RichText::new("Connect Google Colab for live CU")
                                    .size(12.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new("Grants ADC OAuth scope for live balance & GPUs")
                                    .size(10.5)
                                    .color(p.text_muted),
                            );
                            if self.auth_busy {
                                pill_badge(ui, "Authorizing...", p.amber);
                            } else if gcloud_bin.is_some() {
                                if pill_text_btn(ui, "Connect Colab", accent, p).clicked() {
                                    trigger_colab_connect = true;
                                }
                            } else if pill_text_btn(ui, "Set Manual", accent, p).clicked() {
                                self.open_settings_on_quotas();
                            }
                        }
                        ColabLiveState::Error(err) => {
                            ui.label(
                                RichText::new("Colab telemetry unavailable")
                                    .size(12.0)
                                    .strong()
                                    .color(p.rose),
                            )
                            .on_hover_text(err);
                            ui.label(
                                RichText::new("Reconnect OAuth or click Refresh")
                                    .size(10.5)
                                    .color(p.text_muted),
                            );
                            if !self.auth_busy
                                && gcloud_bin.is_some()
                                && pill_text_btn(ui, "Connect Colab", accent, p).clicked()
                            {
                                trigger_colab_connect = true;
                            }
                        }
                    }
                });
            });
        });

        if trigger_colab_connect {
            if let Some(bin) = gcloud_bin {
                self.auth_busy = true;
                self.auth_rx = Some(telemetry::spawn_colab_adc_login(ctx.clone(), bin));
                self.show_toast("Opening browser to connect Google Colab...");
            }
        }
        if let Some(bin) = trigger_stop_all {
            self.auth_busy = true;
            self.auth_rx = Some(telemetry::spawn_colab_stop_all(ctx.clone(), bin));
            self.show_toast("Stopping all active Colab runtimes...");
        }
    }

    fn draw_tab_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let frame = egui::Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(3));

        frame.show(ui, |ui| {
            let total_w = ui.available_width();
            let gap = 4.0_f32;
            let btn_w = ((total_w - gap) * 0.5).max(80.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (tab, icon, label) in [
                    (MainTab::Hub, Icon::Bolt, "Hub"),
                    (MainTab::Toolkit, Icon::Terminal, "Toolkit"),
                ] {
                    let active = self.active_tab == tab;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(btn_w, 28.0), Sense::click());
                    if ui.is_rect_visible(rect) {
                        let hovered = resp.hovered();
                        let bg = if active {
                            p.gemini_blue.gamma_multiply(if p.dark { 0.22 } else { 0.14 })
                        } else if hovered {
                            p.card_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        let border = if active {
                            p.gemini_blue.gamma_multiply(0.65)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let fg = if active {
                            p.text_primary
                        } else if hovered {
                            p.text_secondary
                        } else {
                            p.text_muted
                        };
                        let ic_color = if active { p.gemini_blue } else { fg };

                        let painter = ui.painter();
                        painter.rect_filled(rect, CornerRadius::same(7), bg);
                        if active {
                            painter.rect_stroke(
                                rect,
                                CornerRadius::same(7),
                                Stroke::new(1.0_f32, border),
                                StrokeKind::Inside,
                            );
                        }
                        let font = egui::FontId::proportional(12.0);
                        let galley = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font, fg));
                        let group_w = 13.0 + 6.0 + galley.size().x;
                        let start_x = rect.center().x - group_w * 0.5;
                        let icon_rect = Rect::from_min_size(
                            Pos2::new(start_x, rect.center().y - 6.0),
                            Vec2::splat(12.0),
                        );
                        paint_icon(painter, icon_rect, icon, ic_color);
                        painter.galley(
                            Pos2::new(start_x + 18.0, rect.center().y - galley.size().y * 0.5),
                            galley,
                            fg,
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        self.active_tab = tab;
                    }
                }
            });
        });
    }

    fn draw_pinned_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let pinned: Vec<ProductLink> = self
            .config
            .links
            .iter()
            .filter(|l| l.pinned)
            .cloned()
            .collect();
        let active_proj = self.active_project().map(str::to_string);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Quick Launch")
                    .size(11.5)
                    .strong()
                    .color(p.text_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} pinned", pinned.len()))
                        .size(10.5)
                        .color(p.text_muted),
                );
            });
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if pinned.is_empty() {
                ui.label(
                    RichText::new("Star any product below for 1-click access.")
                        .size(11.0)
                        .color(p.text_muted),
                );
                return;
            }
            for item in pinned {
                let accent = parse_hex_color(&item.accent_hex);
                let resolved_url = devtools::project_aware_url(&item.url, active_proj.as_deref());
                let resp = quick_launch_pill(ui, &item.name, accent, p);
                if resp
                    .on_hover_text(format!("{}\n{}", item.subtitle, resolved_url))
                    .clicked()
                {
                    self.open_url(&item.name, &resolved_url);
                }
            }
        });
    }

    fn draw_cloud_and_local_strip(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let mut start_login: Option<(String, bool)> = None;
        let mut start_logout: Option<(String, String)> = None;
        let mut switch_project: Option<(String, String)> = None;
        let mut open_install = false;
        let mut open_settings_path = false;
        let mut copy_project: Option<String> = None;
        let mut jump_to_toolkit = false;

        card_frame_accent(ui, p, None, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("Google Cloud & Local AI")
                        .size(12.5)
                        .strong()
                        .color(p.text_primary),
                );

                let status_color = match self.telemetry.gcp_status {
                    ServiceStatus::Operational => p.emerald,
                    ServiceStatus::ActiveIncidents(_) => p.amber,
                    ServiceStatus::Checking => p.gemini_blue,
                    ServiceStatus::Offline => p.rose,
                };
                let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                draw_color_dot(ui.painter(), dot_r.center(), 2.8, status_color);
                ui.label(
                    RichText::new(self.telemetry.gcp_status.label())
                        .size(10.5)
                        .color(p.text_muted),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let sync_text = if self.telemetry.last_updated == "Syncing..." {
                        "Syncing...".to_string()
                    } else {
                        self.telemetry.last_updated.clone()
                    };
                    ui.label(
                        RichText::new(sync_text)
                            .size(10.0)
                            .color(p.text_muted),
                    );
                });
            });
            ui.add_space(4.0);

            match &self.telemetry.gcloud {
                GcloudState::Checking => {
                    ui.label(
                        RichText::new("Checking Google Cloud CLI & active credentials...")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                }
                GcloudState::NotInstalled => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("gcloud CLI not detected.")
                                .size(11.0)
                                .color(p.text_muted),
                        );
                        if action_link_btn(ui, "Install SDK", p.gemini_blue, p).clicked() {
                            open_install = true;
                        }
                        if pill_text_btn(ui, "Set Path", p.text_muted, p).clicked() {
                            open_settings_path = true;
                        }
                    });
                }
                GcloudState::NotAuthenticated { binary_path } => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Sign in to sync GCP account, projects & billing")
                                .size(11.0)
                                .color(p.text_muted),
                        )
                        .on_hover_text(format!("CLI: {binary_path}"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.auth_busy {
                                pill_badge(ui, "Waiting for browser...", p.amber);
                            } else if primary_icon_text_btn(
                                ui,
                                Icon::SignIn,
                                "Sign in",
                                p.gemini_blue,
                            )
                            .clicked()
                            {
                                start_login = Some((binary_path.clone(), false));
                            }
                        });
                    });
                }
                GcloudState::Authenticated {
                    binary_path,
                    account,
                    project,
                    projects,
                    billing_accounts,
                } => {
                    // Row 1: Account + Switch / Sign out
                    ui.horizontal(|ui| {
                        pill_badge(ui, account, p.teal);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if self.auth_busy {
                                pill_badge(ui, "Updating auth...", p.amber);
                            } else {
                                if mini_icon_btn(
                                    ui,
                                    Icon::SignOut,
                                    "Sign out of Google Cloud",
                                    p.rose,
                                    p,
                                )
                                .clicked()
                                {
                                    start_logout = Some((binary_path.clone(), account.clone()));
                                }
                                if pill_text_btn(ui, "Switch", p.text_muted, p)
                                    .on_hover_text("Sign in with another Google account")
                                    .clicked()
                                {
                                    start_login = Some((binary_path.clone(), true));
                                }
                            }
                        });
                    });

                    ui.add_space(4.0);

                    // Row 2: Project switcher + Copy + Active Billing
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);

                        if !projects.is_empty() {
                            let current_label = project.as_deref().unwrap_or("Select project");
                            let mut chosen = project.clone().unwrap_or_default();
                            egui::ComboBox::from_id_salt("gcp_project_picker")
                                .selected_text(
                                    RichText::new(current_label)
                                        .size(11.0)
                                        .color(p.gemini_blue),
                                )
                                .width(175.0)
                                .show_ui(ui, |ui| {
                                    for proj in projects {
                                        let label = if proj.name.is_empty()
                                            || proj.name == proj.project_id
                                        {
                                            proj.project_id.clone()
                                        } else {
                                            format!("{} ({})", proj.project_id, proj.name)
                                        };
                                        if ui
                                            .selectable_value(
                                                &mut chosen,
                                                proj.project_id.clone(),
                                                label,
                                            )
                                            .changed()
                                        {
                                            switch_project =
                                                Some((binary_path.clone(), chosen.clone()));
                                        }
                                    }
                                });
                        } else if let Some(proj) = project {
                            pill_badge(ui, proj, p.gemini_blue);
                        } else {
                            pill_badge(ui, "No active project", p.text_muted);
                        }

                        if let Some(proj) = project {
                            if mini_icon_btn(
                                ui,
                                Icon::Copy,
                                "Copy active GCP project ID",
                                p.gemini_blue,
                                p,
                            )
                            .clicked()
                            {
                                copy_project = Some(proj.clone());
                            }
                        }

                        if let Some(acct) = billing_accounts.iter().find(|b| b.open) {
                            let name = if acct.display_name.is_empty() {
                                "Billing Active"
                            } else {
                                acct.display_name.as_str()
                            };
                            pill_badge(ui, name, p.emerald);
                        }
                    });
                }
            }

            // Local AI & Dev Environment live badges strip
            let env = &self.telemetry.local_env;
            let has_local_signals = env.ollama_models.is_some()
                || env.lm_studio_running
                || !env.api_keys.is_empty()
                || !env.installed_clis.is_empty();

            if has_local_signals {
                ui.add_space(5.0);
                let div_rect = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover()).0;
                ui.painter().line_segment(
                    [div_rect.left_center(), div_rect.right_center()],
                    Stroke::new(1.0_f32, p.border_subtle),
                );
                ui.add_space(5.0);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                    if let Some(models) = &env.ollama_models {
                        let lbl = format!("Ollama ({})", models.len());
                        let tip = if models.is_empty() {
                            "Ollama running (no models pulled)".to_string()
                        } else {
                            format!("Ollama models: {}", models.join(", "))
                        };
                        let resp = clickable_badge(ui, &lbl, p.emerald);
                        if resp.on_hover_text(tip).clicked() {
                            jump_to_toolkit = true;
                        }
                    }
                    if env.lm_studio_running {
                        let resp = clickable_badge(ui, "LM Studio", p.cyan);
                        if resp.on_hover_text("LM Studio server detected on localhost:1234").clicked() {
                            jump_to_toolkit = true;
                        }
                    }
                    for &key in env.api_keys.iter().take(3) {
                        pill_badge(ui, key, p.violet);
                    }
                    if env.api_keys.len() > 3 {
                        pill_badge(ui, &format!("+{} keys", env.api_keys.len() - 3), p.violet);
                    }
                    if !env.installed_clis.is_empty() {
                        let cli_lbl = format!("{} CLIs", env.installed_clis.len());
                        let cli_tip = format!(
                            "Installed CLIs: {} (click to inspect in Toolkit)",
                            env.installed_clis.join(", ")
                        );
                        let resp = clickable_badge(ui, &cli_lbl, p.text_muted);
                        if resp.on_hover_text(cli_tip).clicked() {
                            jump_to_toolkit = true;
                        }
                    }
                });
            }
        });

        if open_install {
            self.open_url("Google Cloud SDK", GCLOUD_INSTALL_URL);
        }
        if open_settings_path {
            self.open_settings_on_quotas();
        }
        if let Some(proj) = copy_project {
            ctx.copy_text(proj.clone());
            self.show_toast(format!("Copied project: {proj}"));
        }
        if let Some((bin, force)) = start_login {
            self.auth_busy = true;
            self.auth_rx = Some(telemetry::spawn_gcloud_login(ctx.clone(), bin, force));
            self.show_toast("Opening browser for Google sign-in...");
        }
        if let Some((bin, acct)) = start_logout {
            self.auth_busy = true;
            self.auth_rx = Some(telemetry::spawn_gcloud_logout(ctx.clone(), bin, acct));
            self.show_toast("Signing out...");
        }
        if let Some((bin, proj_id)) = switch_project {
            self.auth_busy = true;
            self.auth_rx = Some(telemetry::spawn_set_project(ctx.clone(), bin, proj_id));
        }
        if jump_to_toolkit {
            self.active_tab = MainTab::Toolkit;
        }
    }

    fn draw_product_hub(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let active_proj = self.active_project().map(str::to_string);

        // Search bar + Add button
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let search_w = (ui.available_width() - 62.0).max(140.0);

            egui::Frame::NONE
                .fill(p.elevated)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.set_width((search_w - 16.0).max(110.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                        paint_icon(ui.painter(), ic_r, Icon::Search, p.text_muted);

                        let clear_reserve = if self.search_query.is_empty() {
                            0.0
                        } else {
                            20.0
                        };
                        let edit_w = (ui.available_width() - clear_reserve).max(70.0);
                        let search_edit = egui::TextEdit::singleline(&mut self.search_query)
                            .frame(false)
                            .hint_text("Search products... (/)")
                            .desired_width(edit_w);
                        let resp = ui.add(search_edit);
                        if self.focus_search_requested {
                            resp.request_focus();
                            self.focus_search_requested = false;
                        }
                        if !self.search_query.is_empty()
                            && mini_icon_btn(ui, Icon::Close, "Clear search", p.text_muted, p)
                                .clicked()
                        {
                            self.search_query.clear();
                        }
                    });
                });

            let add_btn = egui::Button::new(
                RichText::new("+ Add")
                    .size(11.0)
                    .strong()
                    .color(p.gemini_blue),
            )
            .fill(p.gemini_blue.gamma_multiply(0.15))
            .stroke(Stroke::new(1.0_f32, p.gemini_blue.gamma_multiply(0.5)))
            .corner_radius(CornerRadius::same(8));
            if ui.add(add_btn).clicked() {
                self.edit_draft = self.config.clone();
                self.settings_tab = SettingsTab::Links;
                self.show_settings = true;
            }
        });

        // Category filter chips
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
            let mut filters = vec![CategoryFilter::All];
            for &cat in LinkCategory::all() {
                filters.push(CategoryFilter::Category(cat));
            }
            for f in filters {
                let selected = self.category_filter == f;
                let chip = egui::Button::new(
                    RichText::new(f.label())
                        .size(10.5)
                        .strong()
                        .color(if selected {
                            p.text_primary
                        } else {
                            p.text_muted
                        }),
                )
                .fill(if selected {
                    p.gemini_blue.gamma_multiply(0.24)
                } else {
                    p.card
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected { p.gemini_blue } else { p.border },
                ))
                .corner_radius(CornerRadius::same(12));
                if ui.add(chip).clicked() {
                    self.category_filter = f;
                }
            }
        });

        let q = self.search_query.trim().to_lowercase();
        let matching_indices: Vec<usize> = self
            .config
            .links
            .iter()
            .enumerate()
            .filter(|(_, link)| {
                let cat_ok = match self.category_filter {
                    CategoryFilter::All => true,
                    CategoryFilter::Category(c) => link.category == c,
                };
                if !cat_ok {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                link.name.to_lowercase().contains(&q)
                    || link.subtitle.to_lowercase().contains(&q)
                    || link.url.to_lowercase().contains(&q)
                    || link.category.label().to_lowercase().contains(&q)
            })
            .map(|(idx, _)| idx)
            .collect();

        if matching_indices.is_empty() {
            card_frame(p, false).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(
                        "No matching products. Clear filter or click '+ Add' to create a custom link.",
                    )
                    .size(11.5)
                    .color(p.text_muted),
                );
            });
            return;
        }

        let cols = if ui.available_width() >= 640.0 { 3 } else { 2 };
        let gap = 8.0_f32;
        let col_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(150.0);
        let mut launch_target: Option<(String, String)> = None;
        let mut pin_toggle_idx: Option<usize> = None;

        for row in matching_indices.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &idx in row {
                    let item = &self.config.links[idx];
                    let accent = parse_hex_color(&item.accent_hex);
                    let resolved_url =
                        devtools::project_aware_url(&item.url, active_proj.as_deref());

                    let (card_rect, _) =
                        ui.allocate_exact_size(Vec2::new(col_w, 60.0), Sense::hover());

                    let star_rect = Rect::from_min_size(
                        Pos2::new(card_rect.max.x - 28.0, card_rect.min.y + 6.0),
                        Vec2::new(22.0, 22.0),
                    );
                    let body_resp = ui.interact(
                        card_rect,
                        ui.id().with(("product_body", idx)),
                        Sense::click(),
                    );
                    let star_resp = ui.interact(
                        star_rect,
                        ui.id().with(("product_star", idx)),
                        Sense::click(),
                    );

                    let hovered = body_resp.hovered() || star_resp.hovered();
                    let painter = ui.painter();
                    painter.rect_filled(
                        card_rect,
                        CornerRadius::same(10),
                        if hovered { p.card_hover } else { p.card },
                    );
                    painter.rect_stroke(
                        card_rect,
                        CornerRadius::same(10),
                        Stroke::new(
                            1.0_f32,
                            if hovered {
                                accent.gamma_multiply(0.75)
                            } else {
                                p.border
                            },
                        ),
                        StrokeKind::Inside,
                    );

                    // Left accent bar
                    let bar_rect = Rect::from_min_size(
                        Pos2::new(card_rect.min.x + 10.0, card_rect.min.y + 11.0),
                        Vec2::new(3.5, 16.0),
                    );
                    painter.rect_filled(bar_rect, CornerRadius::same(2), accent);

                    let (star_icon, star_color) = if item.pinned {
                        (Icon::StarFilled, p.amber)
                    } else {
                        (Icon::StarOutline, p.text_muted)
                    };
                    if star_resp.hovered() {
                        painter.rect_filled(star_rect, CornerRadius::same(6), p.elevated);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    } else if body_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    paint_icon(painter, star_rect.shrink(4.5), star_icon, star_color);

                    let text_rect = Rect::from_min_max(
                        Pos2::new(card_rect.min.x + 20.0, card_rect.min.y + 9.0),
                        Pos2::new(card_rect.max.x - 32.0, card_rect.max.y - 6.0),
                    );
                    let title_galley = ui.fonts(|f| {
                        f.layout_no_wrap(
                            item.name.clone(),
                            egui::FontId::proportional(12.5),
                            p.text_primary,
                        )
                    });
                    let sub_galley = ui.fonts(|f| {
                        f.layout_no_wrap(
                            item.subtitle.clone(),
                            egui::FontId::proportional(10.5),
                            p.text_muted,
                        )
                    });
                    let clipped = painter.with_clip_rect(text_rect);
                    clipped.galley(
                        Pos2::new(text_rect.min.x, text_rect.min.y),
                        title_galley,
                        p.text_primary,
                    );
                    clipped.galley(
                        Pos2::new(text_rect.min.x, text_rect.min.y + 19.0),
                        sub_galley,
                        p.text_muted,
                    );

                    if star_resp
                        .on_hover_text("Pin / Unpin to Quick Launch")
                        .clicked()
                    {
                        pin_toggle_idx = Some(idx);
                    } else if body_resp
                        .on_hover_text(format!("Open {resolved_url}"))
                        .clicked()
                    {
                        launch_target = Some((item.name.clone(), resolved_url));
                    }
                }
            });
        }

        if let Some(idx) = pin_toggle_idx {
            let name = self.config.links[idx].name.clone();
            let now_pinned = !self.config.links[idx].pinned;
            self.config.links[idx].pinned = now_pinned;
            self.save_config(true);
            self.show_toast(if now_pinned {
                format!("Pinned {name}")
            } else {
                format!("Unpinned {name}")
            });
        }
        if let Some((name, url)) = launch_target {
            self.open_url(&name, &url);
        }
    }

    fn draw_toolkit_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        self.draw_scratchpad_card(ctx, ui, p);
        ui.add_space(6.0);
        self.draw_dev_snippets_card(ctx, ui, p);
        ui.add_space(6.0);
        self.draw_local_env_inspector_card(ui, p);
    }

    fn draw_scratchpad_card(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let mut copy_prompt = false;
        let mut clear_prompt = false;
        let mut open_gemini = false;
        let mut open_ai_studio = false;

        card_frame_accent(ui, p, Some(p.violet), |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ic_r, Icon::Sparkles, p.violet);
                ui.label(
                    RichText::new("Prompt Scratchpad & Token Estimator")
                        .size(12.5)
                        .strong()
                        .color(p.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if !self.config.scratchpad.is_empty() {
                        if mini_icon_btn(ui, Icon::Trash, "Clear scratchpad", p.rose, p).clicked() {
                            clear_prompt = true;
                        }
                        if mini_icon_btn(ui, Icon::Copy, "Copy prompt", p.gemini_blue, p).clicked()
                        {
                            copy_prompt = true;
                        }
                    }
                });
            });

            ui.add_space(5.0);
            let editor = egui::TextEdit::multiline(&mut self.config.scratchpad)
                .desired_width(ui.available_width())
                .desired_rows(4)
                .hint_text("Draft or paste a prompt to estimate tokens & input cost across Gemini Flash, Gemini Pro, and Claude Sonnet...");
            let resp = ui.add(editor);
            if resp.changed() {
                self.scratchpad_dirty_since = Some(Instant::now());
            }

            let est = devtools::estimate_tokens(&self.config.scratchpad);
            ui.add_space(6.0);

            // Token metrics bar
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                pill_badge(ui, &format!("~{} tokens", est.est_tokens), p.violet);
                pill_badge(ui, &format!("{} words", est.words), p.text_muted);
                pill_badge(ui, &format!("{} chars", est.chars), p.text_muted);
            });

            ui.add_space(5.0);

            // Model input cost breakdown (3 clean micro-cards)
            let gap = 6.0_f32;
            let box_w = ((ui.available_width() - gap * 2.0) / 3.0).max(95.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                draw_cost_cell(ui, box_w, "Gemini Flash", est.gemini_flash_usd, p.emerald, p);
                draw_cost_cell(ui, box_w, "Gemini Pro", est.gemini_pro_usd, p.gemini_blue, p);
                draw_cost_cell(ui, box_w, "Claude Sonnet", est.claude_sonnet_usd, p.violet, p);
            });

            ui.add_space(6.0);

            // Quick launch & action buttons
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                if pill_text_btn(ui, "Copy", p.text_primary, p).clicked() {
                    copy_prompt = true;
                }
                if pill_text_btn(ui, "Clear", p.text_muted, p).clicked() {
                    clear_prompt = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if action_link_btn(ui, "AI Studio", p.teal, p).clicked() {
                        open_ai_studio = true;
                    }
                    if action_link_btn(ui, "Gemini", p.gemini_blue, p).clicked() {
                        open_gemini = true;
                    }
                });
            });
        });

        if copy_prompt {
            if self.config.scratchpad.trim().is_empty() {
                self.show_toast("Scratchpad is empty");
            } else {
                ctx.copy_text(self.config.scratchpad.clone());
                self.show_toast("Copied prompt to clipboard");
            }
        }
        if clear_prompt {
            self.config.scratchpad.clear();
            self.scratchpad_dirty_since = None;
            self.save_config(true);
            self.show_toast("Cleared scratchpad");
        }
        if open_gemini {
            self.open_url("Gemini", GEMINI_WEB_URL);
        }
        if open_ai_studio {
            self.open_url("Google AI Studio", AI_STUDIO_URL);
        }
    }

    fn draw_dev_snippets_card(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let snippets = devtools::quick_dev_snippets(self.active_project(), self.active_account());
        let mut copied: Option<DevSnippet> = None;

        card_frame_accent(ui, p, Some(p.teal), |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ic_r, Icon::Terminal, p.teal);
                ui.label(
                    RichText::new("1-Click Dev Command Snippets")
                        .size(12.5)
                        .strong()
                        .color(p.text_primary),
                );
                if let Some(proj) = self.active_project() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill_badge(ui, proj, p.gemini_blue);
                    });
                }
            });

            ui.add_space(6.0);
            for snippet in &snippets {
                let just_copied = self
                    .copied_snippet
                    .as_ref()
                    .is_some_and(|(id, exp)| id == snippet.id && Instant::now() < *exp);

                egui::Frame::NONE
                    .fill(p.elevated.gamma_multiply(if p.dark { 0.65 } else { 0.75 }))
                    .stroke(Stroke::new(
                        1.0_f32,
                        if just_copied {
                            p.emerald.gamma_multiply(0.7)
                        } else {
                            p.border_subtle
                        },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (ic, col, tip) = if just_copied {
                                    (Icon::Check, p.emerald, "Copied!")
                                } else {
                                    (Icon::Copy, p.teal, "Copy command to clipboard")
                                };
                                if mini_icon_btn(ui, ic, tip, col, p).clicked() {
                                    copied = Some(snippet.clone());
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    ui.label(
                                        RichText::new(snippet.label)
                                            .size(11.5)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("· {}", snippet.description))
                                                .size(10.0)
                                                .color(p.text_muted),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(snippet.description);
                                });
                            });
                        });
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&snippet.command)
                                    .monospace()
                                    .size(10.5)
                                    .color(p.text_secondary),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&snippet.command);
                    });
                ui.add_space(4.0);
            }
        });

        if let Some(snip) = copied {
            ctx.copy_text(snip.command);
            self.copied_snippet = Some((
                snip.id.to_string(),
                Instant::now() + Duration::from_secs(2),
            ));
            self.show_toast(format!("Copied: {}", snip.label));
        }
    }

    fn draw_local_env_inspector_card(&self, ui: &mut egui::Ui, p: &Palette) {
        let env = &self.telemetry.local_env;

        card_frame_accent(ui, p, Some(p.cyan), |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ic_r, Icon::Cpu, p.cyan);
                ui.label(
                    RichText::new("Local Environment Inspector")
                        .size(12.5)
                        .strong()
                        .color(p.text_primary),
                );
            });

            ui.add_space(6.0);

            // Local AI Runtimes
            ui.label(
                RichText::new("Local AI Runtimes")
                    .size(10.5)
                    .strong()
                    .color(p.text_muted),
            );
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                match &env.ollama_models {
                    Some(models) => {
                        pill_badge(ui, &format!("Ollama Live ({})", models.len()), p.emerald);
                    }
                    None => {
                        pill_badge(ui, "Ollama Offline", p.text_muted);
                    }
                }
                if env.lm_studio_running {
                    pill_badge(ui, "LM Studio Live (:1234)", p.cyan);
                } else {
                    pill_badge(ui, "LM Studio Offline", p.text_muted);
                }
            });

            if let Some(models) = &env.ollama_models {
                if !models.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for model in models {
                            pill_badge(ui, model, p.teal);
                        }
                    });
                }
            }

            ui.add_space(8.0);

            // API Keys in Environment (names only — never values)
            ui.label(
                RichText::new("Detected API Key Env Vars (names only)")
                    .size(10.5)
                    .strong()
                    .color(p.text_muted),
            );
            ui.add_space(2.0);
            if env.api_keys.is_empty() {
                ui.label(
                    RichText::new("No AI API key environment variables detected.")
                        .size(10.5)
                        .color(p.text_muted),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                    for &key in &env.api_keys {
                        pill_badge(ui, key, p.violet);
                    }
                });
            }

            ui.add_space(8.0);

            // Installed Developer CLIs
            ui.label(
                RichText::new("Installed Developer CLIs")
                    .size(10.5)
                    .strong()
                    .color(p.text_muted),
            );
            ui.add_space(2.0);
            if env.installed_clis.is_empty() && self.telemetry.colab_cli_path.is_none() {
                ui.label(
                    RichText::new("No common developer CLIs detected on PATH.")
                        .size(10.5)
                        .color(p.text_muted),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                    for &cli in &env.installed_clis {
                        pill_badge(ui, cli, p.gemini_blue);
                    }
                    if self.telemetry.colab_cli_path.is_some()
                        && !env.installed_clis.contains(&"colab")
                    {
                        pill_badge(ui, "colab", p.orange);
                    }
                });
            }
        });
    }

    fn build_palette_entries(&self, p: &Palette) -> Vec<PaletteEntry> {
        let mut entries = Vec::new();
        let active_proj = self.active_project();

        // 1. Widget Actions
        entries.push(PaletteEntry {
            title: "Refresh Telemetry Now".to_string(),
            subtitle: "Sync live agy quotas, Colab CU, gcloud & local AI".to_string(),
            category: "Action",
            accent: p.gemini_blue,
            icon: Icon::Refresh,
            action: PaletteAction::RefreshNow,
        });
        entries.push(PaletteEntry {
            title: if self.config.compact_mode {
                "Expand Full Dashboard".to_string()
            } else {
                "Switch to Compact Widget Mode".to_string()
            },
            subtitle: "Toggle between compact & full workspace layout".to_string(),
            category: "Action",
            accent: p.teal,
            icon: if self.config.compact_mode {
                Icon::Expand
            } else {
                Icon::Collapse
            },
            action: PaletteAction::ToggleCompact,
        });
        entries.push(PaletteEntry {
            title: if self.config.always_on_top {
                "Unpin Window (Normal Level)".to_string()
            } else {
                "Pin Window Always-on-Top".to_string()
            },
            subtitle: "Keep Lumina floating above other windows".to_string(),
            category: "Action",
            accent: p.amber,
            icon: Icon::Pin,
            action: PaletteAction::TogglePin,
        });
        entries.push(PaletteEntry {
            title: if self.config.dark_mode {
                "Switch to Frost Light Theme".to_string()
            } else {
                "Switch to Obsidian Dark Theme".to_string()
            },
            subtitle: "Toggle dark & light visual appearance".to_string(),
            category: "Action",
            accent: p.violet,
            icon: if self.config.dark_mode {
                Icon::Sun
            } else {
                Icon::Moon
            },
            action: PaletteAction::ToggleTheme,
        });
        entries.push(PaletteEntry {
            title: "Open Settings".to_string(),
            subtitle: "Configure Colab cap, Gemini plan, auto-refresh & custom links".to_string(),
            category: "Action",
            accent: p.text_muted,
            icon: Icon::Settings,
            action: PaletteAction::OpenSettings,
        });
        entries.push(PaletteEntry {
            title: "Switch to Hub Tab".to_string(),
            subtitle: "Quick Launch, Cloud & Local AI, and searchable Product Hub".to_string(),
            category: "Action",
            accent: p.gemini_blue,
            icon: Icon::Bolt,
            action: PaletteAction::SwitchTab(MainTab::Hub),
        });
        entries.push(PaletteEntry {
            title: "Switch to Toolkit Tab".to_string(),
            subtitle: "Prompt Scratchpad, Token Estimator, Dev Snippets & Env Inspector".to_string(),
            category: "Action",
            accent: p.teal,
            icon: Icon::Terminal,
            action: PaletteAction::SwitchTab(MainTab::Toolkit),
        });

        if let (ColabLiveState::Connected(info), Some(bin)) =
            (&self.telemetry.colab, &self.telemetry.colab_cli_path)
        {
            if info.assignments_count > 0 {
                entries.push(PaletteEntry {
                    title: format!("Stop All Colab VMs ({} active)", info.assignments_count),
                    subtitle: "Run colab stop --all to halt active compute burn".to_string(),
                    category: "Action",
                    accent: p.rose,
                    icon: Icon::Stop,
                    action: PaletteAction::StopAllColabVms(bin.clone()),
                });
            }
        }

        // 2. Product Links (project-aware)
        for link in &self.config.links {
            let resolved = devtools::project_aware_url(&link.url, active_proj);
            entries.push(PaletteEntry {
                title: link.name.clone(),
                subtitle: format!("{} · {}", link.subtitle, resolved),
                category: "Link",
                accent: parse_hex_color(&link.accent_hex),
                icon: Icon::ExternalLink,
                action: PaletteAction::OpenLink {
                    name: link.name.clone(),
                    url: resolved,
                },
            });
        }

        // 3. GCP Projects
        if let GcloudState::Authenticated {
            binary_path,
            projects,
            project: active,
            ..
        } = &self.telemetry.gcloud
        {
            for proj in projects {
                let is_cur = active.as_deref() == Some(proj.project_id.as_str());
                let sub = if is_cur {
                    format!("Active GCP project · {}", proj.name)
                } else {
                    format!("Switch active gcloud project · {}", proj.name)
                };
                entries.push(PaletteEntry {
                    title: proj.project_id.clone(),
                    subtitle: sub,
                    category: "Project",
                    accent: if is_cur { p.emerald } else { p.gemini_blue },
                    icon: Icon::Cpu,
                    action: PaletteAction::SwitchProject {
                        binary_path: binary_path.clone(),
                        project_id: proj.project_id.clone(),
                    },
                });
            }
        }

        // 4. Dev Command Snippets
        for snip in devtools::quick_dev_snippets(active_proj, self.active_account()) {
            entries.push(PaletteEntry {
                title: snip.label.to_string(),
                subtitle: snip.command.clone(),
                category: "Snippet",
                accent: p.teal,
                icon: Icon::Copy,
                action: PaletteAction::CopySnippet {
                    label: snip.label.to_string(),
                    command: snip.command,
                },
            });
        }

        // Fuzzy/substring filter + scoring
        let q = self.palette_query.trim().to_lowercase();
        if q.is_empty() {
            return entries;
        }
        let mut scored: Vec<(i32, PaletteEntry)> = entries
            .into_iter()
            .filter_map(|e| {
                let score = fuzzy_match_score(&q, &e.title, &e.subtitle, e.category)?;
                Some((score, e))
            })
            .collect();
        scored.sort_by_key(|a| std::cmp::Reverse(a.0));
        scored.into_iter().map(|(_, e)| e).collect()
    }

    fn execute_palette_action(&mut self, ctx: &egui::Context, action: PaletteAction) {
        self.show_palette = false;
        match action {
            PaletteAction::OpenLink { name, url } => self.open_url(&name, &url),
            PaletteAction::SwitchProject {
                binary_path,
                project_id,
            } => {
                self.auth_busy = true;
                self.auth_rx = Some(telemetry::spawn_set_project(
                    ctx.clone(),
                    binary_path,
                    project_id.clone(),
                ));
                self.show_toast(format!("Switching GCP project to {project_id}..."));
            }
            PaletteAction::CopySnippet { label, command } => {
                ctx.copy_text(command);
                self.show_toast(format!("Copied snippet: {label}"));
            }
            PaletteAction::RefreshNow => {
                self.trigger_refresh(ctx);
                self.show_toast("Refreshing live telemetry...");
            }
            PaletteAction::ToggleCompact => self.toggle_compact_mode(ctx),
            PaletteAction::TogglePin => self.toggle_always_on_top(ctx),
            PaletteAction::ToggleTheme => self.toggle_theme(ctx),
            PaletteAction::OpenSettings => self.open_settings_on_quotas(),
            PaletteAction::SwitchTab(tab) => {
                if self.config.compact_mode {
                    self.toggle_compact_mode(ctx);
                }
                self.active_tab = tab;
            }
            PaletteAction::StopAllColabVms(bin) => {
                self.auth_busy = true;
                self.auth_rx = Some(telemetry::spawn_colab_stop_all(ctx.clone(), bin));
                self.show_toast("Stopping all active Colab runtimes...");
            }
        }
    }

    fn draw_command_palette(&mut self, ctx: &egui::Context, p: &Palette) {
        let screen = ctx.screen_rect();

        // Dimmed backdrop that closes palette on outside click
        egui::Area::new(egui::Id::new("palette_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(14),
                    Color32::from_black_alpha(if p.dark { 155 } else { 70 }),
                );
                if resp.clicked() {
                    self.show_palette = false;
                }
            });

        if !self.show_palette {
            return;
        }

        let results = self.build_palette_entries(p);
        if results.is_empty() {
            self.palette_selected = 0;
        } else if self.palette_selected >= results.len() {
            self.palette_selected = results.len() - 1;
        }

        // Keyboard navigation (Up / Down / Enter)
        let down = ctx.input(|i| i.key_pressed(Key::ArrowDown));
        let up = ctx.input(|i| i.key_pressed(Key::ArrowUp));
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));

        if !results.is_empty() {
            if down {
                self.palette_selected = (self.palette_selected + 1) % results.len();
            } else if up {
                self.palette_selected = if self.palette_selected == 0 {
                    results.len() - 1
                } else {
                    self.palette_selected - 1
                };
            }
        }

        let mut chosen_action: Option<PaletteAction> = None;
        if enter && !results.is_empty() {
            chosen_action = Some(results[self.palette_selected].action.clone());
        }

        let palette_w = (screen.width() - 36.0).clamp(320.0, 520.0);
        let palette_h = (screen.height() - 110.0).clamp(240.0, 410.0);

        egui::Window::new("Command Palette")
            .id(egui::Id::new("lumina_command_palette"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 46.0))
            .fixed_size(Vec2::new(palette_w, palette_h))
            .frame(
                egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.5_f32, p.gemini_blue.gamma_multiply(0.7)))
                    .corner_radius(CornerRadius::same(13))
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                // Search header
                egui::Frame::NONE
                    .fill(p.elevated)
                    .stroke(Stroke::new(1.0_f32, p.gemini_blue.gamma_multiply(0.5)))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (ic_r, _) =
                                ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                            paint_icon(ui.painter(), ic_r, Icon::Search, p.gemini_blue);

                            let edit_w = (ui.available_width() - 38.0).max(120.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.palette_query)
                                    .frame(false)
                                    .hint_text("Type a product, GCP project, snippet, or action...")
                                    .desired_width(edit_w),
                            );
                            if self.palette_just_opened {
                                resp.request_focus();
                                self.palette_just_opened = false;
                            }
                            if resp.changed() {
                                self.palette_selected = 0;
                            }
                            pill_badge(ui, "ESC", p.text_muted);
                        });
                    });

                ui.add_space(8.0);

                // Results list
                let list_h = (palette_h - 92.0).max(120.0);
                egui::ScrollArea::vertical()
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if results.is_empty() {
                            ui.add_space(16.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("No matching commands, links, or projects.")
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                            });
                            return;
                        }

                        for (idx, entry) in results.iter().enumerate() {
                            let selected = idx == self.palette_selected;
                            let row_w = ui.available_width();
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(row_w, 40.0), Sense::click());

                            if resp.hovered() {
                                self.palette_selected = idx;
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if ui.is_rect_visible(rect) {
                                let bg = if selected {
                                    p.gemini_blue.gamma_multiply(if p.dark { 0.20 } else { 0.14 })
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let border = if selected {
                                    p.gemini_blue.gamma_multiply(0.55)
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let painter = ui.painter();
                                painter.rect_filled(rect, CornerRadius::same(8), bg);
                                if selected {
                                    painter.rect_stroke(
                                        rect,
                                        CornerRadius::same(8),
                                        Stroke::new(1.0_f32, border),
                                        StrokeKind::Inside,
                                    );
                                }

                                // Icon chip
                                let ic_box = Rect::from_min_size(
                                    Pos2::new(rect.min.x + 8.0, rect.center().y - 11.0),
                                    Vec2::splat(22.0),
                                );
                                painter.rect_filled(
                                    ic_box,
                                    CornerRadius::same(6),
                                    entry.accent.gamma_multiply(0.16),
                                );
                                paint_icon(painter, ic_box.shrink(5.0), entry.icon, entry.accent);

                                // Category tag on right
                                let cat_font = egui::FontId::proportional(9.5);
                                let cat_galley = ui.fonts(|f| {
                                    f.layout_no_wrap(
                                        entry.category.to_string(),
                                        cat_font,
                                        entry.accent,
                                    )
                                });
                                let cat_w = cat_galley.size().x + 12.0;
                                let cat_rect = Rect::from_min_size(
                                    Pos2::new(rect.max.x - cat_w - 8.0, rect.center().y - 9.0),
                                    Vec2::new(cat_w, 18.0),
                                );
                                painter.rect_filled(
                                    cat_rect,
                                    CornerRadius::same(6),
                                    entry.accent.gamma_multiply(0.14),
                                );
                                painter.galley(
                                    Pos2::new(
                                        cat_rect.min.x + 6.0,
                                        cat_rect.center().y - cat_galley.size().y * 0.5,
                                    ),
                                    cat_galley,
                                    entry.accent,
                                );

                                // Title + Subtitle clipped cleanly
                                let text_rect = Rect::from_min_max(
                                    Pos2::new(ic_box.max.x + 9.0, rect.min.y + 4.0),
                                    Pos2::new(cat_rect.min.x - 8.0, rect.max.y - 4.0),
                                );
                                let title_g = ui.fonts(|f| {
                                    f.layout_no_wrap(
                                        entry.title.clone(),
                                        egui::FontId::proportional(12.0),
                                        p.text_primary,
                                    )
                                });
                                let sub_g = ui.fonts(|f| {
                                    f.layout_no_wrap(
                                        entry.subtitle.clone(),
                                        egui::FontId::proportional(10.0),
                                        p.text_muted,
                                    )
                                });
                                let clipped = painter.with_clip_rect(text_rect);
                                clipped.galley(
                                    Pos2::new(text_rect.min.x, text_rect.min.y),
                                    title_g,
                                    p.text_primary,
                                );
                                clipped.galley(
                                    Pos2::new(text_rect.min.x, text_rect.min.y + 16.5),
                                    sub_g,
                                    p.text_muted,
                                );
                            }

                            if resp.clicked() {
                                chosen_action = Some(entry.action.clone());
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Up/Down navigate · Enter run · Esc close")
                            .size(10.0)
                            .color(p.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} results", results.len()))
                                .size(10.0)
                                .color(p.text_muted),
                        );
                    });
                });
            });

        if let Some(action) = chosen_action {
            self.execute_palette_action(ctx, action);
        }
    }

    fn draw_settings_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let mut open = self.show_settings;
        let mut apply_clicked = false;
        let mut cancel_clicked = false;

        egui::Window::new("Lumina Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(395.0, 510.0))
            .frame(
                egui::Frame::NONE
                    .fill(p.canvas)
                    .stroke(Stroke::new(1.5_f32, p.gemini_blue.gamma_multiply(0.65)))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (SettingsTab::Quotas, "Quotas & Auth"),
                        (SettingsTab::Links, "Product Links"),
                    ] {
                        let active = self.settings_tab == tab;
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(12.0)
                                .strong()
                                .color(if active {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                }),
                        )
                        .fill(if active {
                            p.gemini_blue.gamma_multiply(0.25)
                        } else {
                            p.card
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if active { p.gemini_blue } else { p.border },
                        ));
                        if ui.add(btn).clicked() {
                            self.settings_tab = tab;
                        }
                    }
                });

                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(400.0)
                    .show(ui, |ui| match self.settings_tab {
                        SettingsTab::Quotas => self.draw_quotas_settings(ctx, ui, p),
                        SettingsTab::Links => self.draw_links_settings(ui, p),
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if let Some(path) = AppConfig::config_path() {
                        ui.label(
                            RichText::new(format!(
                                "Config: {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ))
                            .size(10.0)
                            .color(p.text_muted),
                        )
                        .on_hover_text(path.display().to_string());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new("Save & Apply")
                                .size(12.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(p.gemini_blue)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(save_btn).clicked() {
                            apply_clicked = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            });

        if apply_clicked {
            let refresh_needed = self.config.gcloud_path != self.edit_draft.gcloud_path
                || self.config.agy_path != self.edit_draft.agy_path;
            // Preserve live scratchpad edits made outside Settings
            let current_scratchpad = self.config.scratchpad.clone();
            self.config = self.edit_draft.clone();
            self.config.scratchpad = current_scratchpad;
            self.save_config(false);
            if refresh_needed {
                self.trigger_refresh(ctx);
            }
            self.show_settings = false;
        } else if cancel_clicked || !open {
            self.show_settings = false;
        }
    }

    fn draw_quotas_settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let gcloud_bin = self.gcloud_binary_path();

        // 1. Google Colab Compute Units
        card_frame(p, false).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Google Colab Compute Units")
                        .size(12.5)
                        .strong()
                        .color(p.orange),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(bin) = gcloud_bin.clone() {
                        if !self.auth_busy && ui.button("Connect Colab Live").clicked() {
                            self.auth_busy = true;
                            self.auth_rx = Some(telemetry::spawn_colab_adc_login(ctx.clone(), bin));
                            self.show_toast("Opening browser to connect Google Colab...");
                        }
                    }
                });
            });
            match &self.telemetry.colab {
                ColabLiveState::Connected(info) => {
                    ui.label(
                        RichText::new(format!(
                            "Live connected: {:.2} CU ({:.2}/hr, {} active VMs)",
                            info.current_balance,
                            info.consumption_rate_hourly,
                            info.assignments_count
                        ))
                        .size(11.0)
                        .color(p.emerald),
                    );
                }
                ColabLiveState::NeedsAuth => {
                    ui.label(
                        RichText::new("Not connected to live Colab API (click Connect Colab Live).")
                            .size(10.5)
                            .color(p.text_muted),
                    );
                }
                ColabLiveState::Checking => {
                    ui.label(
                        RichText::new("Checking Colab API...")
                            .size(10.5)
                            .color(p.text_muted),
                    );
                }
                ColabLiveState::Error(err) => {
                    ui.label(RichText::new(format!("Error: {err}")).size(10.5).color(p.rose));
                }
            }
            ui.horizontal(|ui| {
                ui.label("Gauge Reference Cap (CU):");
                ui.add(
                    egui::DragValue::new(&mut self.edit_draft.colab.total_units)
                        .speed(1.0)
                        .range(10.0..=100_000.0),
                );
            });
            ui.checkbox(
                &mut self.edit_draft.colab.manual_override,
                "Manual override (used when offline/unconnected)",
            );
            if self.edit_draft.colab.manual_override {
                ui.horizontal(|ui| {
                    ui.label("Manual CU:");
                    ui.add(
                        egui::DragValue::new(&mut self.edit_draft.colab.remaining_units)
                            .speed(0.5)
                            .range(0.0..=100_000.0),
                    );
                    ui.label("Plan:");
                    ui.text_edit_singleline(&mut self.edit_draft.colab.plan);
                });
                ui.horizontal(|ui| {
                    ui.label("Renews (YYYY-MM-DD):");
                    ui.text_edit_singleline(&mut self.edit_draft.colab.renews_on);
                });
            }
        });

        ui.add_space(6.0);

        // 2. Gemini & Antigravity
        card_frame(p, false).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Gemini & Antigravity (agy)")
                        .size(12.5)
                        .strong()
                        .color(p.gemini_blue),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.edit_draft.gemini.configured && ui.button("Clear").clicked() {
                        self.edit_draft.gemini.configured = false;
                        self.edit_draft.gemini.plan_name.clear();
                        self.edit_draft.gemini.ai_credits_remaining = 0.0;
                        self.edit_draft.gemini.ai_credits_total = 0.0;
                        self.edit_draft.gemini.notes.clear();
                    }
                    if ui.button("Paste from Google One").clicked() {
                        match read_clipboard_text().and_then(|t| {
                            Self::apply_pasted_gemini(&mut self.edit_draft.gemini, &t)
                        }) {
                            Ok(msg) => self.show_toast(msg),
                            Err(err) => self.show_toast(err),
                        }
                    }
                });
            });

            match &self.telemetry.agy.clone() {
                AgyLiveState::Connected(info) => {
                    ui.horizontal(|ui| {
                        let acct = info.account.as_deref().unwrap_or("signed in");
                        ui.label(
                            RichText::new(format!("Antigravity (agy): {acct}"))
                                .size(10.5)
                                .color(p.emerald),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.auth_busy && ui.button("Sign out (agy)").clicked() {
                                self.auth_busy = true;
                                self.auth_rx = Some(telemetry::spawn_agy_logout(
                                    ctx.clone(),
                                    info.binary_path.clone(),
                                ));
                                self.show_toast("Signing out of Antigravity (agy)...");
                            }
                        });
                    });
                }
                AgyLiveState::NotAuthenticated { binary_path } => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Antigravity (agy): Not signed in")
                                .size(10.5)
                                .color(p.amber),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.auth_busy && ui.button("Sign in (agy)").clicked() {
                                self.auth_busy = true;
                                self.auth_rx = Some(telemetry::spawn_agy_login(
                                    ctx.clone(),
                                    binary_path.clone(),
                                ));
                                self.show_toast("Opening browser for Antigravity sign-in...");
                            }
                        });
                    });
                }
                AgyLiveState::NotInstalled => {
                    ui.label(
                        RichText::new("Antigravity CLI (agy) not found in PATH or standard folders.")
                            .size(10.5)
                            .color(p.text_muted),
                    );
                }
                AgyLiveState::Error { message, .. } => {
                    ui.label(
                        RichText::new(format!("agy error: {message}"))
                            .size(10.5)
                            .color(p.rose),
                    );
                }
                AgyLiveState::Checking => {}
            }

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for preset in gemini_tier_presets() {
                    let selected = self.edit_draft.gemini.configured
                        && self.edit_draft.gemini.plan_name == preset.name;
                    let btn = egui::Button::new(
                        RichText::new(preset.name).size(10.5).color(if selected {
                            Color32::WHITE
                        } else {
                            p.text_primary
                        }),
                    )
                    .fill(if selected { p.gemini_blue } else { p.elevated })
                    .corner_radius(CornerRadius::same(7));
                    if ui.add(btn).clicked() {
                        self.edit_draft.gemini.configured = true;
                        self.edit_draft.gemini.plan_name = preset.name.to_string();
                        self.edit_draft.gemini.ai_credits_total = preset.monthly_credits;
                        if self.edit_draft.gemini.ai_credits_remaining <= 0.0
                            || self.edit_draft.gemini.ai_credits_remaining > preset.monthly_credits
                        {
                            self.edit_draft.gemini.ai_credits_remaining = preset.monthly_credits;
                        }
                        self.edit_draft.gemini.notes = preset.notes.to_string();
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.label("Plan Name:");
                if ui
                    .text_edit_singleline(&mut self.edit_draft.gemini.plan_name)
                    .changed()
                {
                    self.edit_draft.gemini.configured =
                        !self.edit_draft.gemini.plan_name.trim().is_empty();
                }
            });
            ui.horizontal(|ui| {
                ui.label("AI Credits Left:");
                if ui
                    .add(
                        egui::DragValue::new(&mut self.edit_draft.gemini.ai_credits_remaining)
                            .speed(5.0)
                            .range(0.0..=1_000_000.0),
                    )
                    .changed()
                {
                    self.edit_draft.gemini.configured = true;
                }
                ui.label("Cap:");
                if ui
                    .add(
                        egui::DragValue::new(&mut self.edit_draft.gemini.ai_credits_total)
                            .speed(5.0)
                            .range(0.0..=1_000_000.0),
                    )
                    .changed()
                {
                    self.edit_draft.gemini.configured = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Renews (YYYY-MM-DD):");
                ui.text_edit_singleline(&mut self.edit_draft.gemini.renews_on);
            });
        });

        ui.add_space(6.0);

        // 3. Auto-Refresh & CLI Path Overrides
        card_frame(p, false).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Auto-Refresh & CLI Paths")
                    .size(12.5)
                    .strong()
                    .color(p.teal),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label("Auto-Refresh:");
                for (secs, lbl) in [
                    (0_u64, "Off"),
                    (60, "1m"),
                    (300, "5m"),
                    (900, "15m"),
                    (1800, "30m"),
                ] {
                    let active = self.edit_draft.auto_refresh_secs == secs;
                    let btn = egui::Button::new(
                        RichText::new(lbl).size(10.5).color(if active {
                            Color32::WHITE
                        } else {
                            p.text_primary
                        }),
                    )
                    .fill(if active { p.teal } else { p.elevated })
                    .corner_radius(CornerRadius::same(7));
                    if ui.add(btn).clicked() {
                        self.edit_draft.auto_refresh_secs = secs;
                    }
                }
                ui.add(
                    egui::DragValue::new(&mut self.edit_draft.auto_refresh_secs)
                        .speed(10)
                        .range(0..=86_400)
                        .suffix("s"),
                );
            });

            ui.add_space(4.0);
            ui.label(
                RichText::new("Leave CLI paths blank to auto-detect from PATH or standard folders.")
                    .size(10.0)
                    .color(p.text_muted),
            );
            ui.horizontal(|ui| {
                ui.label("gcloud:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.edit_draft.gcloud_path)
                        .hint_text("Auto-detect")
                        .desired_width(205.0),
                );
                if ui.button("Auto").clicked() {
                    self.edit_draft.gcloud_path.clear();
                }
            });
            ui.horizontal(|ui| {
                ui.label("agy:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.edit_draft.agy_path)
                        .hint_text("Auto-detect")
                        .desired_width(220.0),
                );
                if ui.button("Auto").clicked() {
                    self.edit_draft.agy_path.clear();
                }
            });
        });
    }

    fn draw_links_settings(&mut self, ui: &mut egui::Ui, p: &Palette) {
        card_frame(p, false).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Add Custom Product Link")
                    .size(12.5)
                    .strong()
                    .color(p.gemini_blue),
            );
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.text_edit_singleline(&mut self.new_link.name);
            });
            ui.horizontal(|ui| {
                ui.label("Subtitle:");
                ui.text_edit_singleline(&mut self.new_link.subtitle);
            });
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.text_edit_singleline(&mut self.new_link.url);
            });
            ui.horizontal(|ui| {
                ui.label("Category:");
                egui::ComboBox::from_id_salt("new_link_cat")
                    .selected_text(self.new_link.category.label())
                    .show_ui(ui, |ui| {
                        for &cat in LinkCategory::all() {
                            ui.selectable_value(&mut self.new_link.category, cat, cat.label());
                        }
                    });
                ui.checkbox(&mut self.new_link.pinned, "Pin");
                if ui.button("+ Add Link").clicked() && !self.new_link.name.trim().is_empty() {
                    let id = self
                        .new_link
                        .name
                        .trim()
                        .to_lowercase()
                        .replace(' ', "-");
                    self.edit_draft.links.push(ProductLink {
                        id,
                        name: self.new_link.name.trim().to_string(),
                        subtitle: if self.new_link.subtitle.trim().is_empty() {
                            "Custom workspace link".to_string()
                        } else {
                            self.new_link.subtitle.trim().to_string()
                        },
                        url: self.new_link.url.trim().to_string(),
                        category: self.new_link.category,
                        accent_hex: self.new_link.accent_hex.clone(),
                        pinned: self.new_link.pinned,
                    });
                    self.new_link = NewLinkDraft::default();
                }
            });
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new("Configured Links")
                .size(12.0)
                .strong()
                .color(p.text_muted),
        );
        let mut remove_idx: Option<usize> = None;
        for (idx, item) in self.edit_draft.links.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut item.pinned, "");
                ui.label(
                    RichText::new(&item.name)
                        .size(12.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.label(
                    RichText::new(item.category.label())
                        .size(10.5)
                        .color(p.text_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if mini_icon_btn(ui, Icon::Trash, "Remove link", p.rose, p).clicked() {
                        remove_idx = Some(idx);
                    }
                });
            });
        }
        if let Some(idx) = remove_idx {
            self.edit_draft.links.remove(idx);
        }
    }

    fn draw_toast(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let Some(toast) = &self.toast else {
            return;
        };
        if Instant::now() > toast.expires_at {
            self.toast = None;
            return;
        }
        let msg = toast.message.clone();
        egui::Frame::NONE
            .fill(p.elevated)
            .stroke(Stroke::new(1.0_f32, p.gemini_blue.gamma_multiply(0.65)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(msg).size(11.0).color(p.text_primary));
            });
    }
}

impl eframe::App for LuminaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_window_flags(ctx);
        self.poll_background(ctx);
        self.handle_shortcuts(ctx);
        self.handle_window_resize(ctx);

        let p = Palette::for_mode(self.config.dark_mode);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.canvas)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(10)),
            )
            .show(ctx, |ui| {
                self.draw_title_bar(ctx, ui, &p);
                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.draw_hero_cards(ctx, ui, &p);

                        if self.config.compact_mode {
                            ui.add_space(6.0);
                            self.draw_pinned_bar(ui, &p);
                        } else {
                            ui.add_space(8.0);
                            self.draw_tab_bar(ui, &p);
                            ui.add_space(8.0);

                            match self.active_tab {
                                MainTab::Hub => {
                                    self.draw_pinned_bar(ui, &p);
                                    ui.add_space(8.0);
                                    self.draw_cloud_and_local_strip(ctx, ui, &p);
                                    ui.add_space(8.0);
                                    self.draw_product_hub(ui, &p);
                                }
                                MainTab::Toolkit => {
                                    self.draw_toolkit_tab(ctx, ui, &p);
                                }
                            }
                        }
                        ui.add_space(6.0);
                    });

                self.draw_toast(ui, &p);

                // Subtle bottom-right resize grip indicator
                let screen = ctx.screen_rect();
                let grip_rect = Rect::from_min_size(
                    Pos2::new(screen.max.x - 16.0, screen.max.y - 16.0),
                    Vec2::splat(13.0),
                );
                draw_resize_grip(ui.painter(), grip_rect, p.text_muted);
            });

        if self.show_settings {
            self.draw_settings_modal(ctx, &p);
        }
        if self.show_palette {
            self.draw_command_palette(ctx, &p);
        }
    }
}

/// Maps eligible Colab GPU names to distinct high-contrast accent colors.
fn gpu_chip_color(gpu: &str, p: &Palette) -> Color32 {
    let up = gpu.to_uppercase();
    if up.contains("H100") || up.contains("B200") {
        p.violet
    } else if up.contains("A100") {
        p.gemini_blue
    } else if up.contains("G4") || up.contains("V100") {
        p.cyan
    } else if up.contains("L4") {
        p.teal
    } else if up.contains("T4") {
        p.emerald
    } else {
        p.orange
    }
}

/// Formats micro-USD token cost cleanly.
fn format_usd_cost(usd: f64) -> String {
    if usd <= 0.0 {
        "$0.0000".to_string()
    } else if usd < 0.01 {
        format!("${usd:.4}")
    } else {
        format!("${usd:.3}")
    }
}

/// Draws a single compact model cost estimator cell in the Scratchpad card.
fn draw_cost_cell(
    ui: &mut egui::Ui,
    width: f32,
    model: &str,
    cost_usd: f64,
    accent: Color32,
    p: &Palette,
) {
    egui::Frame::NONE
        .fill(p.elevated.gamma_multiply(if p.dark { 0.65 } else { 0.8 }))
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width((width - 16.0).max(70.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(model).size(9.5).color(p.text_muted));
                ui.label(
                    RichText::new(format_usd_cost(cost_usd))
                        .size(12.0)
                        .strong()
                        .color(accent),
                );
            });
        });
}

/// Simple fuzzy + substring match score for the Command Palette.
fn fuzzy_match_score(query: &str, title: &str, subtitle: &str, category: &str) -> Option<i32> {
    let t = title.to_lowercase();
    let s = subtitle.to_lowercase();
    let c = category.to_lowercase();

    if t == query {
        return Some(1000);
    }
    if t.starts_with(query) {
        return Some(800);
    }
    if t.contains(query) {
        return Some(600);
    }
    if c.contains(query) {
        return Some(450);
    }
    if s.contains(query) {
        return Some(350);
    }

    // Subsequence match on title for fast fuzzy typing (e.g., "vtx" -> "Vertex AI")
    let mut q_chars = query.chars().peekable();
    for ch in t.chars() {
        if q_chars.peek() == Some(&ch) {
            q_chars.next();
        }
    }
    if q_chars.peek().is_none() {
        return Some(200);
    }
    None
}

/// Sleek `Ctrl+K` Command Palette trigger pill rendered inside the title bar.
fn command_palette_pill(ui: &mut egui::Ui, active: bool, p: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(66.0, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if active {
            p.gemini_blue.gamma_multiply(0.22)
        } else if hovered {
            p.card_hover
        } else {
            p.elevated.gamma_multiply(if p.dark { 0.72 } else { 0.85 })
        };
        let border = if active || hovered {
            p.gemini_blue.gamma_multiply(0.75)
        } else {
            p.border
        };
        let fg = if active || hovered {
            p.text_primary
        } else {
            p.text_muted
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        let ic_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + 7.0, rect.center().y - 5.5),
            Vec2::splat(11.0),
        );
        paint_icon(
            painter,
            ic_rect,
            Icon::Command,
            if active || hovered { p.gemini_blue } else { fg },
        );
        let galley = ui.fonts(|f| {
            f.layout_no_wrap("Ctrl+K".to_string(), egui::FontId::proportional(10.0), fg)
        });
        painter.galley(
            Pos2::new(rect.min.x + 22.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Prominent rose-tinted button with `Icon::Stop` to halt all running Colab VMs.
fn stop_vms_btn(ui: &mut egui::Ui, p: &Palette) -> egui::Response {
    let font = egui::FontId::proportional(10.5);
    let galley = ui.fonts(|f| f.layout_no_wrap("Stop All VMs".to_string(), font, p.rose));
    let total_w = galley.size().x + 26.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            p.rose.gamma_multiply(if hovered { 0.28 } else { 0.16 }),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, p.rose.gamma_multiply(if hovered { 0.9 } else { 0.55 })),
            StrokeKind::Inside,
        );
        let ic_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + 6.0, rect.center().y - 4.5),
            Vec2::splat(9.0),
        );
        paint_icon(painter, ic_rect, Icon::Stop, p.rose);
        painter.galley(
            Pos2::new(rect.min.x + 19.0, rect.center().y - galley.size().y * 0.5),
            galley,
            p.rose,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.on_hover_text("Stop all active Google Colab runtimes (colab stop --all)")
}

/// Clickable colored pill badge used for Local AI & CLI chips.
fn clickable_badge(ui: &mut egui::Ui, text: &str, accent: Color32) -> egui::Response {
    let font = egui::FontId::proportional(10.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font, accent));
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 14.0, 18.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            accent.gamma_multiply(if hovered { 0.25 } else { 0.15 }),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(
                1.0_f32,
                accent.gamma_multiply(if hovered { 0.75 } else { 0.42 }),
            ),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(rect.min.x + 7.0, rect.center().y - galley.size().y * 0.5),
            galley,
            accent,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Compact 20x18 vector icon button used inside cards and modal rows.
fn mini_icon_btn(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    color: Color32,
    p: &Palette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(20.0, 18.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(6),
            if hovered { p.card_hover } else { p.elevated },
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(
                1.0_f32,
                if hovered {
                    color.gamma_multiply(0.75)
                } else {
                    p.border
                },
            ),
            StrokeKind::Inside,
        );
        paint_icon(painter, rect.shrink(4.0), icon, color);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

/// Compact link pill button with a painted `ExternalLink` vector icon.
fn action_link_btn(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    p: &Palette,
) -> egui::Response {
    let font = egui::FontId::proportional(10.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font, color));
    let total_w = galley.size().x + 25.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w.max(50.0), 19.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            if hovered {
                color.gamma_multiply(0.18)
            } else {
                p.elevated
            },
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(
                1.0_f32,
                if hovered {
                    color.gamma_multiply(0.8)
                } else {
                    color.gamma_multiply(0.42)
                },
            ),
            StrokeKind::Inside,
        );
        let text_pos = Pos2::new(rect.min.x + 7.0, rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, color);
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.max.x - 14.0, rect.center().y - 4.5),
            Vec2::splat(9.0),
        );
        paint_icon(painter, icon_rect, Icon::ExternalLink, color);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Small outlined text pill button.
fn pill_text_btn(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    p: &Palette,
) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(10.5).strong().color(color))
            .fill(p.elevated)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(7))
            .min_size(Vec2::new(36.0, 19.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Prominent primary button with a painted vector icon + label.
fn primary_icon_text_btn(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    accent: Color32,
) -> egui::Response {
    let font = egui::FontId::proportional(11.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font, Color32::WHITE));
    let width = galley.size().x + 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(96.0), 25.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if hovered {
            accent.gamma_multiply(0.90)
        } else {
            accent
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + 9.0, rect.center().y - 5.5),
            Vec2::splat(11.0),
        );
        paint_icon(painter, icon_rect, icon, Color32::WHITE);
        painter.galley(
            Pos2::new(rect.min.x + 25.0, rect.center().y - galley.size().y * 0.5),
            galley,
            Color32::WHITE,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Quick Launch product pill with a glowing painted color dot.
fn quick_launch_pill(
    ui: &mut egui::Ui,
    label: &str,
    accent: Color32,
    p: &Palette,
) -> egui::Response {
    let font = egui::FontId::proportional(11.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font, p.text_primary));
    let width = galley.size().x + 30.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(12),
            if hovered { p.card_hover } else { p.card },
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(
                1.0_f32,
                if hovered {
                    accent
                } else {
                    accent.gamma_multiply(0.55)
                },
            ),
            StrokeKind::Inside,
        );
        draw_color_dot(
            painter,
            Pos2::new(rect.min.x + 11.0, rect.center().y),
            3.0,
            accent,
        );
        painter.galley(
            Pos2::new(rect.min.x + 20.0, rect.center().y - galley.size().y * 0.5),
            galley,
            p.text_primary,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn read_clipboard_text() -> Result<String, String> {
    let mut cb =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    cb.get_text()
        .map_err(|e| format!("Clipboard has no text: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_match_prioritizes_exact_and_prefix_matches() {
        let exact = fuzzy_match_score("gemini", "Gemini", "AI chat", "Link").unwrap();
        let prefix = fuzzy_match_score("gem", "Gemini", "AI chat", "Link").unwrap();
        let sub = fuzzy_match_score("chat", "Gemini", "AI chat", "Link").unwrap();
        let subseq = fuzzy_match_score("gmn", "Gemini", "AI chat", "Link").unwrap();
        assert!(exact > prefix);
        assert!(prefix > sub);
        assert!(sub > subseq);
        assert!(fuzzy_match_score("zzz", "Gemini", "AI chat", "Link").is_none());
    }

    #[test]
    fn format_usd_cost_formats_small_and_zero_values() {
        assert_eq!(format_usd_cost(0.0), "$0.0000");
        assert_eq!(format_usd_cost(0.0003), "$0.0003");
        assert_eq!(format_usd_cost(0.025), "$0.025");
    }
}

use super::*;

pub(super) const DOCK_NAMES: [&str; 5] = [
    "Scenes",
    "Sources",
    "Audio Mixer",
    "Scene Transitions",
    "Controls",
];

pub(super) fn menu_command(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    key: Option<&HotkeyBinding>,
) -> bool {
    let mut button =
        egui::Button::new(RichText::new(label).size(12.5)).min_size(Vec2::new(0.0, 25.0));
    if let Some(key) = key {
        button = button.shortcut_text(
            RichText::new(key.display_label())
                .color(TEXT_SECONDARY)
                .size(11.5),
        );
    }
    if ui.add_enabled(enabled, button).clicked() {
        ui.close_menu();
        return true;
    }
    false
}

fn checked(ui: &mut egui::Ui, label: &str, mut value: bool) -> bool {
    if ui.checkbox(&mut value, label).changed() {
        ui.close_menu();
        return true;
    }
    false
}

fn menu(ui: &mut egui::Ui, label: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.menu_button(RichText::new(label).size(12.5), |ui| {
        ui.set_min_width(208.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 25.0;
        content(ui);
    });
}

impl StudioLiteApp {
    pub(super) fn choose_source(&mut self, choice: AddSourceChoice) {
        match choice {
            AddSourceChoice::Layer(LayerKind::Group) => {
                let grp = ObsLayer {
                    id: next_unique_id("group"),
                    name: format!(
                        "Group {}",
                        self.active_scene()
                            .layers
                            .iter()
                            .filter(|l| l.kind == LayerKind::Group)
                            .count()
                            + 1
                    ),
                    kind: LayerKind::Group,
                    ..ObsLayer::default()
                };
                let id = grp.id.clone();
                self.active_scene_mut().layers.push(grp);
                self.selected_layer_id = Some(id);
                self.save_profile();
            }
            AddSourceChoice::Layer(LayerKind::MobileCast) => {
                if !self.mobile_cast_installed {
                    self.hub.open = true;
                } else {
                    self.add_source_kind = LayerKind::MobileCast;
                    self.add_source_idx = 0;
                    self.add_source_name =
                        format!("Mobile Cast {}", self.active_scene().layers.len() + 1);
                    self.show_add_source_modal = true;
                }
            }
            AddSourceChoice::Layer(kind) => {
                self.open_add_source_modal_for(kind);
                if matches!(
                    kind,
                    LayerKind::Monitor | LayerKind::Game | LayerKind::Window | LayerKind::Camera
                ) {
                    self.refresh_sources_silent();
                }
            }
            AddSourceChoice::Audio(kind) => {
                self.add_audio_kind = kind;
                self.add_audio_kind_locked = true;
                self.add_audio_idx = 0;
                self.add_audio_name = kind.label().to_string();
                self.refresh_sources_silent();
                self.show_add_audio_modal = true;
            }
        }
    }

    pub(super) fn open_scene_import(&mut self) {
        self.obs_import_collections = discover_obs_scene_collections();
        if self.obs_import_selected_path.is_empty()
            && let Some(first) = self.obs_import_collections.first()
        {
            self.obs_import_selected_path = first.path.to_string_lossy().into_owned();
        }
        self.obs_import_status = None;
        self.show_obs_import_modal = true;
    }

    pub(super) fn add_scene(&mut self) {
        let next_n = self.profile.scenes.len() + 1;
        self.profile.scenes.push(ObsScene {
            id: next_unique_id("scene"),
            name: format!("Scene {next_n}"),
            layers: Vec::new(),
        });
        self.profile.active_scene_idx = self.profile.scenes.len() - 1;
        self.selected_layer_id = None;
        if !self.studio_mode {
            self.program_scene_idx = self.profile.active_scene_idx;
            self.begin_scene_transition(false);
        }
        self.mark_scene_dirty();
    }

    pub(super) fn open_broadcast(&mut self) {
        self.show_manage_broadcast_modal = true;
        if !self.game_tags_fetched_session || self.profile.cached_game_tags.is_empty() {
            self.fetch_game_tags();
        }
        if self.logged_in && !self.boost_cards_fetched_session {
            self.fetch_boost_cards(false);
        }
    }

    pub(super) fn toggle_feed_popout(&mut self) {
        self.live_feed_popped_out = !self.live_feed_popped_out;
        self.live_feed_settings_open = false;
        self.live_feed_applied_transparency = None;
        self.live_feed_popout_icon_applied = false;
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        if menu_command(
            ui,
            "Undo",
            self.history.can_undo(),
            self.profile.hotkeys.get(HotkeyAction::Undo),
        ) {
            self.undo();
        }
        if menu_command(
            ui,
            "Redo",
            self.history.can_redo(),
            self.profile.hotkeys.get(HotkeyAction::Redo),
        ) {
            self.redo();
        }
        ui.separator();
        let layers = &self.active_scene().layers;
        if let Some(id) = &self.selected_layer_id
            && let Some(i) = layers.iter().position(|l| &l.id == id)
        {
            if let Some(action) = layer_menu_items(
                ui,
                &layers[i],
                i + 1 < layers.len(),
                i > 0,
                !self.visual_filter_clipboard.is_empty(),
                &self.profile.hotkeys,
            ) {
                let id = id.clone();
                self.apply_layer_action(&id, action);
            }
        } else {
            ui.label(
                RichText::new("Select a source to edit it")
                    .color(TEXT_SECONDARY)
                    .size(12.0),
            );
        }
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        if checked(ui, "Enable Preview", self.profile.preview_enabled) {
            self.execute_hotkey_action(HotkeyAction::TogglePreview);
        }
        if checked(ui, "Show Grid", self.profile.show_canvas_grid) {
            self.profile.show_canvas_grid = !self.profile.show_canvas_grid;
            self.save_profile();
        }
        if checked(ui, "Studio Mode", self.studio_mode) {
            self.execute_hotkey_action(HotkeyAction::ToggleStudioMode);
        }
        if checked(ui, "Eco Mode", self.profile.eco_mode) {
            self.execute_hotkey_action(HotkeyAction::ToggleEcoMode);
        }
        ui.separator();
        ui.add_enabled_ui(!self.is_live, |ui| {
            for (portrait, label) in [(false, "Landscape (16:9)"), (true, "Portrait (9:16)")] {
                let active = self.profile.is_portrait == portrait;
                if ui.radio(active, label).clicked() {
                    if !active {
                        self.apply_orientation(portrait);
                    }
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if menu_command(ui, "Scale to Window", true, None) {
            self.canvas_zoom = CanvasZoomMode::ScaleToWindow;
            self.canvas_pan = Vec2::ZERO;
        }
        if menu_command(ui, "Actual Size (100%)", true, None) {
            self.canvas_zoom = CanvasZoomMode::Manual(1.0);
            self.canvas_pan = Vec2::ZERO;
        }
    }

    fn docks_menu(&mut self, ui: &mut egui::Ui) {
        for (i, name) in DOCK_NAMES.iter().enumerate() {
            if checked(ui, name, !self.profile.hidden_docks[i]) {
                self.profile.hidden_docks[i] = !self.profile.hidden_docks[i];
                self.save_profile();
            }
        }
        if checked(ui, "Live Feed", self.profile.show_live_feed) {
            self.profile.show_live_feed = !self.profile.show_live_feed;
            self.save_profile();
        }
        ui.separator();
        if checked(
            ui,
            "Vertical Audio Mixer",
            self.profile.mixer_layout == AudioMixerLayout::Vertical,
        ) {
            self.toggle_mixer_layout();
        }
        if menu_command(
            ui,
            if self.live_feed_popped_out {
                "Dock Live Feed"
            } else {
                "Pop Out Live Feed"
            },
            self.profile.show_live_feed,
            None,
        ) {
            self.toggle_feed_popout();
        }
        ui.separator();
        if menu_command(ui, "Reset Docks", true, None) {
            self.profile.hidden_docks = [false; 5];
            self.profile.dock_layout = Default::default();
            self.profile.show_live_feed = true;
            self.profile.mixer_layout = AudioMixerLayout::Horizontal;
            if self.live_feed_popped_out {
                self.toggle_feed_popout();
            }
            self.save_profile();
        }
    }

    fn scenes_menu(&mut self, ui: &mut egui::Ui) {
        if menu_command(ui, "New Scene", true, None) {
            self.add_scene();
            self.execute_hotkey_action(HotkeyAction::RenameScene);
        }
        if menu_command(
            ui,
            "Rename Scene",
            true,
            self.profile.hotkeys.get(HotkeyAction::RenameScene),
        ) {
            self.execute_hotkey_action(HotkeyAction::RenameScene);
        }
        if menu_command(ui, "Import Scenes...", true, None) {
            self.open_scene_import();
        }
        ui.separator();
        let mut target = None;
        egui::ScrollArea::vertical()
            .max_height(290.0)
            .min_scrolled_height(290.0)
            .show(ui, |ui| {
                ui.set_width(222.0);
                for (i, scene) in self.profile.scenes.iter().enumerate() {
                    let mut button = egui::Button::new(&scene.name)
                        .selected(i == self.profile.active_scene_idx)
                        .truncate();
                    if i < 9 {
                        button = button.shortcut_text((i + 1).to_string());
                    }
                    if ui.add(button).on_hover_text(&scene.name).clicked() {
                        target = Some(i);
                        ui.close_menu();
                    }
                }
            });
        if let Some(i) = target {
            self.switch_scene(i);
        }
    }

    pub(super) fn ui_menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("studio_menus")
            .exact_height(31.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_DOCK)
                    .inner_margin(Margin::symmetric(8, 2))
                    .stroke(Stroke::new(1.0_f32, BORDER_DOCK)),
            )
            .show(ctx, |ui| {
                if self.any_modal_open() {
                    ui.disable();
                }
                egui::menu::bar(ui, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(9.0, 4.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    menu(ui, "File", |ui| {
                        if menu_command(ui, "Manage Broadcast...", true, None) {
                            self.open_broadcast();
                        }
                        if menu_command(ui, "TikTok Account...", true, None) {
                            self.show_account_modal = true;
                        }
                        ui.separator();
                        if menu_command(ui, "Settings...", true, None) {
                            self.show_settings_modal = true;
                        }
                        if menu_command(
                            ui,
                            "Exit",
                            !self.is_live && !self.is_recording && self.busy_label.is_none(),
                            None,
                        ) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                    menu(ui, "Edit", |ui| self.edit_menu(ui));
                    menu(ui, "View", |ui| self.view_menu(ui));
                    menu(ui, "Docks", |ui| self.docks_menu(ui));
                    menu(ui, "Scenes", |ui| self.scenes_menu(ui));
                    menu(ui, "Sources", |ui| {
                        if let Some(choice) =
                            sources_add_popup_menu(ui, |k| self.source_available(k))
                        {
                            self.choose_source(choice);
                        }
                    });
                    menu(ui, "Tools", |ui| {
                        if menu_command(ui, "Advanced Audio Properties...", true, None) {
                            self.show_advanced_audio_modal = true;
                        }
                        if menu_command(
                            ui,
                            "Refresh Devices",
                            self.busy_label.is_none() && self.bridge.is_some(),
                            None,
                        ) {
                            self.refresh_sources();
                        }
                        ui.separator();
                        if icon_label_button(
                            ui,
                            ObsIcon::CloudDownload,
                            "Extension Hub...",
                            ui.available_width(),
                            25.0,
                            true,
                        )
                        .clicked()
                        {
                            ui.close_menu();
                            self.hub.open = true;
                        }
                        if self.mobile_cast_installed
                            && menu_command(ui, "Mobile Cast...", true, None)
                        {
                            self.choose_source(AddSourceChoice::Layer(LayerKind::MobileCast));
                        }
                        if self.hub.wishes_active
                            && menu_command(ui, "Viewer Wishes...", true, None)
                        {
                            if let Some(layer) = self
                                .active_scene()
                                .layers
                                .iter()
                                .find(|l| l.kind == LayerKind::ViewerWishes)
                            {
                                self.edit_source_layer_id = Some(layer.id.clone());
                            } else {
                                self.choose_source(AddSourceChoice::Layer(LayerKind::ViewerWishes));
                            }
                        }
                        if menu_command(ui, "Boost Cards...", true, None) {
                            self.open_boost_cards();
                        }
                    });
                    menu(ui, "Help", |ui| {
                        for (label, tab) in [
                            ("Keyboard Shortcuts...", SettingsTab::Hotkeys),
                            ("Engine & Updates...", SettingsTab::Stream),
                            ("About / Legal", SettingsTab::About),
                        ] {
                            if menu_command(ui, label, true, None) {
                                self.settings_tab = tab;
                                self.show_settings_modal = true;
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(
                            ui,
                            ObsIcon::CloudDownload,
                            26.0,
                            Color32::from_rgb(53, 226, 225),
                            BG_ROW_SELECTED,
                            "Extension Hub",
                        )
                        .clicked()
                        {
                            self.hub.open = true;
                        }
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.active_scene().name)
                                    .color(TEXT_SECONDARY)
                                    .size(12.0),
                            )
                            .truncate(),
                        );
                        let (icon, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                        paint_icon(ui.painter(), icon, ObsIcon::Scene, TEXT_MUTED);
                    });
                });
            });
    }

    pub(super) fn open_boost_cards(&mut self) {
        self.show_boost_cards_modal = true;
        if self.logged_in && !self.boost_cards_fetched_session {
            self.fetch_boost_cards(false);
        }
    }
}

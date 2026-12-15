use super::*;

impl StudioLiteApp {
    /// Reads `.runtime/resources/app/package.json` (and optional `bridge.ready` version) and
    /// verifies it against `SUPPORTED_RUNTIME_VERSIONS`. Opens a clear dialog and blocks
    /// streaming when an unsupported runtime is detected.
    pub(in crate::app) fn check_staged_runtime_version_guard(
        &mut self,
        bridge_ready_ver: Option<&str>,
    ) -> bool {
        let pkg_path = self
            .project_root
            .join(".runtime")
            .join("resources")
            .join("app")
            .join("package.json");
        let staged_present = self.engine_standalone || pkg_path.is_file();
        if !staged_present && bridge_ready_ver.is_none() {
            self.runtime_version_unsupported = None;
            return true;
        }
        if staged_present {
            let staged_ver = read_staged_package_json_version(&self.project_root);
            if let Err(err) = validate_runtime_version(staged_ver.as_deref()) {
                self.runtime_version_unsupported = Some(err);
                self.show_unsupported_runtime_modal = true;
                return false;
            }
        }
        if let Some(br_ver) = bridge_ready_ver
            && let Err(err) = validate_runtime_version(Some(br_ver))
        {
            self.runtime_version_unsupported = Some(err);
            self.show_unsupported_runtime_modal = true;
            return false;
        }
        self.runtime_version_unsupported = None;
        true
    }

    pub(in crate::app) fn spawn_bridge_boot(project_root: PathBuf, tx: mpsc::Sender<WorkerMsg>) {
        thread::spawn(
            move || match BridgeClient::spawn_official_headless(&project_root) {
                Ok(client) => {
                    let client = Arc::new(client);
                    let ping = client
                        .call("bridge.ping", json!({}), Duration::from_secs(10))
                        .unwrap_or_else(|_| json!({}));
                    optimize_bridge_response_pids(&ping);
                    let auth = client
                        .call("auth.getStatus", json!({}), Duration::from_secs(14))
                        .ok();
                    let youtube_auth = client
                        .call("youtube.getAuthStatus", json!({}), Duration::from_secs(10))
                        .ok();
                    let _ = tx.send(WorkerMsg::BridgeReady {
                        client: Arc::clone(&client),
                        ping,
                        auth,
                        youtube_auth,
                    });
                    match client.call("mediasdk.listSources", json!({}), Duration::from_secs(40)) {
                        Ok(src) => {
                            optimize_bridge_response_pids(&src);
                            let mut catalog = parse_hardware_catalog(&src);
                            augment_catalog_with_win32_windows(&mut catalog);
                            let _ = tx.send(WorkerMsg::HardwareLoaded(Box::new(catalog)));
                        }
                        Err(err) => {
                            let _ = tx.send(WorkerMsg::Error(format!("Device scan failed: {err}")));
                        }
                    }
                }
                Err(err) => {
                    if err == ENGINE_NOT_INSTALLED_ERR {
                        let _ = tx.send(WorkerMsg::EngineNotInstalled);
                    } else {
                        let _ = tx.send(WorkerMsg::Error(err));
                    }
                }
            },
        );
    }

    pub(in crate::app) fn check_engine_updates(&mut self, auto_install: bool) {
        if self.engine_check_inflight || self.engine_download_inflight {
            return;
        }
        self.engine_check_inflight = true;
        self.engine_status_text = "Checking TikTok server...".into();
        let root = self.project_root.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = check_latest_tiktok_engine(&root);
            let _ = tx.send(WorkerMsg::EngineUpdateChecked {
                result,
                auto_install,
            });
        });
    }

    pub(in crate::app) fn start_engine_cdn_install(
        &mut self,
        release: EngineReleaseInfo,
        ctx: &egui::Context,
    ) {
        if self.engine_download_inflight
            || self.mobile_cast_inflight
            || self.hub.camera_busy
            || self.is_live
        {
            return;
        }
        // Gracefully shut down current engine so `.runtime` can be swapped cleanly
        if let Some(client) = self.bridge.take() {
            client.shutdown();
        }
        self.mediasdk_ready = false;
        self.ttnet_ready = false;
        self.metasec_ready = false;
        self.scene_synced_once = false;

        self.engine_download_inflight = true;
        self.engine_download_cancel.store(false, Ordering::SeqCst);
        self.engine_download_progress = Some(EngineDownloadProgress {
            stage: format!("Connecting to TikTok CDN (v{})...", release.version),
            downloaded_bytes: 0,
            total_bytes: 0,
            files_done: 0,
            files_total: 0,
        });
        self.engine_status_text = format!("Downloading engine v{}...", release.version);

        let root = self.project_root.clone();
        let tx = self.tx.clone();
        let cancel = Arc::clone(&self.engine_download_cancel);
        let egui_ctx = ctx.clone();
        thread::spawn(move || {
            let res = install_or_update_engine_from_cdn(&root, &release, &cancel, |prog| {
                let _ = tx.send(WorkerMsg::EngineDownloadProgress(prog));
                egui_ctx.request_repaint();
            });
            let _ = tx.send(WorkerMsg::EngineInstallFinished(res));
            egui_ctx.request_repaint();
        });
    }

    pub(in crate::app) fn start_mobile_cast_download(&mut self, ctx: &egui::Context) {
        if self.mobile_cast_inflight || self.engine_download_inflight || self.hub.camera_busy {
            return;
        }
        self.mobile_cast_inflight = true;
        self.mobile_cast_cancel.store(false, Ordering::SeqCst);
        self.mobile_cast_progress = Some(EngineDownloadProgress {
            stage: "Preparing Mobile Casting pack (~6.5 MB)...".into(),
            downloaded_bytes: 0,
            total_bytes: 0,
            files_done: 0,
            files_total: 0,
        });
        self.mobile_cast_status = "Downloading Mobile Casting (iOS & Android)...".into();

        let root = self.project_root.clone();
        let tx = self.tx.clone();
        let cancel = Arc::clone(&self.mobile_cast_cancel);
        let egui_ctx = ctx.clone();
        thread::spawn(move || {
            let res = install_mobile_casting_from_cdn(&root, &cancel, |prog| {
                let _ = tx.send(WorkerMsg::MobileCastProgress(prog));
                egui_ctx.request_repaint();
            });
            let _ = tx.send(WorkerMsg::MobileCastFinished(res));
            egui_ctx.request_repaint();
        });
    }

    pub(in crate::app) fn save_profile(&self) {
        save_profile_to_disk(&self.project_root, &self.profile);
    }

    pub(in crate::app) fn active_scene(&self) -> &ObsScene {
        let idx = self
            .profile
            .active_scene_idx
            .min(self.profile.scenes.len().saturating_sub(1));
        &self.profile.scenes[idx]
    }

    pub(in crate::app) fn active_scene_mut(&mut self) -> &mut ObsScene {
        let len = self.profile.scenes.len();
        let idx = self.profile.active_scene_idx.min(len.saturating_sub(1));
        &mut self.profile.scenes[idx]
    }

    pub(in crate::app) fn mark_scene_dirty(&mut self) {
        self.scene_dirty = true;
        self.save_profile();
    }

    pub(in crate::app) fn open_add_source_modal_for(&mut self, kind: LayerKind) {
        self.add_source_kind = kind;
        self.open_add_source_modal();
    }

    pub(in crate::app) fn layer_from_candidate(
        &self,
        cand: SourceCandidate,
        name: &str,
    ) -> ObsLayer {
        let cw = self.profile.width as f32;
        let ch = self.profile.height as f32;
        let is_cam = cand.kind == LayerKind::Camera;
        let mut layer = ObsLayer {
            id: next_unique_id("layer"),
            name: if name.trim().is_empty() {
                layer_display_name(&cand.label).to_string()
            } else {
                name.trim().to_string()
            },
            kind: cand.kind,
            source_key: cand.key,
            payload: cand.payload,
            x: if is_cam { cw - 500.0 } else { 0.0 },
            y: if is_cam { ch - 300.0 } else { 0.0 },
            width: if is_cam { 480.0 } else { cw },
            height: if is_cam { 270.0 } else { ch },
            source_width: cand.source_width,
            source_height: cand.source_height,
            ..ObsLayer::default()
        };
        if !is_cam {
            layer.apply_default_framing(cw, ch);
        }
        layer
    }

    pub(in crate::app) fn try_auto_select_game_tag(&mut self, layer: &ObsLayer) {
        if layer.kind != LayerKind::Game {
            return;
        }
        let target = app_target_from_source_payload(&layer.payload, &layer.name);
        let exe_name = target
            .as_ref()
            .map_or_else(String::new, |t| t.exe_name.clone());
        let window_title = target
            .as_ref()
            .map(|t| t.window_title.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| layer_display_name(&layer.name).to_string());
        if self.profile.cached_game_tags.is_empty() {
            self.pending_game_tag_match = Some((exe_name, window_title));
            self.fetch_game_tags();
            return;
        }
        if let Some(tag) = match_game_tag(&self.profile.cached_game_tags, &exe_name, &window_title)
        {
            self.profile.game_tag_id = tag.id.clone();
            self.profile.game_tag_name = tag.name.clone();
        }
    }

    pub(in crate::app) fn fetch_game_tags(&mut self) {
        let Some(client) = self.bridge.clone() else {
            return;
        };
        if self.game_tags_inflight.swap(true, Ordering::SeqCst) {
            return;
        }
        let inflight = Arc::clone(&self.game_tags_inflight);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = client.call("webcast.getGameTags", json!({}), Duration::from_secs(20));
            inflight.store(false, Ordering::SeqCst);
            if let Ok(raw) = res {
                let tags = parse_game_tags(&raw);
                let _ = tx.send(WorkerMsg::GameTagsLoaded(tags));
            }
        });
    }

    pub(in crate::app) fn has_active_boost(&self) -> bool {
        self.is_live
            && self
                .active_boost_task_id
                .as_deref()
                .is_some_and(|t| !t.is_empty())
            && now_unix_secs() < self.active_boost_end_time
    }

    pub(in crate::app) fn clear_active_boost(&mut self) {
        self.active_boost_task_id = None;
        self.active_boost_end_time = 0;
        self.boosted_users = 0;
        if let Ok(mut guard) = self.active_boost_shared.lock() {
            *guard = None;
        }
    }

    pub(in crate::app) fn fetch_boost_cards(&mut self, report_error: bool) {
        if !self.logged_in {
            return;
        }
        let Some(client) = self.bridge.clone() else {
            if report_error {
                self.error_banner = Some("Studio is still starting.".into());
            }
            return;
        };
        if self.boost_cards_inflight.swap(true, Ordering::SeqCst) {
            return;
        }
        let params = if self.is_live && !self.active_room_id.is_empty() {
            json!({ "roomId": self.active_room_id })
        } else {
            json!({})
        };
        let inflight = Arc::clone(&self.boost_cards_inflight);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = client.call("webcast.getBoostCards", params, Duration::from_secs(18));
            match res {
                Ok(raw) => {
                    if raw["ok"].as_bool().unwrap_or(false) {
                        let cards = parse_boost_cards(&raw);
                        let _ = tx.send(WorkerMsg::BoostCardsLoaded(cards));
                    } else if report_error {
                        let msg = raw["message"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Could not load boost cards.");
                        let _ = tx.send(WorkerMsg::Error(msg.to_string()));
                    }
                }
                Err(err) => {
                    if report_error {
                        let _ = tx.send(WorkerMsg::Error(format!(
                            "Could not load boost cards: {err}"
                        )));
                    }
                }
            }
            inflight.store(false, Ordering::SeqCst);
        });
    }

    pub(in crate::app) fn consume_boost_card(&mut self, card_id: String, task_id: String) {
        let Some(client) = self.bridge.clone() else {
            self.error_banner = Some("Studio is still starting.".into());
            return;
        };
        if !self.is_live || self.active_room_id.is_empty() {
            self.error_banner = Some("Go live first.".into());
            return;
        }
        if self.has_active_boost() {
            self.error_banner = Some("Already active.".into());
            return;
        }
        if self.boost_consume_inflight.swap(true, Ordering::SeqCst) {
            return;
        }
        let fallback_duration = self
            .boost_cards
            .iter()
            .find(|c| c.id == card_id)
            .map_or(0, |c| c.effective_duration_sec);
        let room_id = self.active_room_id.clone();
        self.busy_label = Some("Activating boost...".into());
        self.error_banner = None;

        let inflight = Arc::clone(&self.boost_consume_inflight);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut params = json!({
                "roomId": room_id,
                "cardId": card_id,
            });
            if !task_id.is_empty()
                && let Some(obj) = params.as_object_mut()
            {
                obj.insert("taskId".into(), Value::String(task_id.clone()));
            }
            let res = client.call("webcast.consumeBoostCard", params, Duration::from_secs(18));
            inflight.store(false, Ordering::SeqCst);
            match res {
                Ok(raw) => {
                    if raw["ok"].as_bool().unwrap_or(false) {
                        let resp_task_id = parse_json_id(&raw["taskId"]);
                        let effective_task_id = if !resp_task_id.is_empty() {
                            resp_task_id
                        } else if !task_id.is_empty() {
                            task_id
                        } else {
                            card_id
                        };
                        let raw_end = parse_json_i64(&raw["endTime"]);
                        let mut end_time = if raw_end >= 1_000_000_000_000 {
                            raw_end / 1000
                        } else {
                            raw_end
                        };
                        if end_time <= 0 && fallback_duration > 0 {
                            end_time = now_unix_secs() + fallback_duration;
                        }
                        let _ = tx.send(WorkerMsg::BoostCardConsumed {
                            task_id: effective_task_id,
                            end_time,
                        });
                    } else {
                        let msg = raw["message"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Boost card failed.");
                        let _ = tx.send(WorkerMsg::Error(msg.to_string()));
                    }
                }
                Err(err) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Boost card failed: {err}")));
                }
            }
        });
    }

    pub(in crate::app) fn push_new_layer(&mut self, layer: ObsLayer) {
        let id = layer.id.clone();
        if matches!(layer.kind, LayerKind::Game | LayerKind::Window) {
            self.pending_auto_frame_layers.insert(id.clone());
        }
        if layer.kind == LayerKind::Game {
            self.try_auto_select_game_tag(&layer);
        }
        self.active_scene_mut().layers.push(layer);
        self.selected_layer_id = Some(id);
        self.mark_scene_dirty();
    }

    /// Empty-stage quick add: a Display goes straight in, other kinds open Add Source.
    pub(in crate::app) fn quick_add_source(&mut self, kind: LayerKind) {
        if kind == LayerKind::Monitor
            && let Some(mon) = self.catalog.monitors.first().cloned()
        {
            let layer = self.layer_from_candidate(mon, "");
            self.push_new_layer(layer);
            return;
        }
        self.open_add_source_modal_for(kind);
        if kind == LayerKind::Camera {
            self.refresh_sources_silent();
        }
    }

    pub(in crate::app) fn snapshot(&self) -> SceneSnapshot {
        SceneSnapshot {
            scenes: self.profile.scenes.clone(),
            active_scene_idx: self.profile.active_scene_idx,
        }
    }

    pub(in crate::app) fn history_rebase(&mut self) {
        self.history_baseline = self.snapshot();
    }

    /// Turns a finished edit into one undo step. Runs once per frame but waits while the
    /// pointer is held, text is being typed, or a key nudge burst is still going.
    pub(in crate::app) fn history_tick(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.pointer.any_down())
            || text_input_focused(ctx)
            || Instant::now() < self.history_hold_until
        {
            return;
        }
        self.history_flush();
    }

    pub(in crate::app) fn history_flush(&mut self) {
        if self.profile.scenes != self.history_baseline.scenes {
            let now = self.snapshot();
            let before = std::mem::replace(&mut self.history_baseline, now);
            self.history.record(before);
        } else {
            self.history_baseline.active_scene_idx = self.profile.active_scene_idx;
        }
    }

    pub(in crate::app) fn undo(&mut self) {
        self.history_flush();
        let current = self.snapshot();
        if let Some(prev) = self.history.undo(current) {
            self.restore_snapshot(prev);
        }
    }

    pub(in crate::app) fn redo(&mut self) {
        self.history_flush();
        let current = self.snapshot();
        if let Some(next) = self.history.redo(current) {
            self.restore_snapshot(next);
        }
    }

    pub(in crate::app) fn restore_snapshot(&mut self, snap: SceneSnapshot) {
        if snap.scenes.is_empty() {
            return;
        }
        self.active_drag = None;
        self.snap_guides = SnapGuides::default();
        self.profile.active_scene_idx = snap.active_scene_idx.min(snap.scenes.len() - 1);
        self.profile.scenes = snap.scenes;
        self.history_rebase();
        let keep = self
            .selected_layer_id
            .as_ref()
            .is_some_and(|id| self.active_scene().layers.iter().any(|l| &l.id == id));
        if !keep {
            self.selected_layer_id = self.active_scene().layers.last().map(|l| l.id.clone());
        }
        if self
            .edit_source_layer_id
            .as_ref()
            .is_some_and(|id| !self.active_scene().layers.iter().any(|l| &l.id == id))
        {
            self.edit_source_layer_id = None;
        }
        self.scene_rename_idx = None;
        self.mark_scene_dirty();
        self.trigger_scene_sync();
    }

    pub(in crate::app) fn userdata_dir(&self) -> PathBuf {
        userdata_dir(&self.project_root)
    }

    pub(in crate::app) fn generated_assets_dir(&self) -> PathBuf {
        self.userdata_dir().join("generated")
    }

    pub(in crate::app) fn program_scene_idx_safe(&self) -> usize {
        if self.studio_mode {
            self.program_scene_idx
                .min(self.profile.scenes.len().saturating_sub(1))
        } else {
            self.profile
                .active_scene_idx
                .min(self.profile.scenes.len().saturating_sub(1))
        }
    }

    pub(in crate::app) fn regenerate_generated_layer_asset(&mut self, layer_id: &str) -> bool {
        let gen_dir = self.generated_assets_dir();
        let image_cache = Arc::clone(&self.local_image_cache);
        let Some(layer) = self
            .active_scene_mut()
            .layers
            .iter_mut()
            .find(|l| l.id == layer_id)
        else {
            return false;
        };
        match layer.kind {
            LayerKind::Color => {
                let w = layer.source_width.round().clamp(16.0, 1920.0) as u32;
                let h = layer.source_height.round().clamp(16.0, 1920.0) as u32;
                if let Ok((path, rw, rh)) =
                    render_color_source_png(&gen_dir, &layer.id, layer.color_rgba, w, h)
                {
                    let p_str = path.to_string_lossy().into_owned();
                    if let Ok(mut cache) = image_cache.lock() {
                        cache.invalidate_path(&p_str);
                    }
                    layer.image_path = p_str.clone();
                    layer.source_key = p_str.clone();
                    layer.payload = json!({ "path": p_str });
                    layer.source_width = rw as f32;
                    layer.source_height = rh as f32;
                    return true;
                }
            }
            LayerKind::Text => {
                let spec = TextRenderSpec {
                    text: layer.text_content.clone(),
                    font_family: layer.text_font_family.clone(),
                    font_size: layer.text_font_size,
                    bold: layer.text_bold,
                    italic: layer.text_italic,
                    color: layer.text_color,
                    bg_color: layer.text_bg_color,
                    outline: layer.text_outline,
                    outline_color: layer.text_outline_color,
                };
                if let Ok((path, rw, rh)) = render_text_gdi_png(&gen_dir, &layer.id, &spec) {
                    let p_str = path.to_string_lossy().into_owned();
                    if let Ok(mut cache) = image_cache.lock() {
                        cache.invalidate_path(&p_str);
                    }
                    layer.image_path = p_str.clone();
                    layer.source_key = p_str.clone();
                    layer.payload = json!({ "path": p_str });
                    layer.source_width = rw as f32;
                    layer.source_height = rh as f32;
                    if !layer.ratio_locked && !layer.locked {
                        layer.width = rw as f32;
                        layer.height = rh as f32;
                    }
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    pub(in crate::app) fn sample_alert_item(kind: LiveFeedKind) -> LiveFeedItem {
        match kind {
            LiveFeedKind::Gift => LiveFeedItem {
                id: "900002".into(),
                kind: LiveFeedKind::Gift,
                user_id: String::new(),
                username: "ZallGaming".into(),
                display_id: "zallgaming".into(),
                text: "Sent Rose x5".into(),
                gift_id: "5655".into(),
                gift_name: "Rose".into(),
                group_id: String::new(),
                count: 5,
                diamonds: 5,
                repeat_end: true,
                avatar_url: String::new(),
                avatar_fallback_urls: Vec::new(),
                is_follower: true,
                badge_level: 12,
                fan_tier: String::new(),
            },
            LiveFeedKind::Share => LiveFeedItem {
                id: "900003".into(),
                kind: LiveFeedKind::Share,
                user_id: String::new(),
                username: "ZallGaming".into(),
                display_id: "zallgaming".into(),
                text: "Shared the LIVE stream!".into(),
                gift_id: String::new(),
                gift_name: String::new(),
                group_id: String::new(),
                count: 1,
                diamonds: 0,
                repeat_end: true,
                avatar_url: String::new(),
                avatar_fallback_urls: Vec::new(),
                is_follower: false,
                badge_level: 0,
                fan_tier: String::new(),
            },
            _ => LiveFeedItem {
                id: "900001".into(),
                kind: LiveFeedKind::Follow,
                user_id: String::new(),
                username: "ZallGaming".into(),
                display_id: "zallgaming".into(),
                text: "Followed your channel".into(),
                gift_id: String::new(),
                gift_name: String::new(),
                group_id: String::new(),
                count: 1,
                diamonds: 0,
                repeat_end: true,
                avatar_url: String::new(),
                avatar_fallback_urls: Vec::new(),
                is_follower: true,
                badge_level: 0,
                fan_tier: String::new(),
            },
        }
    }

    pub(in crate::app) fn enqueue_alert_item(&mut self, item: LiveFeedItem) {
        if self.alert_queue.len() >= 32 {
            self.alert_queue.pop_front();
        }
        self.alert_queue.push_back(item);
    }

    pub(in crate::app) fn trigger_test_alert(&mut self, id: &str, kind: LiveFeedKind) {
        let Some(layer) = self
            .active_scene()
            .layers
            .iter()
            .find(|l| l.id == id && l.kind == LayerKind::AlertBox)
        else {
            return;
        };
        let duration = Duration::from_secs_f32(layer.alert_duration_sec.clamp(2.0, 15.0));
        let mut item = Self::sample_alert_item(kind);
        item.id = next_unique_id("test");
        self.test_alert = Some((id.to_owned(), item, Instant::now() + duration));
    }

    pub(in crate::app) fn tick_alert_box_layers(&mut self) {
        if self.test_alert.as_ref().is_some_and(|(id, _, end)| {
            Instant::now() >= *end || !self.active_scene().layers.iter().any(|l| l.id == *id)
        }) {
            self.test_alert = None;
        }
        let max_dur_secs = self
            .active_scene()
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::AlertBox)
            .map(|l| l.alert_duration_sec.clamp(2.0, 15.0))
            .fold(0.0_f32, f32::max);

        if max_dur_secs <= 0.0 {
            // No AlertBox layer in active scene; expire stale queue cheaply.
            if let Some((_, started)) = &self.active_alert
                && started.elapsed() >= Duration::from_secs(5)
            {
                self.active_alert = None;
            }
            return;
        }

        if let Some((_, started)) = &self.active_alert
            && started.elapsed() >= Duration::from_secs_f32(max_dur_secs)
        {
            self.active_alert = None;
        }
        if self.active_alert.is_none()
            && let Some(next) = self.alert_queue.pop_front()
        {
            self.active_alert = Some((next, Instant::now()));
        }

        let bg_path = self
            .profile
            .live_feed_settings
            .alert_bg_image_path
            .trim()
            .to_string();
        if !bg_path.is_empty()
            && self
                .alert_bg_cached_image
                .as_ref()
                .is_none_or(|(p, _)| p != &bg_path)
        {
            self.alert_bg_cached_image = std::fs::read(&bg_path)
                .ok()
                .and_then(|b| image::load_from_memory(&b).ok())
                .map(|img| (bg_path.clone(), img.to_rgba8()));
        } else if bg_path.is_empty() {
            self.alert_bg_cached_image = None;
        }
        let alert_css = self.profile.live_feed_settings.alert_custom_css.clone();
        let bg_override_rgba = self
            .profile
            .live_feed_settings
            .alert_use_custom_bg_color
            .then_some(self.profile.live_feed_settings.alert_bg_rgba);
        let style_sig = format!("{alert_css}|{bg_path}|{bg_override_rgba:?}");

        let gen_dir = self.generated_assets_dir();
        let mut updates = Vec::new();
        let scene_idx = self
            .profile
            .active_scene_idx
            .min(self.profile.scenes.len() - 1);
        for layer in &self.profile.scenes[scene_idx].layers {
            if layer.kind != LayerKind::AlertBox {
                continue;
            }
            let layer_id = &layer.id;
            let light_card = layer.alert_light_card;
            let show_follow = layer.alert_show_follow;
            let show_gift = layer.alert_show_gift;
            let preview_always = layer.alert_preview_always;
            // A manual test is scoped to the edited layer and never consumes a LIVE event.
            let sample = self
                .test_alert
                .as_ref()
                .filter(|(id, _, _)| id == layer_id)
                .map(|(_, item, _)| item);
            let matched = sample.or_else(|| {
                self.active_alert
                    .as_ref()
                    .filter(|(item, start)| {
                        start.elapsed().as_secs_f32() < layer.alert_duration_sec.clamp(2.0, 15.0)
                            && match item.kind {
                                LiveFeedKind::Follow => show_follow,
                                LiveFeedKind::Gift => show_gift,
                                LiveFeedKind::Share => layer.alert_show_share,
                                _ => false,
                            }
                    })
                    .map(|(item, _)| item)
            });
            // Keep Alert Box cleanly transparent when idle (both offline and LIVE) unless the user
            // clicks Test, receives a real Follow/Gift/Share, or pins "Keep preview visible".
            let show_idle_preview = preview_always;
            let preview_fallback = if matched.is_none() && show_idle_preview {
                let fallback_kind = if show_follow {
                    LiveFeedKind::Follow
                } else if show_gift {
                    LiveFeedKind::Gift
                } else {
                    LiveFeedKind::Share
                };
                Some(Self::sample_alert_item(fallback_kind))
            } else {
                None
            };
            let display_item = matched.or(preview_fallback.as_ref());

            let has_avatar = display_item
                .map(|it| {
                    !it.avatar_url.is_empty() && self.avatar_raw_images.contains_key(&it.avatar_url)
                })
                .unwrap_or(false);
            let render_key = match display_item {
                Some(it) => format!(
                    "show:{}:{:?}:{}:{}:{}:{}:{}:{style_sig}",
                    it.id, it.kind, it.count, it.diamonds, light_card, has_avatar, self.is_live
                ),
                None => format!("empty:{light_card}:{}", self.is_live),
            };
            if self.alert_last_rendered_key.get(layer_id) == Some(&render_key)
                && !layer.image_path.is_empty()
            {
                continue;
            }
            // Always switch files per layer, even when several alerts update in the same frame.
            let slot = u8::from(layer.image_path.ends_with("_0.png"));
            let key = layer_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_");
            let out_path = gen_dir.join(format!("alert_{key}_{slot}.png"));
            let result = match display_item {
                Some(it) => {
                    let (alert_kind, body_text) = match it.kind {
                        LiveFeedKind::Gift => {
                            let body = if it.diamonds > 0 {
                                format!(
                                    "Sent {} x{} ({} diamonds)",
                                    it.gift_name, it.count, it.diamonds
                                )
                            } else {
                                format!("Sent {} x{}", it.gift_name, it.count)
                            };
                            (AlertKind::Gift, body)
                        }
                        LiveFeedKind::Share => {
                            (AlertKind::Share, "Shared the LIVE stream!".to_string())
                        }
                        _ => (
                            AlertKind::Follow,
                            "New follower! Followed your channel".to_string(),
                        ),
                    };
                    let av_img = if it.avatar_url.is_empty() {
                        None
                    } else {
                        self.avatar_raw_images.get(&it.avatar_url)
                    };
                    let compiled_theme = compile_feed_theme_css(&alert_css, light_card);
                    render_alert_box_png(
                        &out_path,
                        &AlertCardSpec {
                            kind: alert_kind,
                            username: &it.username,
                            body_text: &body_text,
                            count: it.count,
                            diamonds: it.diamonds,
                            light_card,
                            avatar: av_img,
                            theme: Some(&compiled_theme),
                            bg_override_rgba,
                            bg_image: self.alert_bg_cached_image.as_ref().map(|(_, im)| im),
                        },
                    )
                }
                None => render_transparent_alert_png(&out_path),
            };
            self.alert_last_rendered_key
                .insert(layer_id.clone(), render_key);
            if let Err(err) = result {
                self.error_banner = Some(format!("Alert Box: {err}"));
                continue;
            }
            let p_str = out_path.to_string_lossy().into_owned();
            if let Ok(mut cache) = self.local_image_cache.lock() {
                cache.invalidate_path(&p_str);
            }
            updates.push((layer_id.clone(), p_str));
        }

        if updates.is_empty() {
            return;
        }
        self.preview_scene_gen = self.preview_scene_gen.wrapping_add(1);
        self.last_preview_tick = Instant::now() - Duration::from_secs(1);
        // Only the generated asset changes. Keep transient frames out of undo history.
        for scene in [
            self.profile.scenes.get_mut(scene_idx),
            self.history_baseline.scenes.get_mut(scene_idx),
        ]
        .into_iter()
        .flatten()
        {
            for (id, path) in &updates {
                if let Some(layer) = scene.layers.iter_mut().find(|l| l.id == *id) {
                    layer.image_path.clone_from(path);
                    layer.source_key.clone_from(path);
                    layer.payload = json!({"path":path});
                }
            }
        }
        if scene_idx != self.program_scene_idx_safe() {
            return;
        }
        self.program_scene_gen = self.program_scene_gen.wrapping_add(1);
        if self.sync_inflight.load(Ordering::SeqCst) {
            self.scene_dirty = true;
        }
        if let Some(client) = self.bridge.clone() {
            thread::spawn(move || {
                for (layer_id, p_str) in updates {
                    let _ = client.call(
                        "mediasdk.setImageFile",
                        json!({ "clientId": layer_id, "path": p_str }),
                        Duration::from_secs(3),
                    );
                }
            });
        }
    }

    pub(in crate::app) fn transition_bridge_json(&self) -> Value {
        let tr = &self.profile.transition;
        let rgb = ((tr.color[0] as u32) << 16) | ((tr.color[1] as u32) << 8) | (tr.color[2] as u32);
        let file_path = match tr.kind {
            SceneTransitionKind::Stinger => tr.stinger_path.trim(),
            SceneTransitionKind::LumaWipe => tr.luma_path.trim(),
            _ => "",
        };
        json!({
            "kind": tr.kind.bridge_key(),
            "durationMs": tr.duration_ms,
            "direction": tr.direction,
            "color": rgb,
            "filePath": file_path,
            "middleProgress": tr.stinger_point.clamp(0.05, 0.95),
            "invert": tr.luma_invert,
            "softness": tr.luma_softness.clamp(0.0, 1.0),
            "moveType": tr.move_type,
            "easing": tr.easing,
        })
    }

    pub(in crate::app) fn apply_scene_transition_to_bridge(&self) {
        let Some(client) = self.bridge.clone() else {
            return;
        };
        let payload = self.transition_bridge_json();
        thread::spawn(move || {
            let _ = client.call(
                "mediasdk.applySceneTransition",
                payload,
                Duration::from_secs(5),
            );
        });
    }

    pub(in crate::app) fn ensure_stinger_preview_loaded(&mut self, auto_apply_duration: bool) {
        if self.profile.transition.kind != SceneTransitionKind::Stinger {
            return;
        }
        let path = self.profile.transition.stinger_path.trim().to_string();
        if path.is_empty() || !Path::new(&path).exists() {
            self.stinger_preview_path.clear();
            self.stinger_preview_frames.clear();
            self.stinger_preview_loading_path = None;
            self.stinger_last_frame_idx = None;
            return;
        }
        if self.stinger_preview_path == path && self.stinger_preview_frames.len() >= 2 {
            return;
        }
        if self.stinger_preview_loading_path.as_deref() == Some(path.as_str()) {
            return;
        }
        let Some(client) = self.bridge.clone() else {
            return;
        };
        self.stinger_preview_loading_path = Some(path.clone());
        let duration_ms = self.profile.transition.duration_ms.clamp(200, 10_000);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = client.call(
                "mediasdk.prepareStingerPreview",
                json!({
                    "filePath": path,
                    "maxWidth": 640,
                    "maxHeight": 360,
                    "fps": 30,
                    "durationMs": duration_ms,
                }),
                Duration::from_secs(20),
            );
            let mut frames = Vec::new();
            let mut detected_duration_ms = 0u32;
            if let Ok(raw) = res
                && raw["ok"].as_bool().unwrap_or(false)
            {
                detected_duration_ms = raw["durationMs"].as_u64().unwrap_or(0) as u32;
                if let Some(arr) = raw["framePaths"].as_array() {
                    for v in arr {
                        if let Some(fp) = v.as_str()
                            && let Some(img) =
                                load_image_file_to_color_image(Path::new(fp), Some((640, 360)))
                        {
                            frames.push(img);
                        }
                    }
                }
            }
            let _ = tx.send(WorkerMsg::StingerPreviewReady {
                path,
                frames,
                detected_duration_ms,
                auto_apply_duration,
            });
        });
    }

    pub(in crate::app) fn begin_scene_transition(&mut self, target_program: bool) {
        let incoming_idx = if target_program {
            self.program_scene_idx_safe()
        } else {
            self.profile.active_scene_idx
        };
        let incoming_has_visuals = self
            .available_layers(incoming_idx)
            .iter()
            .any(|l| l.visible && l.kind.is_visual_renderable());

        if target_program {
            self.program_scene_gen = self.program_scene_gen.wrapping_add(1);
        } else {
            self.preview_scene_gen = self.preview_scene_gen.wrapping_add(1);
        }
        // Dispatch an immediate capture of the incoming scene so the transition starts with zero lag
        self.last_preview_tick = Instant::now() - Duration::from_secs(1);

        let tr = self.profile.transition.clone();
        if tr.kind == SceneTransitionKind::Stinger && !tr.stinger_path.trim().is_empty() {
            let stinger_trimmed = tr.stinger_path.trim();
            if self.stinger_preview_path == stinger_trimmed
                && self.stinger_preview_frames.len() >= 2
            {
                // 60 FPS GPU-composited Stinger preview right on the live stage (no slow disk snapshot)
                self.sdk_transition_preview_until = None;
                self.stinger_last_frame_idx = None;
                let from_texture = if target_program {
                    let old = self.program_preview_texture.take();
                    self.program_tex_slot ^= 1;
                    old
                } else {
                    let old = self.preview_texture.take();
                    self.preview_tex_slot ^= 1;
                    old
                };
                let now = Instant::now();
                self.active_transition = Some(ActiveTransitionAnim {
                    kind: SceneTransitionKind::Stinger,
                    duration_ms: tr.duration_ms.clamp(200, 10_000),
                    direction: tr.direction,
                    color: tr.color,
                    middle_progress: tr.stinger_point.clamp(0.05, 0.95),
                    target_program,
                    from_texture,
                    created_at: now,
                    started_at: Some(now),
                });
                return;
            }
            // Preview cache not ready yet: trigger background extraction and fall back to SDK preview.
            self.ensure_stinger_preview_loaded(false);
            self.active_transition = None;
            let total_ms = u64::from(tr.duration_ms.clamp(200, 10_000)) + 700;
            self.sdk_transition_preview_until =
                Some(Instant::now() + Duration::from_millis(total_ms));
            return;
        }
        if tr.kind == SceneTransitionKind::Cut {
            self.active_transition = None;
            if !incoming_has_visuals {
                if target_program {
                    self.program_preview_texture = None;
                } else {
                    self.preview_texture = None;
                }
            }
            return;
        }

        // Preserve the last rendered frame as an independent GPU texture handle before swapping slots
        let from_texture = if target_program {
            let old = self.program_preview_texture.take();
            self.program_tex_slot ^= 1;
            old
        } else {
            let old = self.preview_texture.take();
            self.preview_tex_slot ^= 1;
            old
        };

        let now = Instant::now();
        self.active_transition = Some(ActiveTransitionAnim {
            kind: tr.kind,
            duration_ms: tr.duration_ms.clamp(50, 10_000),
            direction: tr.direction,
            color: tr.color,
            middle_progress: tr.stinger_point.clamp(0.05, 0.95),
            target_program,
            from_texture,
            created_at: now,
            started_at: if incoming_has_visuals {
                None
            } else {
                Some(now)
            },
        });
    }

    pub(in crate::app) fn execute_studio_transition(&mut self) {
        self.program_scene_idx = self
            .profile
            .active_scene_idx
            .min(self.profile.scenes.len().saturating_sub(1));
        self.begin_scene_transition(true);
        self.scene_dirty = true;
        self.trigger_scene_sync();
    }

    pub(in crate::app) fn switch_scene(&mut self, idx: usize) {
        if idx >= self.profile.scenes.len() || idx == self.profile.active_scene_idx {
            return;
        }
        self.profile.active_scene_idx = idx;
        if self.hub.wishes_active && self.profile.download_gift_images {
            self.invalidate_visible_wishes();
        }
        self.active_drag = None;
        self.scene_rename_idx = None;
        self.selected_layer_id = self.active_scene().layers.last().map(|l| l.id.clone());
        if !self.studio_mode {
            self.program_scene_idx = idx;
            self.begin_scene_transition(false);
            self.mark_scene_dirty();
            self.trigger_scene_sync();
        } else {
            self.preview_scene_gen = self.preview_scene_gen.wrapping_add(1);
            self.last_preview_tick = Instant::now() - Duration::from_secs(1);
            self.save_profile();
        }
    }

    pub(in crate::app) fn begin_scene_rename(&mut self, idx: usize) {
        if let Some(scene) = self.profile.scenes.get(idx) {
            self.scene_rename_buf = scene.name.clone();
            self.scene_rename_idx = Some(idx);
            self.scene_rename_needs_focus = true;
        }
    }

    pub(in crate::app) fn remove_scene(&mut self, idx: usize) {
        if self.profile.scenes.len() <= 1 || idx >= self.profile.scenes.len() {
            return;
        }
        self.profile.scenes.remove(idx);
        if self.profile.active_scene_idx >= self.profile.scenes.len() {
            self.profile.active_scene_idx = self.profile.scenes.len() - 1;
        } else if self.profile.active_scene_idx > idx {
            self.profile.active_scene_idx -= 1;
        }
        self.scene_rename_idx = None;
        self.selected_layer_id = self.active_scene().layers.last().map(|l| l.id.clone());
        self.mark_scene_dirty();
        self.trigger_scene_sync();
    }

    pub(in crate::app) fn nudge_selected(&mut self, dx: i32, dy: i32, fast: bool) {
        let Some(sel_id) = self.selected_layer_id.clone() else {
            return;
        };
        let mut moved = None;
        if let Some(l) = self
            .active_scene_mut()
            .layers
            .iter_mut()
            .find(|l| l.id == sel_id && !l.locked)
        {
            nudge_layer(l, dx, dy, fast);
            moved = Some(l.clone());
        }
        if let Some(l) = moved {
            self.pending_auto_frame_layers.remove(&l.id);
            self.history_hold_until = Instant::now() + Duration::from_millis(600);
            self.push_single_layer_transform(&l);
            self.save_profile();
        }
    }

    pub(in crate::app) fn apply_layer_action(&mut self, id: &str, action: LayerAction) {
        let cw = self.profile.width as f32;
        let ch = self.profile.height as f32;
        let Some(pos) = self.active_scene().layers.iter().position(|l| l.id == id) else {
            return;
        };
        match action {
            LayerAction::Properties => {
                self.selected_layer_id = Some(id.to_string());
                self.edit_source_layer_id = Some(id.to_string());
                self.refresh_sources_silent();
            }
            LayerAction::Filters => {
                self.selected_layer_id = Some(id.to_string());
                self.edit_source_filters_layer_id = Some(id.to_string());
                self.selected_visual_filter_id = self.active_scene().layers[pos]
                    .filters
                    .first()
                    .map(|f| f.id.clone());
            }
            LayerAction::CopyFilters => {
                self.visual_filter_clipboard = self.active_scene().layers[pos].filters.clone();
            }
            LayerAction::PasteFilters => {
                if !self.visual_filter_clipboard.is_empty() {
                    let cloned: Vec<VisualFilterConfig> = self
                        .visual_filter_clipboard
                        .iter()
                        .map(|f| {
                            let mut c = f.clone();
                            c.id = next_unique_id("vflt");
                            c
                        })
                        .collect();
                    self.active_scene_mut().layers[pos].filters = cloned;
                    self.mark_scene_dirty();
                }
            }
            LayerAction::Fit
            | LayerAction::Fill
            | LayerAction::Stretch
            | LayerAction::Center
            | LayerAction::FlipH
            | LayerAction::FlipV
            | LayerAction::Reset => {
                self.pending_auto_frame_layers.remove(id);
                let layer = &mut self.active_scene_mut().layers[pos];
                match action {
                    LayerAction::Fit => layer.fit_to_canvas(cw, ch),
                    LayerAction::Fill => layer.fill_to_canvas(cw, ch),
                    LayerAction::Stretch => layer.stretch_to_canvas(cw, ch),
                    LayerAction::Center => layer.center_on_canvas(cw, ch),
                    LayerAction::FlipH => layer.flip_h = !layer.flip_h,
                    LayerAction::FlipV => layer.flip_v = !layer.flip_v,
                    LayerAction::Reset => layer.reset_crop_and_transform(cw, ch),
                    _ => unreachable!(),
                }
                let updated = layer.clone();
                self.push_single_layer_transform(&updated);
                self.save_profile();
            }
            LayerAction::ToggleVisible => {
                let layer = &mut self.active_scene_mut().layers[pos];
                layer.visible = !layer.visible;
                // Reject in-flight images of the old scene, including hidden group children.
                self.preview_scene_gen = self.preview_scene_gen.wrapping_add(1);
                self.preview_texture = None;
                self.last_preview_tick = Instant::now() - Duration::from_secs(1);
                if !self.studio_mode {
                    self.active_transition = None;
                    self.scene_dirty = true;
                    self.trigger_scene_sync();
                }
                self.save_profile();
            }
            LayerAction::ToggleLock | LayerAction::ToggleRatioLock => {
                let layer = &mut self.active_scene_mut().layers[pos];
                if action == LayerAction::ToggleLock {
                    layer.locked = !layer.locked;
                } else {
                    layer.ratio_locked = !layer.ratio_locked;
                }
                self.pending_auto_frame_layers.remove(id);
                self.save_profile();
            }
            LayerAction::Duplicate => {
                let copy =
                    duplicate_layer(&self.active_scene().layers[pos], next_unique_id("layer"));
                let new_id = copy.id.clone();
                self.active_scene_mut().layers.insert(pos + 1, copy);
                if self.active_scene().layers[pos + 1].kind == LayerKind::ViewerWishes {
                    self.refresh_wishes(&new_id);
                }
                self.selected_layer_id = Some(new_id);
                self.mark_scene_dirty();
            }
            LayerAction::MoveUp => {
                if move_item(&mut self.active_scene_mut().layers, pos, pos + 1) {
                    self.mark_scene_dirty();
                }
            }
            LayerAction::MoveDown => {
                if pos > 0 && move_item(&mut self.active_scene_mut().layers, pos, pos - 1) {
                    self.mark_scene_dirty();
                }
            }
            LayerAction::Remove => {
                self.active_scene_mut().layers.remove(pos);
                self.wish_session.rounds.remove(id);
                self.pending_auto_frame_layers.remove(id);
                if self.edit_source_layer_id.as_deref() == Some(id) {
                    self.edit_source_layer_id = None;
                }
                if self.edit_source_filters_layer_id.as_deref() == Some(id) {
                    self.edit_source_filters_layer_id = None;
                }
                for l in &mut self.active_scene_mut().layers {
                    if l.group_id.as_deref() == Some(id) {
                        l.group_id = None;
                    }
                }
                if self.active_drag.as_ref().is_some_and(|d| d.layer_id == id) {
                    self.active_drag = None;
                }
                self.selected_layer_id = self.active_scene().layers.last().map(|l| l.id.clone());
                self.mark_scene_dirty();
            }
        }
    }

    pub(in crate::app) fn any_modal_open(&self) -> bool {
        self.pending_confirm.is_some()
            || self.hub.open
            || self.show_obs_import_modal
            || self.engine_bootstrap_open
            || self.show_unsupported_runtime_modal
            || self.edit_source_layer_id.is_some()
            || self.edit_source_filters_layer_id.is_some()
            || self.edit_audio_channel_id.is_some()
            || self.edit_audio_filters_channel_id.is_some()
            || self.show_add_source_modal
            || self.show_add_audio_modal
            || self.show_manage_broadcast_modal
            || self.show_advanced_audio_modal
            || self.show_boost_cards_modal
            || self.show_settings_modal
            || self.show_account_modal
    }

    pub(in crate::app) fn close_top_modal(&mut self) -> bool {
        if self.pending_confirm.take().is_some() {
            return true;
        }
        if self.edit_source_filters_layer_id.take().is_some() {
            return true;
        }
        if self.edit_audio_filters_channel_id.take().is_some() {
            return true;
        }
        if self.edit_source_layer_id.take().is_some() {
            return true;
        }
        if self.edit_audio_channel_id.take().is_some() {
            return true;
        }
        for flag in [
            &mut self.hub.open,
            &mut self.show_obs_import_modal,
            &mut self.show_add_source_modal,
            &mut self.show_add_audio_modal,
            &mut self.show_advanced_audio_modal,
            &mut self.show_manage_broadcast_modal,
            &mut self.show_boost_cards_modal,
            &mut self.show_settings_modal,
            &mut self.show_account_modal,
            &mut self.live_feed_settings_open,
        ] {
            if *flag {
                *flag = false;
                return true;
            }
        }
        false
    }

    pub(in crate::app) fn open_add_source_modal(&mut self) {
        self.add_source_idx = 0;
        self.add_source_capture_audio = false;
        self.add_source_name = format!(
            "{} {}",
            self.add_source_kind.obs_name(),
            self.active_scene().layers.len() + 1
        );
        if self.add_source_kind == LayerKind::Browser {
            let (bw, bh) =
                default_browser_source_dimensions(self.profile.width, self.profile.height);
            self.add_source_browser_url.clear();
            self.add_source_browser_css.clear();
            self.add_source_browser_muted = false;
            self.add_source_browser_w = bw;
            self.add_source_browser_h = bh;
        }
        self.show_add_source_modal = true;
    }
}

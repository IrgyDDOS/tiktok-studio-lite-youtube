use super::*;

pub(super) fn render_qr_texture(ctx: &egui::Context, content: &str) -> Option<TextureHandle> {
    let code = QrCode::new(content.as_bytes()).ok()?;
    let width = code.width();
    let quiet = 4usize;
    let scale = 6usize;
    let side = (width + quiet * 2) * scale;
    let mut pixels = vec![Color32::WHITE; side * side];

    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = (x + quiet) * scale + dx;
                        let py = (y + quiet) * scale + dy;
                        pixels[py * side + px] = Color32::from_rgb(12, 14, 18);
                    }
                }
            }
        }
    }

    let img = ColorImage {
        size: [side, side],
        pixels,
    };
    Some(ctx.load_texture("tiktok_login_qr", img, TextureOptions::NEAREST))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedQrPayload {
    token: String,
    client_secret: String,
    qr_url: String,
    qr_png_base64: String,
}

fn parse_qr_response_payload(res: &Value) -> Option<ParsedQrPayload> {
    let data = &res["data"];
    let token = data["token"].as_str().unwrap_or("").trim().to_string();
    let client_secret = data["clientSecret"].as_str().unwrap_or("").to_string();
    let qr_url = data["qrcode_index_url"].as_str().unwrap_or("").to_string();
    let qr_png_base64 = data["qrPngBase64"]
        .as_str()
        .or_else(|| data["qrcode"].as_str().filter(|s| !s.starts_with("http")))
        .unwrap_or("")
        .to_string();
    if token.is_empty() || (qr_url.is_empty() && qr_png_base64.is_empty()) {
        None
    } else {
        Some(ParsedQrPayload {
            token,
            client_secret,
            qr_url,
            qr_png_base64,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedAuthFields {
    logged_in: bool,
    uid: String,
    nickname: String,
    avatar_url: String,
}

fn parse_auth_status_fields(auth: &Value) -> ParsedAuthFields {
    let logged_in = auth["loggedIn"].as_bool().unwrap_or(false);
    if !logged_in {
        return ParsedAuthFields {
            logged_in: false,
            uid: String::new(),
            nickname: String::new(),
            avatar_url: String::new(),
        };
    }
    ParsedAuthFields {
        logged_in: true,
        uid: auth["uid"].as_str().unwrap_or("").trim().to_string(),
        nickname: auth["nickname"].as_str().unwrap_or("").trim().to_string(),
        avatar_url: auth["avatarUrl"].as_str().unwrap_or("").trim().to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedYoutubeAuthFields {
    logged_in: bool,
    has_client_config: bool,
    client_id_preview: String,
    channel_title: String,
    channel_handle: String,
    has_ingest: bool,
    is_streaming: bool,
    stream_id: String,
    broadcast_id: String,
    watch_url: String,
}

fn parse_youtube_auth_fields(val: &Value) -> ParsedYoutubeAuthFields {
    let logged_in = val["loggedIn"].as_bool().unwrap_or(false);
    let ch = &val["channel"];
    ParsedYoutubeAuthFields {
        logged_in,
        has_client_config: val["hasClientConfig"].as_bool().unwrap_or(false),
        client_id_preview: val["clientIdPreview"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string(),
        channel_title: if logged_in {
            ch["title"].as_str().unwrap_or("").trim().to_string()
        } else {
            String::new()
        },
        channel_handle: if logged_in {
            ch["handle"].as_str().unwrap_or("").trim().to_string()
        } else {
            String::new()
        },
        has_ingest: logged_in && val["hasIngest"].as_bool().unwrap_or(false),
        is_streaming: val["isStreaming"].as_bool().unwrap_or(false),
        stream_id: val["streamId"].as_str().unwrap_or("").trim().to_string(),
        broadcast_id: val["broadcastId"].as_str().unwrap_or("").trim().to_string(),
        watch_url: val["watchUrl"].as_str().unwrap_or("").trim().to_string(),
    }
}

impl StudioLiteApp {
    pub(in crate::app) fn youtube_is_ready(&self) -> bool {
        match self.profile.youtube.auth_mode {
            YoutubeAuthMode::GoogleAccount => self.yt_logged_in,
            YoutubeAuthMode::StreamKey => !self.profile.youtube.stream_key.trim().is_empty(),
        }
    }

    pub(in crate::app) fn youtube_effective_title(&self) -> String {
        if !self.profile.youtube.sync_title_with_tiktok
            && !self.profile.youtube.custom_title.trim().is_empty()
        {
            self.profile.youtube.custom_title.trim().to_string()
        } else if !self.profile.room_title.trim().is_empty() {
            self.profile.room_title.trim().to_string()
        } else {
            "Live Stream".to_string()
        }
    }

    pub(in crate::app) fn apply_youtube_auth_json(&mut self, val: &Value) {
        let parsed = parse_youtube_auth_fields(val);
        self.yt_logged_in = parsed.logged_in;
        self.yt_has_oauth_client = parsed.has_client_config;
        self.yt_client_id_preview = parsed.client_id_preview;
        self.yt_channel_title = parsed.channel_title;
        self.yt_channel_handle = parsed.channel_handle;
        self.yt_has_ingest = parsed.has_ingest;
        if parsed.is_streaming {
            self.yt_is_live = true;
            if !parsed.stream_id.is_empty() {
                self.yt_stream_id = parsed.stream_id;
            }
            if !parsed.broadcast_id.is_empty() {
                self.yt_broadcast_id = parsed.broadcast_id;
            }
            if !parsed.watch_url.is_empty() {
                self.yt_watch_url = parsed.watch_url;
            }
        }
        if self.profile.youtube.last_channel_title != self.yt_channel_title
            || self.profile.youtube.last_channel_handle != self.yt_channel_handle
        {
            self.profile.youtube.last_channel_title = self.yt_channel_title.clone();
            self.profile.youtube.last_channel_handle = self.yt_channel_handle.clone();
            self.save_profile();
        }
    }

    pub(in crate::app) fn save_youtube_oauth_client_raw(&mut self, payload: Value) {
        let Some(client) = self.bridge.clone() else {
            self.yt_error = Some("Studio is still starting.".into());
            return;
        };
        self.yt_busy = true;
        self.yt_error = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            match client.call("youtube.saveOAuthClient", payload, Duration::from_secs(10)) {
                Ok(status) => {
                    let _ = tx.send(WorkerMsg::YoutubeAuthUpdated(status));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::YoutubeLiveError(format!(
                        "Google OAuth config failed: {e}"
                    )));
                }
            }
        });
    }

    pub(in crate::app) fn start_youtube_google_login(&mut self) {
        let Some(client) = self.bridge.clone() else {
            self.yt_error = Some("Studio is still starting.".into());
            return;
        };
        let mut params = json!({});
        let cid = self.yt_oauth_client_id_input.trim().to_string();
        let csec = self.yt_oauth_client_secret_input.trim().to_string();
        if !cid.is_empty() {
            params["clientId"] = Value::String(cid);
            if !csec.is_empty() {
                params["clientSecret"] = Value::String(csec);
            }
        }
        self.yt_busy = true;
        self.yt_error = None;
        self.busy_label = Some("Signing in to Google...".into());
        let tx = self.tx.clone();
        thread::spawn(move || {
            match client.call("youtube.startGoogleLogin", params, Duration::from_secs(200)) {
                Ok(status) => {
                    let _ = tx.send(WorkerMsg::YoutubeAuthUpdated(status));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::YoutubeLiveError(format!(
                        "Google sign-in failed: {e}"
                    )));
                }
            }
        });
    }

    pub(in crate::app) fn logout_youtube_account(&mut self) {
        let Some(client) = self.bridge.clone() else {
            self.yt_logged_in = false;
            self.yt_channel_title.clear();
            self.yt_channel_handle.clear();
            return;
        };
        self.yt_busy = true;
        self.yt_error = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            match client.call("youtube.logout", json!({}), Duration::from_secs(12)) {
                Ok(status) => {
                    let _ = tx.send(WorkerMsg::YoutubeAuthUpdated(status));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::YoutubeLiveError(format!(
                        "YouTube sign-out failed: {e}"
                    )));
                }
            }
        });
    }

    pub(in crate::app) fn spawn_youtube_client_json_picker(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let ps_cmd = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'Google OAuth JSON (*.json)|*.json|All files (*.*)|*.*'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }";
            let mut cmd = Command::new(studio_core::engine_updater::windows_powershell_exe());
            studio_core::hide_console_window(&mut cmd);
            if let Ok(out) = cmd
                .args(["-NoProfile", "-NonInteractive", "-Sta", "-Command", ps_cmd])
                .output()
            {
                let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !picked.is_empty() {
                    let _ = tx.send(WorkerMsg::YoutubeClientJsonPicked(picked));
                }
            }
        });
    }
    pub(in crate::app) fn spawn_youtube_thumbnail_picker(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let ps_cmd = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'YouTube Thumbnail (*.jpg;*.jpeg;*.png)|*.jpg;*.jpeg;*.png|All files (*.*)|*.*'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }";
            let mut cmd = Command::new(studio_core::engine_updater::windows_powershell_exe());
            studio_core::hide_console_window(&mut cmd);
            if let Ok(out) = cmd
                .args(["-NoProfile", "-NonInteractive", "-Sta", "-Command", ps_cmd])
                .output()
            {
                let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !picked.is_empty() {
                    let _ = tx.send(WorkerMsg::YoutubeThumbnailPicked(picked));
                }
            }
        });
    }

    pub(in crate::app) fn fetch_youtube_broadcasts(&mut self) {
        if !self.yt_logged_in || self.yt_broadcasts_loading {
            return;
        }
        let Some(client) = self.bridge.clone() else {
            return;
        };
        self.yt_broadcasts_loading = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut list = Vec::new();
            if let Ok(resp) = client.call("youtube.listBroadcasts", json!({}), Duration::from_secs(15))
                && let Some(arr) = resp["broadcasts"].as_array()
            {
                for item in arr {
                    let id = item["id"].as_str().unwrap_or("").trim().to_string();
                    if id.is_empty() {
                        continue;
                    }
                    list.push(YoutubeBroadcastItem {
                        id,
                        title: item["title"]
                            .as_str()
                            .unwrap_or("Untitled Broadcast")
                            .trim()
                            .to_string(),
                        privacy_status: item["privacyStatus"]
                            .as_str()
                            .unwrap_or("public")
                            .trim()
                            .to_string(),
                        scheduled_start_time: item["scheduledStartTime"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .to_string(),
                    });
                }
            }
            let _ = tx.send(WorkerMsg::YoutubeBroadcastsLoaded(list));
        });
    }

    pub(in crate::app) fn ensure_yt_thumbnail_texture(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<egui::TextureId> {
        let path = self.profile.youtube.thumbnail_path.trim().to_string();
        if path.is_empty() {
            self.yt_thumb_preview = None;
            return None;
        }
        if let Some((cached_path, tex)) = &self.yt_thumb_preview
            && cached_path == &path
        {
            return Some(tex.id());
        }
        if let Some(img) = load_image_file_to_color_image(Path::new(&path), Some((256, 144))) {
            let tex = ctx.load_texture("yt_thumb_preview", img, TextureOptions::LINEAR);
            let id = tex.id();
            self.yt_thumb_preview = Some((path, tex));
            Some(id)
        } else {
            self.yt_thumb_preview = None;
            None
        }
    }

    pub(super) fn import_original_session(&mut self) {
        let own_pid = self.bridge.as_ref().map_or(0, |b| b.child_pid());
        let allowed = if own_pid > 0 { vec![own_pid] } else { vec![] };
        if let Err(e) = check_no_conflicting_tiktok_studio(&allowed) {
            self.error_banner = Some(e);
            return;
        }
        let Some(orig_dir) = default_original_tiktok_appdata() else {
            self.error_banner = Some("AppData folder not found.".into());
            return;
        };
        if let Some(old) = self.bridge.take() {
            old.shutdown();
        }
        let dst = self.userdata_dir();
        match copy_original_session_storage(&orig_dir, &dst) {
            Ok(_) => {
                self.error_banner = None;
                self.busy_label = Some("Importing session...".into());
                Self::spawn_bridge_boot(self.project_root.clone(), self.tx.clone());
            }
            Err(e) => {
                self.error_banner = Some(e);
                Self::spawn_bridge_boot(self.project_root.clone(), self.tx.clone());
            }
        }
    }

    pub(super) fn start_browser_login(&mut self) {
        let Some(client) = self.bridge.clone() else {
            return;
        };
        self.busy_label = Some("Signing in...".into());
        self.error_banner = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            match client.call("auth.openBrowserLogin", json!({}), Duration::from_secs(300)) {
                Ok(_) => {
                    let auth = client
                        .call("auth.getStatus", json!({}), Duration::from_secs(14))
                        .unwrap_or_else(|_| json!({"loggedIn": false}));
                    let _ = tx.send(WorkerMsg::AuthUpdated(auth));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Sign-in failed: {e}")));
                }
            }
        });
    }

    pub(super) fn request_qr_login(&mut self) {
        let Some(client) = self.bridge.clone() else {
            return;
        };
        self.busy_label = Some("Loading QR...".into());
        self.error_banner = None;
        self.qr_scan_status = "loading".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            match client.call("auth.getQrCode", json!({}), Duration::from_secs(18)) {
                Ok(res) => match parse_qr_response_payload(&res) {
                    Some(parsed) => {
                        let _ = tx.send(WorkerMsg::QrReady {
                            qr_url: parsed.qr_url,
                            qr_png_base64: parsed.qr_png_base64,
                            token: parsed.token,
                            client_secret: parsed.client_secret,
                        });
                    }
                    None => {
                        let _ = tx.send(WorkerMsg::Error(
                            "QR code unavailable. Try Browser Login or Import Session.".into(),
                        ));
                    }
                },
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("QR request failed: {e}")));
                }
            }
        });
    }

    pub(super) fn poll_qr_if_needed(&mut self) {
        let Some(token) = self.qr_token.clone() else {
            return;
        };
        if self.last_qr_poll.elapsed() < Duration::from_millis(1600) {
            return;
        }
        if self.qr_poll_inflight.swap(true, Ordering::SeqCst) {
            return;
        }
        self.last_qr_poll = Instant::now();
        let Some(client) = self.bridge.clone() else {
            self.qr_poll_inflight.store(false, Ordering::SeqCst);
            return;
        };
        let secret = self.qr_client_secret.clone();
        let inflight = Arc::clone(&self.qr_poll_inflight);
        let tx = self.tx.clone();

        thread::spawn(move || {
            if let Ok(res) = client.call(
                "auth.checkQrConnect",
                json!({ "token": token, "clientSecret": secret }),
                Duration::from_secs(12),
            ) {
                let status = res["data"]["status"].as_str().unwrap_or("new").to_string();
                let auth = if status == "confirmed" {
                    if res["auth"].is_object() {
                        Some(res["auth"].clone())
                    } else {
                        client
                            .call("auth.getStatus", json!({}), Duration::from_secs(12))
                            .ok()
                    }
                } else {
                    None
                };
                let _ = tx.send(WorkerMsg::QrPollState { status, auth });
            }
            inflight.store(false, Ordering::SeqCst);
        });
    }

    pub(super) fn logout_account(&mut self) {
        self.logged_in = false;
        self.uid.clear();
        self.nickname.clear();
        self.profile.last_nickname.clear();
        self.profile.last_uid.clear();
        self.boost_cards.clear();
        self.boost_cards_fetched_session = false;
        self.clear_active_boost();
        self.save_profile();

        let Some(client) = self.bridge.clone() else {
            return;
        };
        self.busy_label = Some("Signing out...".into());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = client.call("auth.logout", json!({}), Duration::from_secs(10));
            let _ = tx.send(WorkerMsg::AuthUpdated(json!({
                "loggedIn": false,
                "uid": "",
                "nickname": ""
            })));
        });
    }

    pub(super) fn apply_auth_json(&mut self, auth: &Value) {
        let parsed = parse_auth_status_fields(auth);
        self.logged_in = parsed.logged_in;
        if parsed.logged_in {
            if !parsed.uid.is_empty() {
                self.uid = parsed.uid;
            }
            if !parsed.nickname.is_empty() {
                self.nickname = parsed.nickname;
            }
            if !parsed.avatar_url.is_empty() {
                self.host_avatar_url = parsed.avatar_url.clone();
                for item in &mut self.live_feed.items {
                    if item.kind == LiveFeedKind::HostChat && item.avatar_url.is_empty() {
                        item.avatar_url = parsed.avatar_url.clone();
                    }
                }
            }
            if self.profile.last_nickname != self.nickname || self.profile.last_uid != self.uid {
                self.profile.last_nickname = self.nickname.clone();
                self.profile.last_uid = self.uid.clone();
                self.save_profile();
            }
        } else {
            self.uid.clear();
            self.nickname.clear();
            self.host_avatar_url.clear();
            self.boost_cards.clear();
            self.boost_cards_fetched_session = false;
            self.clear_active_boost();
            if !self.profile.last_nickname.is_empty() || !self.profile.last_uid.is_empty() {
                self.profile.last_nickname.clear();
                self.profile.last_uid.clear();
                self.save_profile();
            }
        }
    }
    pub(super) fn ui_modal_account_and_qr(&mut self, ctx: &egui::Context) {
        if !self.show_account_modal {
            return;
        }
        let mut open = self.show_account_modal;
        show_studio_modal(
            ctx,
            "obs_account_modal",
            "Accounts",
            None,
            430.0,
            &mut open,
            |ui, inner_w| {
                ui.label(
                    RichText::new("TikTok Account")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(12.5),
                );
                ui.add_space(4.0);
                if self.logged_in {
                    egui::Frame::new()
                        .fill(BG_STAGE)
                        .stroke(Stroke::new(1.0_f32, BORDER_DOCK))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                paint_status_pill(
                                    ui,
                                    STATE_EMERALD,
                                    Color32::from_rgb(17, 34, 28),
                                    Color32::from_rgb(26, 58, 46),
                                    STATE_EMERALD,
                                    "Connected",
                                );
                                ui.label(
                                    RichText::new(format_account_handle(&self.nickname, &self.uid))
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(13.5),
                                );
                            });
                            if !self.uid.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("ID {}", self.uid))
                                        .color(TEXT_MUTED)
                                        .size(11.5),
                                );
                            }
                        });
                    ui.add_space(8.0);
                    if ui
                        .add_enabled(!self.is_live, egui::Button::new("Sign Out TikTok"))
                        .clicked()
                    {
                        self.logout_account();
                    }
                } else {
                    let can_act = self.busy_label.is_none() && !self.is_live;

                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(can_act, egui::Button::new("Import Session"))
                            .clicked()
                        {
                            self.import_original_session();
                        }
                        if ui
                            .add_enabled(
                                can_act && self.bridge.is_some(),
                                egui::Button::new("Browser Login"),
                            )
                            .clicked()
                        {
                            self.start_browser_login();
                        }
                        let qr_btn_lbl = if self.qr_texture.is_some() {
                            "Reload QR"
                        } else {
                            "QR Code"
                        };
                        if ui
                            .add_enabled(
                                can_act && self.bridge.is_some(),
                                egui::Button::new(qr_btn_lbl),
                            )
                            .clicked()
                        {
                            self.request_qr_login();
                        }
                    });

                    if let Some(tex_id) = self.qr_texture.as_ref().map(TextureHandle::id) {
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            ui.image((tex_id, Vec2::new(200.0, 200.0)));
                            ui.add_space(6.0);
                            match self.qr_scan_status.as_str() {
                                "scanned" => {
                                    ui.label(
                                        RichText::new("Confirm on your phone")
                                            .color(STATE_EMERALD)
                                            .strong(),
                                    );
                                }
                                "expired" | "refuse" => {
                                    ui.label(
                                        RichText::new("Code expired").color(STATE_RED).strong(),
                                    );
                                }
                                _ => {
                                    ui.label(
                                        RichText::new("Scan with TikTok app").color(TEXT_SECONDARY),
                                    );
                                }
                            }
                        });
                    }
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("YouTube (Google Account)")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(12.5),
                );
                ui.add_space(4.0);

                if self.yt_logged_in {
                    egui::Frame::new()
                        .fill(BG_STAGE)
                        .stroke(Stroke::new(1.0_f32, BORDER_DOCK))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                paint_status_pill(
                                    ui,
                                    STATE_EMERALD,
                                    Color32::from_rgb(17, 34, 28),
                                    Color32::from_rgb(26, 58, 46),
                                    STATE_EMERALD,
                                    "YouTube",
                                );
                                let ch_lbl = if !self.yt_channel_title.is_empty() {
                                    self.yt_channel_title.clone()
                                } else {
                                    "Google Account".to_string()
                                };
                                ui.label(
                                    RichText::new(ch_lbl)
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(13.0),
                                );
                            });
                            if !self.yt_channel_handle.is_empty() {
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(&self.yt_channel_handle)
                                        .color(TEXT_MUTED)
                                        .size(11.5),
                                );
                            }
                            if self.yt_has_ingest {
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("RTMP ingest & auto-broadcast ready")
                                        .color(STATE_EMERALD)
                                        .size(11.0),
                                );
                            }
                        });
                    ui.add_space(6.0);
                    if ui
                        .add_enabled(
                            !self.yt_is_live && !self.yt_busy,
                            egui::Button::new("Sign Out YouTube"),
                        )
                        .clicked()
                    {
                        self.logout_youtube_account();
                    }
                } else {
                    let can_yt = !self.yt_busy && !self.yt_is_live && self.bridge.is_some();
                    let can_google_login = can_yt
                        && (self.yt_has_oauth_client
                            || !self.yt_oauth_client_id_input.trim().is_empty());
                    let google_btn = egui::Button::new(
                        RichText::new("Connect Google Account (Browser)")
                            .color(Color32::WHITE)
                            .strong()
                            .size(12.5),
                    )
                    .fill(OBS_BLUE_SELECTED)
                    .stroke(Stroke::NONE)
                    .min_size(Vec2::new(inner_w, 30.0));
                    let resp = ui.add_enabled(can_google_login, google_btn);
                    if !can_google_login && !self.yt_busy {
                        resp.on_disabled_hover_text(
                            "Import client_secret.json (1x setup) below first, or use Manual Stream Key in Settings -> Stream.",
                        );
                    } else if resp.clicked() {
                        self.start_youtube_google_login();
                    }
                    ui.add_space(6.0);
                    if self.yt_has_oauth_client {
                        ui.label(
                            RichText::new(format!(
                                "OAuth ready ({}) — click above to pick your Google account in browser.",
                                self.yt_client_id_preview
                            ))
                            .color(STATE_EMERALD)
                            .size(11.0),
                        );
                    }
                    ui.collapsing("OAuth Client Setup (1x)", |ui| {
                        ui.small(
                            "Import your Google Cloud Desktop OAuth JSON once; after that sign-in is 1-click like OBS.",
                        );
                        ui.add_space(4.0);
                        if ui
                            .add_enabled(can_yt, egui::Button::new("Import client_secret.json..."))
                            .clicked()
                        {
                            self.spawn_youtube_client_json_picker();
                        }
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.yt_oauth_client_id_input)
                                .hint_text("Google OAuth Client ID...")
                                .desired_width((inner_w - 24.0).max(200.0)),
                        );
                        ui.add_space(3.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.yt_oauth_client_secret_input)
                                .hint_text("Google OAuth Client Secret (optional for PKCE)...")
                                .password(true)
                                .desired_width((inner_w - 24.0).max(200.0)),
                        );
                        ui.add_space(4.0);
                        let has_input = !self.yt_oauth_client_id_input.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_yt && has_input,
                                egui::Button::new("Save OAuth Client"),
                            )
                            .clicked()
                        {
                            let cid = self.yt_oauth_client_id_input.trim().to_string();
                            let csec = self.yt_oauth_client_secret_input.trim().to_string();
                            self.save_youtube_oauth_client_raw(json!({
                                "clientId": cid,
                                "clientSecret": csec,
                            }));
                        }
                    });
                }

                if let Some(yt_err) = &self.yt_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(yt_err).color(STATE_RED).size(11.0));
                }
            },
        );
        self.show_account_modal = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_qr_response_payload_handles_index_url_base64_fallback_and_rejects_incomplete() {
        let with_url = json!({
            "data": {
                "token": "tok_123",
                "clientSecret": "sec_abc",
                "qrcode_index_url": "https://www.tiktok.com/qr?token=tok_123",
                "qrcode": "https://ignored-when-http"
            }
        });
        let p = parse_qr_response_payload(&with_url).expect("valid qr url");
        assert_eq!(p.token, "tok_123");
        assert_eq!(p.client_secret, "sec_abc");
        assert_eq!(p.qr_url, "https://www.tiktok.com/qr?token=tok_123");
        assert!(p.qr_png_base64.is_empty());

        let with_b64 = json!({
            "data": {
                "token": "tok_456",
                "qrcode": "iVBORw0KGgoAAAANSUhEUg=="
            }
        });
        let p2 = parse_qr_response_payload(&with_b64).expect("valid qr base64 fallback");
        assert_eq!(p2.qr_png_base64, "iVBORw0KGgoAAAANSUhEUg==");

        assert!(parse_qr_response_payload(&json!({ "data": { "token": "" } })).is_none());
        assert!(
            parse_qr_response_payload(
                &json!({ "data": { "token": "t", "qrcode": "http://only-link" } })
            )
            .is_none()
        );
    }

    #[test]
    fn parse_auth_status_fields_trims_signed_in_and_clears_signed_out() {
        let signed_in = parse_auth_status_fields(&json!({
            "loggedIn": true,
            "uid": "  7012345  ",
            "nickname": "  hayzeed ",
            "avatarUrl": " https://p16-sign.tiktokcdn.com/a.jpg "
        }));
        assert!(signed_in.logged_in);
        assert_eq!(signed_in.uid, "7012345");
        assert_eq!(signed_in.nickname, "hayzeed");
        assert_eq!(signed_in.avatar_url, "https://p16-sign.tiktokcdn.com/a.jpg");

        let signed_out = parse_auth_status_fields(&json!({
            "loggedIn": false,
            "uid": "stale_uid",
            "nickname": "stale_name"
        }));
        assert!(!signed_out.logged_in);
        assert!(signed_out.uid.is_empty());
        assert!(signed_out.nickname.is_empty());
    }

    #[test]
    fn parse_youtube_auth_fields_handles_connected_and_disconnected_states() {
        let connected = parse_youtube_auth_fields(&json!({
            "loggedIn": true,
            "hasClientConfig": true,
            "clientIdPreview": "1234567890...googleusercontent",
            "hasIngest": true,
            "isStreaming": true,
            "streamId": "yt_1001",
            "broadcastId": "bc_abc",
            "watchUrl": "https://www.youtube.com/watch?v=bc_abc",
            "channel": {
                "title": "My Gaming Channel",
                "handle": "@mygaming"
            }
        }));
        assert!(connected.logged_in);
        assert!(connected.has_client_config);
        assert!(connected.has_ingest);
        assert!(connected.is_streaming);
        assert_eq!(connected.channel_title, "My Gaming Channel");
        assert_eq!(connected.channel_handle, "@mygaming");
        assert_eq!(connected.broadcast_id, "bc_abc");

        let disconnected = parse_youtube_auth_fields(&json!({
            "loggedIn": false,
            "hasClientConfig": true,
            "channel": { "title": "Stale" }
        }));
        assert!(!disconnected.logged_in);
        assert!(disconnected.has_client_config);
        assert!(disconnected.channel_title.is_empty());
        assert!(!disconnected.has_ingest);
    }
}

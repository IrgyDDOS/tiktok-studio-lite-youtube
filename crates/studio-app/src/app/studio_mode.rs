use super::*;

/// Converts raw internal/OS/IPC error messages into clean user-facing text without exposing
/// internal pipe paths, OS error codes, or raw exit codes in the UI banner.
fn friendly_user_error(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("named pipe")
        || lower.contains("\\\\.\\pipe\\")
        || lower.contains("bridge process disconnected")
        || lower.contains("bridge exited")
        || lower.contains("bridge is not connected")
    {
        return "Streaming engine failed to connect. Please restart the app.".into();
    }
    if lower.contains("timed out") {
        return "Request timed out. Please try again.".into();
    }
    let cleaned = if let Some(idx) = trimmed.find(" (os error ") {
        trimmed[..idx].trim_end()
    } else {
        trimmed
    };
    if cleaned.is_empty() {
        "Something went wrong. Please try again.".into()
    } else {
        cleaned.to_string()
    }
}

pub(super) fn detect_stinger_peak_cut_point(frames: &[ColorImage]) -> f32 {
    if frames.len() < 2 {
        return 0.5;
    }
    let mut scores = Vec::with_capacity(frames.len());
    let mut max_score = 0u64;
    for img in frames {
        let mut opaque = 0u64;
        for px in img.pixels.iter().step_by(4) {
            if px.a() >= 200 {
                opaque += 1;
            }
        }
        if opaque > max_score {
            max_score = opaque;
        }
        scores.push(opaque);
    }
    if max_score == 0 {
        return 0.5;
    }
    let threshold = (max_score * 95) / 100;
    let mut first_peak = 0usize;
    let mut last_peak = 0usize;
    let mut found = false;
    for (i, &sc) in scores.iter().enumerate() {
        if sc >= threshold {
            if !found {
                first_peak = i;
                found = true;
            }
            last_peak = i;
        }
    }
    let mid_idx = ((first_peak + last_peak) as f32) * 0.5;
    (mid_idx / ((frames.len() - 1) as f32)).clamp(0.10, 0.90)
}

pub(super) fn paint_stage_with_transition(
    painter: &egui::Painter,
    stage_rect: Rect,
    from_tex: Option<&TextureHandle>,
    to_tex: Option<&TextureHandle>,
    composite: TransitionComposite,
) {
    let tr_painter = painter.with_clip_rect(stage_rect);
    let draw_surface = |draw: TransitionLayerDraw, tex: Option<&TextureHandle>| {
        let a = (draw.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 0 {
            return;
        }
        if let Some(t) = tex {
            tr_painter.image(
                t.id(),
                draw.rect,
                draw.uv,
                Color32::from_rgba_unmultiplied(255, 255, 255, a),
            );
        } else {
            tr_painter.rect_filled(
                draw.rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(BG_CANVAS.r(), BG_CANVAS.g(), BG_CANVAS.b(), a),
            );
        }
    };

    if let Some(from_draw) = composite.from {
        draw_surface(from_draw, from_tex);
    }
    if let Some(to_draw) = composite.to {
        draw_surface(to_draw, to_tex);
    }
    if let Some(([r, g, b], alpha)) = composite.overlay_color {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a > 0 {
            tr_painter.rect_filled(
                stage_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(r, g, b, a),
            );
        }
    }
}

impl StudioLiteApp {
    pub(super) fn start_recording(&mut self) {
        let Some(client) = self.bridge.clone() else {
            self.error_banner = Some("Studio is still starting.".into());
            return;
        };
        let prog_layers = self.available_layers(self.program_scene_idx_safe());
        if !prog_layers.iter().any(|l| l.visible) {
            self.error_banner = Some("Add a visible source before recording.".into());
            return;
        }
        self.busy_label = Some("Starting recording...".into());
        self.error_banner = None;
        let width = self.profile.width;
        let height = self.profile.height;
        let bitrate = if self.profile.record_bitrate_kbps > 0 {
            self.profile.record_bitrate_kbps
        } else {
            self.profile.bitrate_kbps.max(8000)
        };
        let audio_bitrate = self.profile.audio_bitrate_kbps;
        let video_codec = self.profile.video_codec_name.clone();
        let out_dir = self.profile.record_output_dir.clone();
        let format = self.profile.record_format.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut params = json!({
                "width": width,
                "height": height,
                "bitrateKbps": bitrate,
                "audioBitrateKbps": audio_bitrate,
                "videoCodec": video_codec,
                "audioCodec": "FDK_AAC",
                "format": format,
            });
            if !out_dir.trim().is_empty()
                && let Some(obj) = params.as_object_mut()
            {
                obj.insert("outputDir".into(), Value::String(out_dir));
            }
            match client.call("mediasdk.startRecording", params, Duration::from_secs(15)) {
                Ok(raw) => {
                    let sid = raw["streamId"].as_str().unwrap_or("").to_string();
                    let path = raw["outputPath"].as_str().unwrap_or("").to_string();
                    let _ = tx.send(WorkerMsg::RecordingStarted {
                        stream_id: sid,
                        output_path: path,
                    });
                }
                Err(err) => {
                    let _ = tx.send(WorkerMsg::Error(format!(
                        "Could not start recording: {err}"
                    )));
                }
            }
        });
    }

    pub(super) fn stop_recording(&mut self) {
        let Some(client) = self.bridge.clone() else {
            self.is_recording = false;
            self.record_started_at = None;
            return;
        };
        self.busy_label = Some("Stopping recording...".into());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = client.call("mediasdk.stopRecording", json!({}), Duration::from_secs(10));
            let saved = res
                .ok()
                .and_then(|v| v["outputPath"].as_str().map(String::from))
                .unwrap_or_default();
            let _ = tx.send(WorkerMsg::RecordingStopped(saved));
        });
    }

    pub(super) fn start_live_broadcast(&mut self) {
        if !self.check_staged_runtime_version_guard(None) {
            if let Some(ref msg) = self.runtime_version_unsupported {
                self.error_banner = Some(msg.clone());
            }
            self.show_unsupported_runtime_modal = true;
            return;
        }
        let Some(client) = self.bridge.clone() else {
            self.error_banner = Some("Studio is still starting.".into());
            return;
        };
        if !self.logged_in {
            self.show_account_modal = true;
            self.error_banner = Some("Sign in before going live.".into());
            return;
        }
        if self.active_scene().layers.is_empty() {
            self.error_banner = Some("Add a source before going live.".into());
            return;
        }

        self.save_profile();

        let title = self.profile.room_title.clone();
        let game_tag_id = self.profile.game_tag_id.trim().to_string();
        let is_game_topic = self.profile.is_game_topic;
        let is_portrait = self.profile.is_portrait;
        let width = self.profile.width;
        let height = self.profile.height;
        let fps = self.profile.fps;
        let bitrate_kbps = self.profile.bitrate_kbps;
        let audio_bitrate_kbps = self.profile.audio_bitrate_kbps;
        let video_codec_name = self.profile.video_codec_name.clone();
        let preview_enabled = self.profile.preview_enabled;
        let uid = self.uid.clone();
        let auto_adapt_on = self.profile.auto_adapt_enabled;

        let prog_idx = self.program_scene_idx_safe();
        let prog_scene_id = self
            .profile
            .scenes
            .get(prog_idx)
            .map(|s| s.id.clone())
            .unwrap_or_else(|| format!("scene_{prog_idx}"));
        let transition_json = self.transition_bridge_json();
        let flat_live_layers = self.available_layers(prog_idx);
        let layers_json: Vec<Value> = flat_live_layers
            .iter()
            .map(ObsLayer::to_bridge_json)
            .collect();
        let audios_json: Vec<Value> = self
            .profile
            .audio_channels
            .iter()
            .map(ObsAudioChannel::to_bridge_json)
            .collect();

        self.clear_active_boost();
        let active_boost_shared = Arc::clone(&self.active_boost_shared);
        let stop_flag = Arc::new(AtomicBool::new(false));
        self.live_stop_flag = Some(Arc::clone(&stop_flag));
        self.busy_label = Some("Connecting...".into());
        self.error_banner = None;

        let tx = self.tx.clone();
        thread::spawn(move || {
            if let Err(e) = client.call(
                "mediasdk.syncObsScene",
                json!({
                    "sceneId": prog_scene_id,
                    "prepareLive": true,
                    "transition": transition_json,
                    "width": width,
                    "height": height,
                    "fps": fps,
                    "previewEnabled": preview_enabled,
                    "layers": layers_json,
                    "audioChannels": audios_json,
                }),
                Duration::from_secs(30),
            ) {
                let _ = tx.send(WorkerMsg::Error(format!("Scene sync failed: {e}")));
                return;
            }

            let room_resp = match client.call(
                "webcast.createRoom",
                build_create_room_params(&title, is_game_topic, &game_tag_id),
                Duration::from_secs(25),
            ) {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Could not create live room: {e}")));
                    return;
                }
            };

            let status_code = room_resp["status_code"].as_i64().unwrap_or(-1);
            if status_code != 0 {
                let prompt = room_resp["data"]["prompts"]
                    .as_str()
                    .or_else(|| room_resp["data"]["message"].as_str())
                    .unwrap_or("Live access required on this account.");
                let _ = tx.send(WorkerMsg::Error(format!(
                    "Live room rejected ({status_code}): {prompt}"
                )));
                return;
            }

            let room_data = &room_resp["data"];
            let room_id = room_data["id_str"].as_str().unwrap_or("").to_string();
            let stream_id = room_data["stream_id_str"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&room_id)
                .to_string();
            let primary_push = room_data["stream_url"]["push_urls"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let fallback_rtmp = room_data["stream_url"]["rtmp_push_url"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let url_params = room_data["stream_url"]["rtmp_push_url_params"]
                .as_str()
                .unwrap_or("{}")
                .to_string();
            let net_mode = room_data["net_mode"].as_i64().unwrap_or(0) as i32;

            let target_url_for_dns = if !primary_push.is_empty() {
                &primary_push
            } else {
                &fallback_rtmp
            };
            let mut cdn_ips = String::new();
            if let Ok((host, dns_req_json)) = build_http_dns_request(target_url_for_dns, &[])
                && let Ok(dns_resp) = client.call(
                    "webcast.httpDnsSelect",
                    json!({ "requestJson": dns_req_json }),
                    Duration::from_secs(6),
                )
                && let Some(arr) = dns_resp["Result"]["NodeInfos"][&host].as_array()
            {
                let ips: Vec<&str> = arr.iter().filter_map(|item| item["IP"].as_str()).collect();
                cdn_ips = ips.join(";");
            }

            let stream_cfg = match build_start_stream_config(&StartStreamInput {
                stream_id: stream_id.clone(),
                room_id: room_id.clone(),
                uid,
                now_ms: now_unix_ms(),
                primary_push_url: primary_push,
                fallback_rtmp_url: fallback_rtmp,
                rtmp_push_url_params: url_params.clone(),
                bitrate_kbps,
                audio_bitrate_kbps,
                audio_codec_name: "FDK_AAC".into(),
                width,
                height,
                is_game_topic,
                net_mode,
                cdn_ips,
            }) {
                Ok(c) => c,
                Err(e) => {
                    if !room_id.is_empty() {
                        let _ = client.call(
                            "webcast.finishRoom",
                            json!({ "roomId": room_id }),
                            Duration::from_secs(6),
                        );
                    }
                    let _ = tx.send(WorkerMsg::Error(e));
                    return;
                }
            };

            let rtp_token_map = serde_json::from_str::<Value>(&url_params)
                .ok()
                .and_then(|v| {
                    if v["PushBase"]["support_low_latency"]
                        .as_bool()
                        .unwrap_or(false)
                        && !v["PushBase"]["rtp_token_map"].is_null()
                    {
                        Some(v["PushBase"]["rtp_token_map"].to_string())
                    } else {
                        None
                    }
                });

            let mut start_stream_payload = json!({
                "roomId": room_id,
                "width": width,
                "height": height,
                "fps": fps,
                "videoCodecName": video_codec_name,
                "bitrateKbps": bitrate_kbps,
                "audioBitrateKbps": audio_bitrate_kbps,
                "isPortrait": is_portrait,
                "isGameTopic": is_game_topic,
                "streamConfig": stream_cfg,
            });
            if let Some(rtp_map) = rtp_token_map {
                start_stream_payload["rtpTokenMap"] = Value::String(rtp_map);
            }

            let start_resp = match client.call(
                "mediasdk.startStream",
                start_stream_payload.clone(),
                Duration::from_secs(25),
            ) {
                Ok(v) => v,
                Err(e) => {
                    if !room_id.is_empty() {
                        let _ = client.call(
                            "webcast.finishRoom",
                            json!({ "roomId": room_id }),
                            Duration::from_secs(6),
                        );
                    }
                    let _ = tx.send(WorkerMsg::Error(format!("Could not start stream: {e}")));
                    return;
                }
            };
            optimize_bridge_response_pids(&start_resp);

            let _ = tx.send(WorkerMsg::LiveStarted {
                room_id: room_id.clone(),
                stream_id: stream_id.clone(),
            });

            let mut cur_w = width;
            let mut cur_h = height;
            let mut cur_fps = fps;
            let mut cur_br = bitrate_kbps;
            let mut adapt_stress_streak: u32 = 0;
            let mut last_reconfig_at = Instant::now() - Duration::from_secs(60);
            let mut last_ping_at = Instant::now() - Duration::from_secs(10);
            let mut last_resync_at = Instant::now() - Duration::from_secs(60);
            let mut sync_monitor = StreamSyncMonitor::default();

            while !stop_flag.load(Ordering::SeqCst) && client.is_connected() {
                thread::sleep(Duration::from_secs(3));
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }

                if last_ping_at.elapsed() >= Duration::from_secs(5) {
                    last_ping_at = Instant::now();
                    let t0 = now_unix_ms();
                    let ping_res = client.call(
                        "webcast.pingAnchor",
                        json!({ "roomId": room_id, "streamId": stream_id, "status": 2 }),
                        Duration::from_secs(8),
                    );
                    let t1 = now_unix_ms();
                    let _clock_diff = ping_res
                        .ok()
                        .and_then(|r| r["extra"]["now"].as_i64())
                        .and_then(|srv_now| compute_clock_offset_ms(t0, t1, srv_now).ok())
                        .unwrap_or(0);
                }

                if let Ok(stats) = client.call(
                    "mediasdk.getStats",
                    json!({ "streamId": stream_id }),
                    Duration::from_secs(6),
                ) {
                    let is_streaming_now = stats["isStreaming"].as_bool().unwrap_or(true);
                    let last_err = stats["lastStreamError"]
                        .as_str()
                        .map(str::trim)
                        .unwrap_or("");
                    let rtmp = &stats["rtmp"];
                    let perf = &stats["perf"];
                    let send_br = rtmp["sendBitrate"].as_f64().unwrap_or(0.0);
                    let enc_fps = rtmp["videoEncFps"].as_f64().unwrap_or(0.0);
                    let drops = parse_json_i64(&rtmp["totalDrops"]).max(0);
                    let delay_ms = parse_json_i64(&rtmp["packageDelayMs"]).max(0);

                    match sync_monitor.evaluate(
                        is_streaming_now,
                        delay_ms,
                        send_br,
                        enc_fps,
                        last_resync_at.elapsed().as_secs(),
                        last_err,
                    ) {
                        StreamSyncAction::SetAbrOffset(offset) => {
                            let _ = client.call(
                                "mediasdk.setAbrConfig",
                                json!({ "streamId": stream_id, "offset": offset }),
                                Duration::from_secs(4),
                            );
                        }
                        StreamSyncAction::ResyncStream { reason, .. } => {
                            let _ = tx.send(WorkerMsg::StreamSyncState(Some(format!(
                                "Syncing ({reason})..."
                            ))));
                            let _ = client.call(
                                "mediasdk.stopStream",
                                json!({ "streamId": stream_id }),
                                Duration::from_secs(6),
                            );
                            thread::sleep(Duration::from_millis(350));
                            if stop_flag.load(Ordering::SeqCst) {
                                let _ = tx.send(WorkerMsg::StreamSyncState(None));
                                break;
                            }
                            let mut retry_payload = start_stream_payload.clone();
                            retry_payload["width"] = json!(cur_w);
                            retry_payload["height"] = json!(cur_h);
                            retry_payload["fps"] = json!(cur_fps);
                            retry_payload["bitrateKbps"] = json!(cur_br);
                            match client.call(
                                "mediasdk.startStream",
                                retry_payload,
                                Duration::from_secs(20),
                            ) {
                                Ok(resp) => {
                                    optimize_bridge_response_pids(&resp);
                                    sync_monitor.record_resync_attempt(true);
                                    last_resync_at = Instant::now();
                                    let _ = tx.send(WorkerMsg::StreamSyncState(None));
                                    continue;
                                }
                                Err(err) => {
                                    sync_monitor.record_resync_attempt(false);
                                    let _ = tx.send(WorkerMsg::StreamSyncState(None));
                                    stop_flag.store(true, Ordering::SeqCst);
                                    let _ = client.call(
                                        "mediasdk.stopStream",
                                        json!({ "streamId": stream_id }),
                                        Duration::from_secs(6),
                                    );
                                    if !room_id.is_empty() {
                                        let _ = client.call(
                                            "webcast.finishRoom",
                                            json!({ "roomId": room_id }),
                                            Duration::from_secs(6),
                                        );
                                    }
                                    let _ = tx.send(WorkerMsg::LiveDropped(format!(
                                        "Auto-sync reconnect failed: {err}"
                                    )));
                                    break;
                                }
                            }
                        }
                        StreamSyncAction::GiveUpDisconnect(drop_err) => {
                            let _ = tx.send(WorkerMsg::StreamSyncState(None));
                            stop_flag.store(true, Ordering::SeqCst);
                            let _ = client.call(
                                "mediasdk.stopStream",
                                json!({ "streamId": stream_id }),
                                Duration::from_secs(6),
                            );
                            if !room_id.is_empty() {
                                let _ = client.call(
                                    "webcast.finishRoom",
                                    json!({ "roomId": room_id }),
                                    Duration::from_secs(6),
                                );
                            }
                            let _ = tx.send(WorkerMsg::LiveDropped(drop_err));
                            break;
                        }
                        StreamSyncAction::None => {}
                    }

                    let cpu_pct = perf["cpuRate"].as_f64().unwrap_or(0.0);
                    let mem_pct = perf["memRate"].as_f64().unwrap_or(0.0);
                    let gpu_pct = perf["gpuRate"].as_f64().unwrap_or(0.0);
                    let fps_ratio = if cur_fps > 0 && enc_fps > 0.0 {
                        (enc_fps / (cur_fps as f64)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };

                    let mut applied_adapt = None;
                    let genuinely_stressed = is_live_stream_genuinely_stressed(
                        enc_fps, cur_fps, cpu_pct, send_br, cur_br,
                    );
                    if genuinely_stressed {
                        adapt_stress_streak = adapt_stress_streak.saturating_add(1);
                    } else {
                        adapt_stress_streak = 0;
                    }
                    // Require 4 consecutive stressed 3s samples (~12s sustained encoder/CPU/network drop)
                    // plus 45s cooldown so transient 3D shader spikes never recreate the NVENC pipeline.
                    if auto_adapt_on
                        && adapt_stress_streak >= 4
                        && last_reconfig_at.elapsed() >= Duration::from_secs(45)
                        && let Ok(decision) = evaluate_auto_adapt(&LiveHealthMetrics {
                            cpu_usage: cpu_pct / 100.0,
                            memory_usage: mem_pct / 100.0,
                            gpu3d_usage: if enc_fps > 0.5 && enc_fps >= (cur_fps as f64) * 0.82 {
                                0.50
                            } else {
                                gpu_pct / 100.0
                            },
                            render_no_stutter_ratio: fps_ratio,
                            encode_no_stutter_ratio: fps_ratio,
                            push_no_stutter_ratio: if send_br > 0.0 { 1.0 } else { 0.95 },
                            current_width: cur_w,
                            current_height: cur_h,
                            current_fps: cur_fps,
                            current_bitrate_kbps: cur_br,
                            is_portrait,
                        })
                        && decision.action == "downgrade"
                    {
                        let reconfigured = client.call(
                            "mediasdk.reconfigVideo",
                            json!({
                                "streamId": stream_id,
                                "width": decision.width,
                                "height": decision.height,
                                "fps": decision.fps,
                                "reason": decision.reason,
                                "abrStrategy": decision.abr_strategy,
                            }),
                            Duration::from_secs(8),
                        );
                        if reconfigured.is_ok() {
                            cur_w = decision.width;
                            cur_h = decision.height;
                            cur_fps = decision.fps;
                            cur_br = decision.bitrate_kbps;
                            applied_adapt = Some(decision);
                        }
                        adapt_stress_streak = 0;
                        last_reconfig_at = Instant::now();
                    }

                    let _ = tx.send(WorkerMsg::TelemetryTick {
                        send_bitrate_kbps: send_br,
                        enc_fps,
                        total_drops: drops,
                        delay_ms,
                        cpu_percent: cpu_pct,
                        gpu_percent: gpu_pct,
                        adapt: applied_adapt,
                    });
                }

                if !stop_flag.load(Ordering::SeqCst) {
                    let active_task = active_boost_shared.lock().ok().and_then(|g| {
                        g.as_ref().and_then(|h| {
                            if !h.task_id.is_empty() && now_unix_secs() < h.end_time {
                                Some(h.task_id.clone())
                            } else {
                                None
                            }
                        })
                    });
                    if let Some(task_id) = active_task
                        && let Ok(boost_res) = client.call(
                            "webcast.getBoostedUsers",
                            json!({ "roomId": room_id, "taskId": task_id }),
                            Duration::from_secs(6),
                        )
                        && boost_res["ok"].as_bool().unwrap_or(false)
                    {
                        let count = parse_json_i64(&boost_res["boostedUsers"]).max(0);
                        let _ = tx.send(WorkerMsg::BoostedUsersUpdated(count));
                    }
                }
            }
        });
    }

    pub(in crate::app) fn start_youtube_stream(&mut self) {
        if self.yt_is_live || self.yt_busy {
            return;
        }
        let Some(client) = self.bridge.clone() else {
            self.yt_error = Some("Studio is still starting.".into());
            return;
        };
        if !self.youtube_is_ready() {
            self.yt_error = Some(match self.profile.youtube.auth_mode {
                YoutubeAuthMode::GoogleAccount => {
                    "Sign in to Google in Accounts before streaming to YouTube.".into()
                }
                YoutubeAuthMode::StreamKey => {
                    "Enter your YouTube Stream Key in Settings -> Stream.".into()
                }
            });
            return;
        }
        let prog_idx = self.program_scene_idx_safe();
        let flat_live_layers = self.available_layers(prog_idx);
        if !flat_live_layers.iter().any(|l| l.visible) {
            self.yt_error = Some("Add a visible source before streaming to YouTube.".into());
            return;
        }

        self.save_profile();

        let already_tiktok_live = self.is_live;
        let width = self.profile.width;
        let height = self.profile.height;
        let fps = self.profile.fps;
        let is_portrait = self.profile.is_portrait;
        let bitrate_kbps = self.profile.bitrate_kbps;
        let audio_bitrate_kbps = self.profile.audio_bitrate_kbps;
        let video_codec_name = self.profile.video_codec_name.clone();
        let preview_enabled = self.profile.preview_enabled;

        let use_google = self.profile.youtube.auth_mode == YoutubeAuthMode::GoogleAccount;
        let title = self.youtube_effective_title();
        let description = self.profile.youtube.description.clone();
        let category_id = self.profile.youtube.category_id.clone();
        let privacy = self.profile.youtube.privacy.clone();
        let latency = self.profile.youtube.latency.clone();
        let made_for_kids = self.profile.youtube.made_for_kids;
        let enable_dvr = self.profile.youtube.enable_dvr;
        let enable_auto_start = self.profile.youtube.enable_auto_start;
        let enable_auto_stop = self.profile.youtube.enable_auto_stop;
        let thumbnail_path = self.profile.youtube.thumbnail_path.clone();
        let existing_broadcast_id = self.profile.youtube.existing_broadcast_id.clone();
        let rtmp_url = self.profile.youtube.rtmp_url.clone();
        let stream_key = self.profile.youtube.stream_key.clone();

        let prog_scene_id = self
            .profile
            .scenes
            .get(prog_idx)
            .map(|s| s.id.clone())
            .unwrap_or_else(|| format!("scene_{prog_idx}"));
        let transition_json = self.transition_bridge_json();
        let layers_json: Vec<Value> = flat_live_layers
            .iter()
            .map(ObsLayer::to_bridge_json)
            .collect();
        let audios_json: Vec<Value> = self
            .profile
            .audio_channels
            .iter()
            .map(ObsAudioChannel::to_bridge_json)
            .collect();

        let stop_flag = Arc::new(AtomicBool::new(false));
        self.yt_stop_flag = Some(Arc::clone(&stop_flag));
        self.yt_busy = true;
        self.yt_error = None;

        let tx = self.tx.clone();
        thread::spawn(move || {
            if !already_tiktok_live
                && let Err(e) = client.call(
                    "mediasdk.syncObsScene",
                    json!({
                        "sceneId": prog_scene_id,
                        "prepareLive": true,
                        "transition": transition_json,
                        "width": width,
                        "height": height,
                        "fps": fps,
                        "previewEnabled": preview_enabled,
                        "layers": layers_json,
                        "audioChannels": audios_json,
                    }),
                    Duration::from_secs(30),
                )
            {
                let _ = tx.send(WorkerMsg::YoutubeLiveError(format!(
                    "Scene sync failed: {e}"
                )));
                return;
            }

            let start_resp = match client.call(
                "youtube.startStream",
                json!({
                    "width": width,
                    "height": height,
                    "fps": fps,
                    "isPortrait": is_portrait,
                    "videoCodecName": video_codec_name,
                    "bitrateKbps": bitrate_kbps,
                    "audioBitrateKbps": audio_bitrate_kbps,
                    "useGoogleAccount": use_google,
                    "title": title,
                    "description": description,
                    "categoryId": category_id,
                    "privacy": privacy,
                    "latency": latency,
                    "madeForKids": made_for_kids,
                    "enableDvr": enable_dvr,
                    "enableAutoStart": enable_auto_start,
                    "enableAutoStop": enable_auto_stop,
                    "thumbnailPath": thumbnail_path,
                    "existingBroadcastId": existing_broadcast_id,
                    "rtmpUrl": rtmp_url,
                    "streamKey": stream_key,
                }),
                Duration::from_secs(35),
            ) {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx.send(WorkerMsg::YoutubeLiveError(format!(
                        "YouTube stream failed: {e}"
                    )));
                    return;
                }
            };

            let stream_id = start_resp["streamId"].as_str().unwrap_or("").to_string();
            let broadcast_id = start_resp["broadcastId"].as_str().unwrap_or("").to_string();
            let watch_url = start_resp["watchUrl"].as_str().unwrap_or("").to_string();

            let _ = tx.send(WorkerMsg::YoutubeLiveStarted {
                stream_id: stream_id.clone(),
                broadcast_id: broadcast_id.clone(),
                watch_url,
            });

            let mut dropped_ticks: u32 = 0;
            while !stop_flag.load(Ordering::SeqCst) && client.is_connected() {
                thread::sleep(Duration::from_secs(3));
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stats) = client.call(
                    "youtube.getStats",
                    json!({ "streamId": stream_id }),
                    Duration::from_secs(6),
                ) {
                    let is_streaming = stats["isStreaming"].as_bool().unwrap_or(false);
                    let rtmp = &stats["rtmp"];
                    let send_br = rtmp["sendBitrate"].as_f64().unwrap_or(0.0);
                    let drops = parse_json_i64(&rtmp["totalDrops"]).max(0);
                    let last_err = stats["lastStreamError"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);

                    let _ = tx.send(WorkerMsg::YoutubeTelemetryTick {
                        is_streaming,
                        send_bitrate_kbps: send_br,
                        total_drops: drops,
                        last_error: last_err.clone(),
                    });

                    if !is_streaming {
                        dropped_ticks = dropped_ticks.saturating_add(1);
                        if dropped_ticks >= 2 {
                            stop_flag.store(true, Ordering::SeqCst);
                            let _ = client.call(
                                "youtube.stopStream",
                                json!({ "streamId": stream_id, "broadcastId": broadcast_id }),
                                Duration::from_secs(10),
                            );
                            let _ = tx.send(WorkerMsg::YoutubeLiveError(
                                last_err.unwrap_or_else(|| "YouTube stream disconnected".into()),
                            ));
                            break;
                        }
                    } else {
                        dropped_ticks = 0;
                    }
                }
            }
        });
    }

    pub(in crate::app) fn stop_youtube_stream(&mut self) {
        if let Some(flag) = self.yt_stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        let Some(client) = self.bridge.clone() else {
            self.yt_is_live = false;
            self.yt_busy = false;
            self.yt_started_at = None;
            return;
        };
        let stream_id = self.yt_stream_id.clone();
        let broadcast_id = self.yt_broadcast_id.clone();
        self.yt_busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = client.call(
                "youtube.stopStream",
                json!({ "streamId": stream_id, "broadcastId": broadcast_id }),
                Duration::from_secs(12),
            );
            let _ = tx.send(WorkerMsg::YoutubeLiveStopped);
        });
    }

    pub(super) fn stop_live_broadcast(&mut self) {
        if self.yt_is_live {
            self.stop_youtube_stream();
        }
        if let Some(flag) = self.live_stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        let Some(client) = self.bridge.clone() else {
            self.is_live = false;
            return;
        };
        let room_id = self.active_room_id.clone();
        let stream_id = self.active_stream_id.clone();
        self.busy_label = Some("Stopping...".into());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = client.call(
                "mediasdk.stopStream",
                json!({ "streamId": stream_id }),
                Duration::from_secs(10),
            );
            if !room_id.is_empty() {
                let _ = client.call(
                    "webcast.finishRoom",
                    json!({ "roomId": room_id }),
                    Duration::from_secs(10),
                );
            }
            let _ = tx.send(WorkerMsg::LiveStopped);
        });
    }

    pub(super) fn drain_worker_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::BridgeReady {
                    client,
                    ping,
                    auth,
                    youtube_auth,
                } => {
                    self.ttnet_ready = ping["ttnetReady"].as_bool().unwrap_or(false);
                    self.metasec_ready = ping["metaSecReady"].as_bool().unwrap_or(false);
                    self.engine_version = read_staged_package_json_version(&self.project_root)
                        .or_else(|| staged_runtime_version(&self.project_root));
                    self.engine_standalone = is_standalone_runtime_ready(&self.project_root);
                    if !self.hub.camera_pending && !self.hub.camera_busy {
                        self.hub.camera_active =
                            studio_core::engine_updater::is_camera_installed(&self.project_root);
                    }
                    self.engine_bootstrap_open = false;
                    let bridge_ready_ver = client
                        .ready_version()
                        .or_else(|| ping["version"].as_str().map(str::to_string));
                    self.check_staged_runtime_version_guard(bridge_ready_ver.as_deref());
                    self.bridge = Some(client);
                    if !self.wish_session.cache_misses.is_empty() {
                        self.wish_session.cache_misses.clear();
                        self.invalidate_visible_wishes();
                    }
                    if let Some(auth_val) = auth {
                        self.apply_auth_json(&auth_val);
                    }
                    if let Some(yt_val) = youtube_auth {
                        self.apply_youtube_auth_json(&yt_val);
                    }
                    self.fetch_game_tags();
                    if self.logged_in && !self.boost_cards_fetched_session {
                        self.fetch_boost_cards(false);
                    }
                    self.busy_label = Some("Loading devices...".into());
                }
                WorkerMsg::YoutubeAuthUpdated(yt_val) => {
                    self.yt_busy = false;
                    self.busy_label = None;
                    self.yt_error = None;
                    self.apply_youtube_auth_json(&yt_val);
                    if self.yt_logged_in {
                        self.fetch_youtube_broadcasts();
                    }
                }
                WorkerMsg::YoutubeClientJsonPicked(path) => match std::fs::read_to_string(&path) {
                    Ok(raw) => {
                        self.save_youtube_oauth_client_raw(json!({ "clientJson": raw }));
                    }
                    Err(e) => {
                        self.yt_error = Some(format!("Could not read OAuth JSON file: {e}"));
                    }
                },
                WorkerMsg::YoutubeThumbnailPicked(path) => {
                    self.profile.youtube.thumbnail_path = path;
                    self.yt_thumb_preview = None;
                    self.save_profile();
                }
                WorkerMsg::YoutubeBroadcastsLoaded(list) => {
                    self.yt_broadcasts_loading = false;
                    self.yt_broadcasts = list;
                }
                WorkerMsg::YoutubeLiveStarted {
                    stream_id,
                    broadcast_id,
                    watch_url,
                } => {
                    self.yt_busy = false;
                    self.yt_is_live = true;
                    self.yt_error = None;
                    self.yt_stream_id = stream_id;
                    self.yt_broadcast_id = broadcast_id;
                    self.yt_watch_url = watch_url;
                    self.yt_started_at = Some(Instant::now());
                    self.yt_bitrate_kbps = 0.0;
                    self.yt_drops = 0;
                }
                WorkerMsg::YoutubeLiveStopped => {
                    self.yt_busy = false;
                    self.yt_is_live = false;
                    self.yt_stop_flag = None;
                    self.yt_started_at = None;
                    self.yt_stream_id.clear();
                    self.yt_broadcast_id.clear();
                    self.yt_watch_url.clear();
                    self.yt_bitrate_kbps = 0.0;
                    self.yt_drops = 0;
                }
                WorkerMsg::YoutubeLiveError(reason) => {
                    self.yt_busy = false;
                    self.busy_label = None;
                    self.yt_is_live = false;
                    self.yt_stop_flag = None;
                    self.yt_started_at = None;
                    self.yt_stream_id.clear();
                    self.yt_broadcast_id.clear();
                    self.yt_watch_url.clear();
                    self.yt_bitrate_kbps = 0.0;
                    self.yt_error = Some(reason);
                }
                WorkerMsg::YoutubeTelemetryTick {
                    is_streaming,
                    send_bitrate_kbps,
                    total_drops,
                    last_error,
                } => {
                    if self.yt_is_live {
                        self.yt_bitrate_kbps = send_bitrate_kbps;
                        self.yt_drops = total_drops;
                        if !is_streaming && let Some(err) = last_error {
                            self.yt_error = Some(err);
                        }
                    }
                }
                WorkerMsg::AuthUpdated(auth) => {
                    self.apply_auth_json(&auth);
                    self.busy_label = None;
                    if self.logged_in {
                        self.qr_texture = None;
                        self.qr_token = None;
                        self.qr_scan_status.clear();
                        self.show_account_modal = false;
                        if !self.game_tags_fetched_session {
                            self.fetch_game_tags();
                        }
                        if !self.boost_cards_fetched_session {
                            self.fetch_boost_cards(false);
                        }
                    }
                }
                WorkerMsg::QrReady {
                    qr_url,
                    qr_png_base64,
                    token,
                    client_secret,
                } => {
                    self.busy_label = None;
                    self.qr_texture = if qr_url.starts_with("http") {
                        render_qr_texture(ctx, &qr_url)
                    } else if let Some(png_bytes) = decode_base64_bytes(&qr_png_base64)
                        && let Some(img) = decode_image_bytes_to_color_image(&png_bytes)
                    {
                        Some(ctx.load_texture("tiktok_login_qr_png", img, TextureOptions::LINEAR))
                    } else {
                        None
                    };
                    self.qr_token = Some(token);
                    self.qr_client_secret = client_secret;
                    self.qr_scan_status = "new".into();
                    self.last_qr_poll = Instant::now();
                    self.show_account_modal = true;
                }
                WorkerMsg::QrPollState { status, auth } => {
                    self.qr_scan_status = status.clone();
                    if status == "confirmed" {
                        if let Some(auth_val) = auth {
                            self.apply_auth_json(&auth_val);
                        } else {
                            self.logged_in = true;
                        }
                        self.qr_texture = None;
                        self.qr_token = None;
                        self.show_account_modal = false;
                        self.error_banner = None;
                        if !self.game_tags_fetched_session {
                            self.fetch_game_tags();
                        }
                        if !self.boost_cards_fetched_session {
                            self.fetch_boost_cards(false);
                        }
                    } else if status == "expired" || status == "refuse" {
                        self.qr_token = None;
                    }
                }
                WorkerMsg::HardwareLoaded(cat) => {
                    self.busy_label = None;
                    self.mediasdk_ready = true;
                    self.catalog = *cat;
                    self.populate_defaults_if_first_run();
                    self.trigger_scene_sync();
                    if self.profile.transition.kind == SceneTransitionKind::Stinger
                        && !self.profile.transition.stinger_path.trim().is_empty()
                    {
                        self.apply_scene_transition_to_bridge();
                        self.ensure_stinger_preview_loaded(false);
                    }
                }
                WorkerMsg::GiftsLoaded(scope, gifts) => self.accept_gifts(scope, gifts),
                WorkerMsg::GameTagsLoaded(tags) => {
                    self.game_tags_fetched_session = true;
                    if !tags.is_empty() {
                        self.profile.cached_game_tags = tags;
                        if !self.profile.game_tag_id.is_empty()
                            && self.profile.game_tag_name.is_empty()
                            && let Some(found) = self
                                .profile
                                .cached_game_tags
                                .iter()
                                .find(|t| t.id == self.profile.game_tag_id)
                        {
                            self.profile.game_tag_name = found.name.clone();
                        }
                        if let Some((exe, title)) = self.pending_game_tag_match.take()
                            && self.profile.game_tag_id.is_empty()
                            && let Some(tag) =
                                match_game_tag(&self.profile.cached_game_tags, &exe, &title)
                        {
                            self.profile.game_tag_id = tag.id.clone();
                            self.profile.game_tag_name = tag.name.clone();
                        }
                        self.save_profile();
                    }
                }
                WorkerMsg::BoostCardsLoaded(cards) => {
                    self.boost_cards_fetched_session = true;
                    self.boost_cards = cards;
                }
                WorkerMsg::BoostCardConsumed { task_id, end_time } => {
                    self.busy_label = None;
                    if self.is_live && !task_id.is_empty() {
                        self.active_boost_task_id = Some(task_id.clone());
                        self.active_boost_end_time = end_time;
                        self.boosted_users = 0;
                        if let Ok(mut guard) = self.active_boost_shared.lock() {
                            *guard = Some(ActiveBoostHandle { task_id, end_time });
                        }
                    }
                    self.fetch_boost_cards(false);
                }
                WorkerMsg::BoostedUsersUpdated(count) => {
                    if self.has_active_boost() {
                        self.boosted_users = count.max(0);
                    }
                }
                WorkerMsg::PreviewFrameReady {
                    scene_gen,
                    image: img,
                } => {
                    if scene_gen != self.preview_scene_gen {
                        continue;
                    }
                    if self.scene_synced_once {
                        self.preview_frames_after_sync =
                            self.preview_frames_after_sync.saturating_add(1);
                    }
                    let tex_opts = if Some((img.width() as u32, img.height() as u32))
                        == self.last_stage_phys_size
                    {
                        TextureOptions::NEAREST
                    } else {
                        TextureOptions::LINEAR
                    };
                    if let Some(tex) = &mut self.preview_texture {
                        tex.set(img, tex_opts);
                    } else {
                        let name = if self.preview_tex_slot == 0 {
                            "obs_live_canvas_0"
                        } else {
                            "obs_live_canvas_1"
                        };
                        self.preview_texture = Some(ctx.load_texture(name, img, tex_opts));
                    }
                    if let Some(tr) = &mut self.active_transition
                        && !tr.target_program
                        && tr.started_at.is_none()
                    {
                        tr.started_at = Some(Instant::now());
                    }
                }
                WorkerMsg::ProgramPreviewFrameReady {
                    scene_gen,
                    image: img,
                } => {
                    if scene_gen != self.program_scene_gen {
                        continue;
                    }
                    if let Some(tex) = &mut self.program_preview_texture {
                        tex.set(img, TextureOptions::LINEAR);
                    } else {
                        let name = if self.program_tex_slot == 0 {
                            "obs_program_canvas_0"
                        } else {
                            "obs_program_canvas_1"
                        };
                        self.program_preview_texture =
                            Some(ctx.load_texture(name, img, TextureOptions::LINEAR));
                    }
                    if let Some(tr) = &mut self.active_transition
                        && tr.target_program
                        && tr.started_at.is_none()
                    {
                        tr.started_at = Some(Instant::now());
                    }
                }
                WorkerMsg::BrowserContentBoundsReady(bounds_list) => {
                    if self.active_drag.is_some() {
                        continue;
                    }
                    let mut updated_layers = Vec::new();
                    for b in &bounds_list {
                        if let Some(layer) = self
                            .active_scene_mut()
                            .layers
                            .iter_mut()
                            .find(|l| l.id == b.layer_id && l.kind == LayerKind::Browser)
                            && apply_browser_auto_fit_bounds(layer, b)
                        {
                            updated_layers.push(layer.clone());
                        }
                    }
                    if !updated_layers.is_empty() {
                        self.preview_scene_gen = self.preview_scene_gen.wrapping_add(1);
                        for updated in updated_layers {
                            self.push_single_layer_transform(&updated);
                        }
                        self.save_profile();
                    }
                }
                WorkerMsg::AudioPeaksUpdated(peaks) => {
                    self.audio_peaks = peaks;
                }
                WorkerMsg::MediaFilePicked {
                    for_edit_layer_id,
                    path,
                } => {
                    if let Some(edit_id) = for_edit_layer_id {
                        if let Some(l) = self
                            .active_scene_mut()
                            .layers
                            .iter_mut()
                            .find(|l| l.id == edit_id)
                        {
                            l.media_path = path.clone();
                            l.source_key = path.clone();
                            l.payload = json!({ "path": path });
                            self.mark_scene_dirty();
                        }
                    } else {
                        self.add_source_media_path = path;
                    }
                }
                WorkerMsg::SlideshowImagesPicked { layer_id, paths } => {
                    if let Some(l) = self
                        .active_scene_mut()
                        .layers
                        .iter_mut()
                        .find(|l| l.id == layer_id)
                    {
                        for p in paths {
                            if !l.slideshow_paths.contains(&p) {
                                l.slideshow_paths.push(p);
                            }
                        }
                        if l.image_path.is_empty()
                            && let Some(first) = l.slideshow_paths.first()
                        {
                            l.image_path = first.clone();
                            if let Ok((w, h)) = image::image_dimensions(first) {
                                l.source_width = w as f32;
                                l.source_height = h as f32;
                            }
                        }
                        self.mark_scene_dirty();
                    }
                }
                WorkerMsg::LutFilePicked {
                    layer_id,
                    filter_id,
                    path,
                } => {
                    if let Some(l) = self
                        .active_scene_mut()
                        .layers
                        .iter_mut()
                        .find(|l| l.id == layer_id)
                        && let Some(flt) = l.filters.iter_mut().find(|f| f.id == filter_id)
                    {
                        flt.lut_path = path;
                        self.mark_scene_dirty();
                    }
                }
                WorkerMsg::TransitionFilePicked { for_luma, path } => {
                    if for_luma {
                        self.profile.transition.luma_path = path;
                    } else {
                        self.profile.transition.stinger_path = path;
                        self.stinger_preview_path.clear();
                        self.stinger_preview_frames.clear();
                        self.stinger_preview_loading_path = None;
                    }
                    self.save_profile();
                    self.apply_scene_transition_to_bridge();
                    if !for_luma {
                        self.ensure_stinger_preview_loaded(true);
                    }
                }
                WorkerMsg::StingerPreviewReady {
                    path,
                    frames,
                    detected_duration_ms,
                    auto_apply_duration,
                } => {
                    if self.stinger_preview_loading_path.as_deref() == Some(path.as_str()) {
                        self.stinger_preview_loading_path = None;
                    }
                    if !frames.is_empty() && path == self.profile.transition.stinger_path.trim() {
                        let detected_point = detect_stinger_peak_cut_point(&frames);
                        self.stinger_preview_path = path;
                        self.stinger_preview_frames = frames;
                        self.stinger_last_frame_idx = None;
                        self.stinger_detected_point = Some(detected_point);
                        if auto_apply_duration {
                            if detected_duration_ms >= 200 {
                                self.profile.transition.duration_ms =
                                    detected_duration_ms.clamp(200, 10_000);
                            }
                            self.profile.transition.stinger_point = detected_point;
                            self.save_profile();
                            self.apply_scene_transition_to_bridge();
                        }
                    }
                }
                WorkerMsg::RecordFolderPicked(folder) => {
                    self.profile.record_output_dir = folder;
                    self.save_profile();
                }
                WorkerMsg::AlertSoundPicked { kind, path } => {
                    match kind {
                        LiveFeedKind::Follow => {
                            self.profile.live_feed_settings.custom_sound_follow = path;
                        }
                        LiveFeedKind::Gift => {
                            self.profile.live_feed_settings.custom_sound_gift = path;
                        }
                        LiveFeedKind::Share => {
                            self.profile.live_feed_settings.custom_sound_share = path;
                        }
                        _ => {}
                    }
                    self.save_profile();
                    play_live_alert_sound(
                        kind,
                        &self.project_root,
                        &self.profile.live_feed_settings,
                    );
                }
                WorkerMsg::AlertBgImagePicked(path) => {
                    self.profile.live_feed_settings.alert_bg_image_path = path;
                    self.alert_bg_cached_image = None;
                    self.alert_last_rendered_key.clear();
                    self.save_profile();
                    if let Some(id) = self.edit_source_layer_id.clone() {
                        self.trigger_test_alert(&id, LiveFeedKind::Follow);
                    }
                }
                WorkerMsg::ObsSceneFilePicked(path) => {
                    self.obs_import_selected_path = path;
                    self.obs_import_status = None;
                }
                WorkerMsg::RecordingStarted {
                    stream_id,
                    output_path,
                } => {
                    self.busy_label = None;
                    self.is_recording = true;
                    self.active_record_stream_id = stream_id;
                    self.record_output_path = output_path;
                    self.record_started_at = Some(Instant::now());
                }
                WorkerMsg::RecordingStopped(saved_path) => {
                    self.busy_label = None;
                    self.is_recording = false;
                    self.active_record_stream_id.clear();
                    self.record_started_at = None;
                    if !saved_path.is_empty() {
                        self.record_output_path = saved_path;
                    }
                }
                WorkerMsg::ImageFilePicked {
                    for_edit_layer_id,
                    path,
                } => {
                    if let Ok(mut guard) = self.local_image_cache.lock() {
                        guard.invalidate_path(&path);
                    }
                    if let Some(edit_id) = for_edit_layer_id {
                        let mut updated_layer = None;
                        for l in &mut self.active_scene_mut().layers {
                            if l.id == edit_id {
                                if let Ok((w, h)) = image::image_dimensions(&path) {
                                    l.source_width = w as f32;
                                    l.source_height = h as f32;
                                }
                                l.image_path = path.clone();
                                updated_layer = Some(l.id.clone());
                                break;
                            }
                        }
                        if updated_layer.is_some() {
                            self.mark_scene_dirty();
                        }
                    } else {
                        self.add_source_image_path = path;
                    }
                }
                WorkerMsg::SceneSynced(synced_layers) => {
                    self.mediasdk_ready = true;
                    self.scene_synced_once = true;
                    self.last_preview_tick = Instant::now()
                        .checked_sub(Duration::from_secs(1))
                        .unwrap_or_else(Instant::now);
                    if !synced_layers.is_empty() {
                        let cw = self.profile.width as f32;
                        let ch = self.profile.height as f32;
                        let scene_idx = self
                            .profile
                            .active_scene_idx
                            .min(self.profile.scenes.len().saturating_sub(1));
                        let baseline_matches_ids = self
                            .history_baseline
                            .scenes
                            .get(scene_idx)
                            .is_some_and(|base| {
                                let cur = &self.profile.scenes[scene_idx];
                                base.layers.len() == cur.layers.len()
                                    && base
                                        .layers
                                        .iter()
                                        .zip(&cur.layers)
                                        .all(|(a, b)| a.id == b.id)
                            });
                        let updated = apply_synced_layer_sizes(
                            &mut self.profile.scenes[scene_idx].layers,
                            &synced_layers,
                            &mut self.pending_auto_frame_layers,
                            cw,
                            ch,
                        );
                        if !updated.is_empty() {
                            for layer in &updated {
                                self.push_single_layer_transform(layer);
                            }
                            if baseline_matches_ids {
                                self.history_rebase();
                            }
                            self.save_profile();
                        }
                    }
                }
                WorkerMsg::LiveStarted { room_id, stream_id } => {
                    self.busy_label = None;
                    self.is_live = true;
                    self.active_room_id = room_id.clone();
                    self.active_stream_id = stream_id;
                    self.live_started_at = Some(Instant::now());
                    self.telemetry_delay_ms = 0;
                    self.stream_sync_status = None;
                    self.health_ticks = 0;
                    self.health_prev_drops = None;
                    self.health_drop_delta = 0;
                    self.avatar_failed.clear();
                    self.live_feed.reset_for_new_room();
                    self.reset_wishes();
                    self.start_live_im_feed(room_id);
                    self.fetch_boost_cards(false);
                    if self.profile.youtube.enabled
                        && self.youtube_is_ready()
                        && !self.yt_is_live
                        && !self.yt_busy
                    {
                        self.start_youtube_stream();
                    }
                }
                WorkerMsg::LiveStopped => {
                    self.busy_label = None;
                    self.is_live = false;
                    self.live_stop_flag = None;
                    self.live_started_at = None;
                    self.active_room_id.clear();
                    self.active_stream_id.clear();
                    self.telemetry_bitrate_kbps = 0.0;
                    self.telemetry_fps = 0.0;
                    self.telemetry_delay_ms = 0;
                    self.stream_sync_status = None;
                    self.stop_live_im_feed();
                    self.clear_active_boost();
                }
                WorkerMsg::LiveDropped(reason) => {
                    self.busy_label = None;
                    self.is_live = false;
                    self.live_stop_flag = None;
                    self.live_started_at = None;
                    self.active_room_id.clear();
                    self.active_stream_id.clear();
                    self.telemetry_bitrate_kbps = 0.0;
                    self.telemetry_fps = 0.0;
                    self.telemetry_delay_ms = 0;
                    self.stream_sync_status = None;
                    self.stop_live_im_feed();
                    self.clear_active_boost();
                    self.error_banner = Some(reason);
                }
                WorkerMsg::StreamSyncState(msg) => {
                    self.stream_sync_status = msg;
                }
                WorkerMsg::ChatSent { content, ok, error } => {
                    self.live_chat_sending = false;
                    if ok {
                        self.live_feed.push_host_chat(
                            &self.nickname,
                            &self.host_avatar_url,
                            &content,
                        );
                    } else if let Some(err) = error {
                        self.error_banner = Some(err);
                    }
                }
                WorkerMsg::GiftCacheMiss(url) => {
                    // A disk miss before BridgeReady isn't a failed network request.
                    self.avatar_pending.remove(&url);
                    if self.bridge.is_some() {
                        self.wish_image_ready(&url);
                    } else {
                        self.wish_session.cache_misses.insert(url);
                    }
                }
                WorkerMsg::AvatarLoaded { url, image } => {
                    self.avatar_pending.remove(&url);
                    if let Some(img) = image {
                        self.avatar_failed.remove(&url);
                        if self.avatar_textures.len() >= 128
                            && let Some(evict_key) = self.avatar_textures.keys().next().cloned()
                        {
                            self.avatar_textures.remove(&evict_key);
                            self.avatar_raw_images.remove(&evict_key);
                        }
                        let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                        if let Some(rgba) =
                            image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, raw)
                        {
                            self.avatar_raw_images.insert(url.clone(), rgba);
                        }
                        self.avatar_tex_seq = self.avatar_tex_seq.wrapping_add(1);
                        let tex_name = format!("live_avatar_{}", self.avatar_tex_seq);
                        let tex = ctx.load_texture(tex_name, img, TextureOptions::LINEAR);
                        self.avatar_textures.insert(url.clone(), tex);
                        self.wish_image_ready(&url);
                        if self
                            .active_alert
                            .as_ref()
                            .is_some_and(|(it, _)| it.avatar_url == url)
                        {
                            self.alert_last_rendered_key.clear();
                        }
                    } else {
                        if self.avatar_failed.len() >= 256 {
                            self.avatar_failed.clear();
                        }
                        let prev_tries = self.avatar_failed.get(&url).map_or(0, |(_, n)| *n);
                        self.avatar_failed
                            .insert(url, (Instant::now(), prev_tries.saturating_add(1)));
                    }
                }
                WorkerMsg::TelemetryTick {
                    send_bitrate_kbps,
                    enc_fps,
                    total_drops,
                    delay_ms,
                    cpu_percent,
                    gpu_percent,
                    adapt,
                } => {
                    self.telemetry_bitrate_kbps = send_bitrate_kbps;
                    self.telemetry_fps = enc_fps;
                    self.telemetry_delay_ms = delay_ms;
                    self.health_drop_delta = self
                        .health_prev_drops
                        .map_or(0, |prev| (total_drops - prev).max(0));
                    self.health_prev_drops = Some(total_drops);
                    self.health_ticks = self.health_ticks.saturating_add(1);
                    self.telemetry_drops = total_drops;
                    self.telemetry_cpu_pct = cpu_percent;
                    self.telemetry_gpu_pct = gpu_percent;
                    // Never permanently overwrite the user's saved profile resolution/FPS on a temporary
                    // live Auto-Adapt step so their 1080p@60 profile stays intact for the next stream.
                    let _ = adapt;
                }
                WorkerMsg::EngineNotInstalled => {
                    self.busy_label = None;
                    self.engine_standalone = false;
                    self.engine_bootstrap_open = true;
                    let auto = !self.engine_auto_bootstrap_attempted;
                    self.engine_auto_bootstrap_attempted = true;
                    self.check_engine_updates(auto);
                }
                WorkerMsg::EngineUpdateChecked {
                    result,
                    auto_install,
                } => {
                    self.engine_check_inflight = false;
                    match result {
                        Ok(info) => {
                            let ver = info.latest.version.clone();
                            let rel = info.latest.clone();
                            let avail = info.update_available;
                            let supported = info.supported;
                            self.engine_status_text = if !supported {
                                format!(
                                    "Unsupported engine v{ver} (supported: {})",
                                    SUPPORTED_RUNTIME_VERSIONS.join(", ")
                                )
                            } else if avail {
                                format!("Update available: v{ver}")
                            } else {
                                format!("Up to date (v{ver})")
                            };
                            self.engine_update_info = Some(info);
                            if auto_install && !self.engine_standalone && supported {
                                self.start_engine_cdn_install(rel, ctx);
                            }
                        }
                        Err(e) => {
                            self.engine_status_text = format!("Check failed: {e}");
                        }
                    }
                }
                WorkerMsg::EngineDownloadProgress(prog) => {
                    self.engine_status_text = prog.stage.clone();
                    self.engine_download_progress = Some(prog);
                }
                WorkerMsg::EngineInstallFinished(res) => {
                    self.engine_download_inflight = false;
                    self.engine_download_progress = None;
                    match res {
                        Ok(ver) => {
                            self.engine_version =
                                read_staged_package_json_version(&self.project_root)
                                    .or(Some(ver.clone()));
                            self.engine_standalone =
                                is_standalone_runtime_ready(&self.project_root);
                            let present = is_mobile_casting_installed(&self.project_root);
                            self.mobile_cast_installed &= present;
                            self.hub.mobile_pending = present && !self.mobile_cast_installed;
                            self.engine_bootstrap_open = false;
                            self.engine_update_info = None;
                            if !self.check_staged_runtime_version_guard(None) {
                                self.engine_status_text = self
                                    .runtime_version_unsupported
                                    .clone()
                                    .unwrap_or_else(|| format!("Unsupported engine v{ver}"));
                                self.busy_label = None;
                            } else {
                                self.engine_status_text =
                                    format!("Engine v{ver} ready (Standalone)");
                                self.busy_label = Some("Starting engine...".into());
                                if self.win32_window_icons.is_none()
                                    && let Some(icon) =
                                        load_official_tiktok_icon(&self.project_root)
                                {
                                    self.win32_window_icons =
                                        OwnedWin32WindowIcons::load_from_ico(&icon.ico_path);
                                    self.win32_icons_applied = false;
                                }
                                Self::spawn_bridge_boot(self.project_root.clone(), self.tx.clone());
                            }
                        }
                        Err(err) => {
                            self.engine_status_text = err;
                        }
                    }
                }
                WorkerMsg::CameraProgress(prog) => {
                    self.hub.camera_fraction =
                        prog.downloaded_bytes as f32 / prog.total_bytes.max(1) as f32;
                }
                WorkerMsg::CameraInstalled(result) => {
                    self.hub.camera_busy = false;
                    self.hub.camera_pending = result.is_ok();
                    self.hub.camera_message = result.err().unwrap_or_default();
                }
                WorkerMsg::WishesInstalled(result) => {
                    self.hub.wishes_busy = false;
                    self.hub.wishes_pending = result.is_ok();
                    self.hub.message = result.err().unwrap_or_default();
                }
                WorkerMsg::MobileCastProgress(prog) => {
                    self.mobile_cast_status = prog.stage.clone();
                    self.mobile_cast_progress = Some(prog);
                }
                WorkerMsg::MobileCastFinished(res) => {
                    self.mobile_cast_inflight = false;
                    self.mobile_cast_progress = None;
                    match res {
                        Ok(_) => {
                            self.hub.mobile_pending =
                                is_mobile_casting_installed(&self.project_root);
                            self.mobile_cast_status = if self.hub.mobile_pending {
                                String::new()
                            } else {
                                "Incomplete download. Try again.".into()
                            };
                        }
                        Err(err) => {
                            self.mobile_cast_status = err;
                        }
                    }
                }
                WorkerMsg::Error(err) => {
                    self.busy_label = None;
                    self.error_banner = Some(friendly_user_error(&err));
                }
            }
        }

        if let Some(client) = &self.bridge {
            for (evt, data) in client.drain_events() {
                if evt == "audio.defaultDeviceChanged" {
                    if let Some(id) = data["defaultMicId"].as_str()
                        && !id.is_empty()
                    {
                        self.catalog.default_mic_id = id.to_string();
                        if let Some(name) = data["defaultMicName"].as_str()
                            && !name.is_empty()
                            && !self.catalog.mics.iter().any(|m| m.id == id)
                        {
                            self.catalog.mics.push(AudioCandidate {
                                kind: AudioChannelKind::Mic,
                                id: id.to_string(),
                                label: name.to_string(),
                                payload: json!({ "id": id, "name": name }),
                            });
                        }
                    }
                    if let Some(id) = data["defaultSpeakerId"].as_str()
                        && !id.is_empty()
                    {
                        self.catalog.default_speaker_id = id.to_string();
                        if let Some(name) = data["defaultSpeakerName"].as_str()
                            && !name.is_empty()
                            && !self.catalog.speakers.iter().any(|s| s.id == id)
                        {
                            self.catalog.speakers.push(AudioCandidate {
                                kind: AudioChannelKind::Speaker,
                                id: id.to_string(),
                                label: name.to_string(),
                                payload: json!({ "id": id, "name": name }),
                            });
                        }
                    }
                } else if evt == "im.events" {
                    let host_uid = self.uid.clone();
                    let prev_len = self.live_feed.items.len();
                    let added = self.live_feed.ingest_im_events(&data, &host_uid);
                    self.receive_wishes(&data);
                    // Visual & audio alerts only fire when at least one visible Alert Box source
                    // exists in the active scene with that event kind enabled.
                    let mut allow_follow = false;
                    let mut allow_gift = false;
                    let mut allow_share = false;
                    for l in &self.active_scene().layers {
                        if l.visible && l.kind == LayerKind::AlertBox {
                            allow_follow |= l.alert_show_follow;
                            allow_gift |= l.alert_show_gift;
                            allow_share |= l.alert_show_share;
                        }
                    }
                    let any_alert_source = allow_follow || allow_gift || allow_share;
                    if added > 0 && any_alert_source {
                        let start_idx = self
                            .live_feed
                            .items
                            .len()
                            .saturating_sub(added)
                            .max(prev_len.min(self.live_feed.items.len()));
                        let new_alerts: Vec<LiveFeedItem> = self
                            .live_feed
                            .items
                            .iter()
                            .skip(start_idx)
                            .filter(|it| match it.kind {
                                LiveFeedKind::Follow => allow_follow,
                                LiveFeedKind::Gift => allow_gift,
                                LiveFeedKind::Share => allow_share,
                                _ => false,
                            })
                            .cloned()
                            .collect();
                        for it in new_alerts {
                            self.enqueue_alert_item(it);
                        }
                    }
                    if added > 0
                        && any_alert_source
                        && let Some(alert_kind) =
                            detect_alert_sound_kind(&data, &self.profile.live_feed_settings)
                        && match alert_kind {
                            LiveFeedKind::Follow => allow_follow,
                            LiveFeedKind::Gift => allow_gift,
                            LiveFeedKind::Share => allow_share,
                            _ => false,
                        }
                    {
                        let can_play = self
                            .last_alert_sound_at
                            .is_none_or(|t| t.elapsed() >= Duration::from_millis(250));
                        if can_play {
                            self.last_alert_sound_at = Some(Instant::now());
                            play_live_alert_sound(
                                alert_kind,
                                &self.project_root,
                                &self.profile.live_feed_settings,
                            );
                        }
                    }
                } else if evt == "bridge.warn" && data["stage"] == "createVisual" {
                    if let Some(layer) = self
                        .profile
                        .scenes
                        .iter()
                        .flat_map(|s| &s.layers)
                        .find(|l| Some(l.id.as_str()) == data["layerId"].as_str())
                    {
                        let hint = if layer.kind == LayerKind::Camera {
                            data["message"]
                                .as_str()
                                .unwrap_or("Camera unavailable")
                                .trim_start_matches("Error: ")
                        } else {
                            "Open Properties and select the source again."
                        };
                        self.error_banner = Some(format!("Cannot capture {}: {hint}", layer.name));
                    }
                } else if evt == "browser.status" {
                    let layer_id = data["layerId"].as_str().unwrap_or("").trim();
                    let st = data["state"].as_str().unwrap_or("");
                    if !layer_id.is_empty() {
                        if st == "loading" {
                            self.browser_loading_layers
                                .insert(layer_id.to_string(), Instant::now());
                        } else {
                            self.browser_loading_layers.remove(layer_id);
                        }
                    }
                } else if evt == "im.status" {
                    let st = data["state"].as_str().unwrap_or("");
                    self.live_feed.connected = st == "connected";
                    if let Some(tr) = data["transport"].as_str() {
                        self.live_feed.transport = tr.to_string();
                    }
                } else if evt == "mediasdk.layerUpdated" {
                    let layer_id = data["id"].as_str().unwrap_or("").trim();
                    let sw = data["sourceWidth"].as_f64().unwrap_or(0.0) as f32;
                    let sh = data["sourceHeight"].as_f64().unwrap_or(0.0) as f32;
                    if !layer_id.is_empty() && sw >= 16.0 && sh >= 16.0 {
                        let cw = self.profile.width as f32;
                        let ch = self.profile.height as f32;
                        let scene_idx = self
                            .profile
                            .active_scene_idx
                            .min(self.profile.scenes.len().saturating_sub(1));
                        let mut changed_layer: Option<(ObsLayer, bool)> = None;
                        if let Some(scene) = self.profile.scenes.get_mut(scene_idx)
                            && let Some(layer) = scene.layers.iter_mut().find(|l| l.id == layer_id)
                        {
                            let (src_changed, geom_changed) =
                                apply_runtime_layer_resize(layer, sw, sh, cw, ch);
                            if src_changed || geom_changed {
                                changed_layer = Some((layer.clone(), geom_changed));
                            }
                        }
                        if let Some((updated_layer, geom_changed)) = changed_layer {
                            if geom_changed {
                                self.push_single_layer_transform(&updated_layer);
                            }
                            self.save_profile();
                        }
                    }
                }
            }
        }
    }

    pub(super) fn start_live_im_feed(&self, room_id: String) {
        if room_id.is_empty() {
            return;
        }
        if let Some(client) = self.bridge.clone() {
            thread::spawn(move || {
                let _ = client.call(
                    "im.start",
                    json!({ "roomId": room_id }),
                    Duration::from_secs(10),
                );
            });
        }
    }

    pub(super) fn stop_live_im_feed(&mut self) {
        self.live_feed.connected = false;
        self.live_feed.transport.clear();
        if let Some(client) = self.bridge.clone() {
            thread::spawn(move || {
                let _ = client.call("im.stop", json!({}), Duration::from_secs(5));
            });
        }
    }

    pub(super) fn send_live_chat_message(&mut self) {
        if !self.is_live || self.active_room_id.is_empty() || self.live_chat_sending {
            return;
        }
        let content = self.live_chat_draft.trim().to_string();
        if content.is_empty() {
            return;
        }
        let Some(client) = self.bridge.clone() else {
            return;
        };
        let room_id = self.active_room_id.clone();
        self.live_chat_draft.clear();
        self.live_chat_sending = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            match client.call(
                "im.sendChat",
                json!({ "roomId": room_id, "content": content }),
                Duration::from_secs(12),
            ) {
                Ok(v) => {
                    let ok = v["ok"].as_bool().unwrap_or(false);
                    let err = v["error"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_string);
                    let _ = tx.send(WorkerMsg::ChatSent {
                        content,
                        ok,
                        error: err,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::ChatSent {
                        content,
                        ok: false,
                        error: Some(e),
                    });
                }
            }
        });
    }

    pub(super) fn ui_central_obs_stage(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_CHROME)
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(ctx, |ui| {
                let panel_w = ui.available_width();
                if let Some(err) = self.error_banner.clone() {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(46, 18, 24))
                        .stroke(Stroke::new(1.0_f32, STATE_RED))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width((panel_w - 22.0).max(200.0));
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Dismiss").clicked() {
                                        self.error_banner = None;
                                    }
                                    let text_w = ui.available_width().max(80.0);
                                    ui.add_sized(
                                        [text_w, 18.0],
                                        egui::Label::new(
                                            RichText::new(&err)
                                                .color(Color32::from_rgb(254, 205, 211))
                                                .size(12.0),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&err);
                                });
                            });
                        });
                    ui.add_space(6.0);
                }

                let total_avail = ui.available_rect_before_wrap();
                let zoom_bar_h = 24.0_f32;
                let context_bar_h = 38.0_f32;
                let viewport_rect = Rect::from_min_max(
                    total_avail.min,
                    Pos2::new(
                        total_avail.min.x + panel_w,
                        (total_avail.max.y - zoom_bar_h - context_bar_h - 14.0)
                            .max(total_avail.min.y + 80.0),
                    ),
                );

                let cw = self.profile.width as f32;
                let ch = self.profile.height as f32;
                let ppp = ui.ctx().pixels_per_point();

                let (preview_vp_rect, program_vp_rect, transition_col_rect) = if self.studio_mode {
                    let mid_w = 104.0_f32;
                    let gap = 8.0_f32;
                    let half_w = ((viewport_rect.width() - mid_w - gap * 2.0) * 0.5)
                        .floor()
                        .max(120.0);
                    let left = Rect::from_min_max(
                        viewport_rect.min,
                        Pos2::new(viewport_rect.min.x + half_w, viewport_rect.max.y),
                    );
                    let mid = Rect::from_min_max(
                        Pos2::new(left.max.x + gap, viewport_rect.min.y),
                        Pos2::new(left.max.x + gap + mid_w, viewport_rect.max.y),
                    );
                    let right = Rect::from_min_max(
                        Pos2::new(mid.max.x + gap, viewport_rect.min.y),
                        viewport_rect.max,
                    );
                    (left, Some(right), Some(mid))
                } else {
                    (viewport_rect, None, None)
                };

                let stage_empty = self.active_scene().layers.is_empty();
                let sense = if stage_empty {
                    Sense::hover()
                } else {
                    Sense::click_and_drag()
                };
                let (vp_resp, painter) = ui.allocate_painter(viewport_rect.size(), sense);
                painter.rect(
                    preview_vp_rect,
                    CornerRadius::same(5),
                    BG_STAGE,
                    Stroke::new(1.0_f32, BORDER_DOCK),
                    StrokeKind::Inside,
                );

                let preview_inner = if self.studio_mode {
                    painter.text(
                        Pos2::new(preview_vp_rect.center().x, preview_vp_rect.min.y + 11.0),
                        egui::Align2::CENTER_CENTER,
                        format!("Preview: {}", self.active_scene().name),
                        FontId::proportional(11.5),
                        TEXT_SECONDARY,
                    );
                    Rect::from_min_max(
                        Pos2::new(preview_vp_rect.min.x, preview_vp_rect.min.y + 20.0),
                        preview_vp_rect.max,
                    )
                } else {
                    preview_vp_rect
                };

                // Middle-mouse drag pans manual zoomed canvas
                if matches!(self.canvas_zoom, CanvasZoomMode::Manual(_))
                    && vp_resp.hovered()
                    && ui.input(|i| i.pointer.middle_down())
                {
                    let d = ui.input(|i| i.pointer.delta());
                    self.canvas_pan += d;
                }

                let (stage_rect, stage_phys_size, eff_scale) = compute_zoomed_stage_rect(
                    preview_inner,
                    cw,
                    ch,
                    self.canvas_zoom,
                    self.canvas_pan,
                    ppp,
                );
                self.last_stage_phys_size = Some(stage_phys_size);
                self.last_canvas_scale = eff_scale;

                let stage_painter = painter.with_clip_rect(preview_inner.shrink(2.0));
                stage_painter.rect_filled(stage_rect, CornerRadius::ZERO, BG_CANVAS);

                let mut normal_transition_drawn = false;
                let mut clear_normal_transition = false;
                let mut normal_stinger_frame_idx: Option<usize> = None;
                if self.profile.preview_enabled
                    && !self.preview_paused_by_eco
                    && !self.studio_mode
                    && let Some(tr) = &mut self.active_transition
                    && !tr.target_program
                {
                    if tr.started_at.is_none()
                        && tr.created_at.elapsed() >= Duration::from_millis(90)
                    {
                        tr.started_at = Some(Instant::now());
                    }
                    let dur = (tr.duration_ms.max(50) as f32) / 1000.0;
                    let raw_t = tr
                        .started_at
                        .map_or(0.0, |t0| (t0.elapsed().as_secs_f32() / dur).clamp(0.0, 1.0));
                    if raw_t < 1.0 {
                        let to_tex = if stage_empty {
                            None
                        } else {
                            self.preview_texture.as_ref()
                        };
                        if tr.kind == SceneTransitionKind::Stinger
                            && self.stinger_preview_frames.len() >= 2
                        {
                            let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                            let base_tex = if raw_t < tr.middle_progress {
                                tr.from_texture.as_ref().or(to_tex)
                            } else if to_tex.is_some() {
                                to_tex
                            } else if raw_t < (tr.middle_progress + 0.05).min(0.80) {
                                tr.from_texture.as_ref()
                            } else {
                                None
                            };
                            if let Some(t) = base_tex {
                                stage_painter.image(t.id(), stage_rect, full_uv, Color32::WHITE);
                            }
                            let max_idx = self.stinger_preview_frames.len() - 1;
                            let idx = ((raw_t * (max_idx as f32)).round() as usize).min(max_idx);
                            normal_stinger_frame_idx = Some(idx);
                            ui.ctx().request_repaint();
                            normal_transition_drawn = true;
                        } else {
                            let comp = compute_transition_composite(
                                stage_rect,
                                tr.kind,
                                tr.direction,
                                tr.color,
                                raw_t,
                            );
                            paint_stage_with_transition(
                                &stage_painter,
                                stage_rect,
                                tr.from_texture.as_ref(),
                                to_tex,
                                comp,
                            );
                            ui.ctx().request_repaint();
                            normal_transition_drawn = true;
                        }
                    } else {
                        clear_normal_transition = true;
                    }
                }
                if let Some(idx) = normal_stinger_frame_idx
                    && let Some(frame_img) = self.stinger_preview_frames.get(idx)
                {
                    if self.stinger_last_frame_idx != Some(idx)
                        || self.stinger_overlay_texture.is_none()
                    {
                        if let Some(tex) = &mut self.stinger_overlay_texture {
                            tex.set(frame_img.clone(), TextureOptions::LINEAR);
                        } else {
                            self.stinger_overlay_texture = Some(ui.ctx().load_texture(
                                "obs_stinger_overlay",
                                frame_img.clone(),
                                TextureOptions::LINEAR,
                            ));
                        }
                        self.stinger_last_frame_idx = Some(idx);
                    }
                    if let Some(tex) = &self.stinger_overlay_texture {
                        stage_painter.image(
                            tex.id(),
                            stage_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                }
                if clear_normal_transition {
                    self.active_transition = None;
                }

                if normal_transition_drawn {
                    // Transition frame already composited cleanly across stage_rect
                } else if self.profile.preview_enabled
                    && !self.preview_paused_by_eco
                    && !stage_empty
                    && let Some(tex) = &self.preview_texture
                {
                    stage_painter.image(
                        tex.id(),
                        stage_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else if self.preview_paused_by_eco && !stage_empty {
                    let banner =
                        Rect::from_center_size(stage_rect.center(), Vec2::new(260.0, 56.0));
                    stage_painter.text(
                        Pos2::new(banner.center().x, banner.min.y + 12.0),
                        egui::Align2::CENTER_CENTER,
                        "Eco mode: preview paused while live",
                        FontId::proportional(12.0),
                        TEXT_SECONDARY,
                    );
                    let mut resume_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_center_size(
                                Pos2::new(banner.center().x, banner.max.y - 14.0),
                                Vec2::new(112.0, 26.0),
                            ))
                            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                    );
                    if resume_ui.button("Show Preview").clicked() {
                        self.profile.eco_mode = false;
                        self.save_profile();
                    }
                } else {
                    for layer in &self.active_scene().layers {
                        if !layer.visible || !layer.kind.is_visual_renderable() {
                            continue;
                        }
                        let lr = canvas_to_screen_rect(
                            stage_rect,
                            cw,
                            ch,
                            layer.x,
                            layer.y,
                            layer.width,
                            layer.height,
                        )
                        .intersect(stage_rect);
                        if lr.width() > 2.0 && lr.height() > 2.0 {
                            stage_painter.rect_filled(lr, CornerRadius::ZERO, BG_DOCK);
                            stage_painter.text(
                                lr.center(),
                                egui::Align2::CENTER_CENTER,
                                layer_display_name(&layer.name),
                                FontId::proportional(12.5),
                                TEXT_SECONDARY,
                            );
                        }
                    }
                }

                if self.profile.show_canvas_grid {
                    let grid_stroke =
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
                    let safe_ppp = if ppp.is_finite() && ppp > 0.0 {
                        ppp
                    } else {
                        1.0
                    };
                    for frac in [1.0_f32 / 3.0, 2.0 / 3.0] {
                        let vx = ((stage_rect.min.x + stage_rect.width() * frac) * safe_ppp)
                            .round()
                            / safe_ppp;
                        let hy = ((stage_rect.min.y + stage_rect.height() * frac) * safe_ppp)
                            .round()
                            / safe_ppp;
                        stage_painter.line_segment(
                            [
                                Pos2::new(vx, stage_rect.min.y),
                                Pos2::new(vx, stage_rect.max.y),
                            ],
                            grid_stroke,
                        );
                        stage_painter.line_segment(
                            [
                                Pos2::new(stage_rect.min.x, hy),
                                Pos2::new(stage_rect.max.x, hy),
                            ],
                            grid_stroke,
                        );
                    }
                }

                stage_painter.rect_stroke(
                    stage_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, Color32::from_rgb(45, 54, 70)),
                    StrokeKind::Outside,
                );

                // Studio Mode: Center Transition column + Right Program canvas
                if let (Some(mid_rect), Some(prog_rect)) = (transition_col_rect, program_vp_rect) {
                    painter.rect(
                        prog_rect,
                        CornerRadius::same(5),
                        BG_STAGE,
                        Stroke::new(1.0_f32, BORDER_DOCK),
                        StrokeKind::Inside,
                    );
                    let prog_name = self
                        .profile
                        .scenes
                        .get(self.program_scene_idx_safe())
                        .map_or("Program", |s| s.name.as_str());
                    painter.text(
                        Pos2::new(prog_rect.center().x, prog_rect.min.y + 11.0),
                        egui::Align2::CENTER_CENTER,
                        format!("Program: {prog_name}"),
                        FontId::proportional(11.5),
                        if self.is_live {
                            ACCENT_CRIMSON
                        } else {
                            TEXT_SECONDARY
                        },
                    );
                    let prog_inner = Rect::from_min_max(
                        Pos2::new(prog_rect.min.x, prog_rect.min.y + 20.0),
                        prog_rect.max,
                    );
                    let (prog_stage, _, _) = compute_zoomed_stage_rect(
                        prog_inner,
                        cw,
                        ch,
                        CanvasZoomMode::ScaleToWindow,
                        Vec2::ZERO,
                        ppp,
                    );
                    painter.rect_filled(prog_stage, CornerRadius::ZERO, BG_CANVAS);
                    let prog_stage_empty = self
                        .available_layers(self.program_scene_idx_safe())
                        .iter()
                        .all(|l| !l.visible || !l.kind.is_visual_renderable());
                    let mut prog_transition_drawn = false;
                    let mut clear_prog_transition = false;
                    let mut prog_stinger_frame_idx: Option<usize> = None;
                    if let Some(tr) = &mut self.active_transition
                        && tr.target_program
                    {
                        if tr.started_at.is_none()
                            && tr.created_at.elapsed() >= Duration::from_millis(90)
                        {
                            tr.started_at = Some(Instant::now());
                        }
                        let dur = (tr.duration_ms.max(50) as f32) / 1000.0;
                        let raw_t = tr
                            .started_at
                            .map_or(0.0, |t0| (t0.elapsed().as_secs_f32() / dur).clamp(0.0, 1.0));
                        if raw_t < 1.0 {
                            let to_tex = if prog_stage_empty {
                                None
                            } else {
                                self.program_preview_texture.as_ref()
                            };
                            if tr.kind == SceneTransitionKind::Stinger
                                && self.stinger_preview_frames.len() >= 2
                            {
                                let full_uv =
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                                let base_tex = if raw_t < tr.middle_progress {
                                    tr.from_texture.as_ref().or(to_tex)
                                } else if to_tex.is_some() {
                                    to_tex
                                } else if raw_t < (tr.middle_progress + 0.05).min(0.80) {
                                    tr.from_texture.as_ref()
                                } else {
                                    None
                                };
                                if let Some(t) = base_tex {
                                    painter.image(t.id(), prog_stage, full_uv, Color32::WHITE);
                                }
                                let max_idx = self.stinger_preview_frames.len() - 1;
                                let idx =
                                    ((raw_t * (max_idx as f32)).round() as usize).min(max_idx);
                                prog_stinger_frame_idx = Some(idx);
                                ui.ctx().request_repaint();
                                prog_transition_drawn = true;
                            } else {
                                let comp = compute_transition_composite(
                                    prog_stage,
                                    tr.kind,
                                    tr.direction,
                                    tr.color,
                                    raw_t,
                                );
                                paint_stage_with_transition(
                                    &painter,
                                    prog_stage,
                                    tr.from_texture.as_ref(),
                                    to_tex,
                                    comp,
                                );
                                ui.ctx().request_repaint();
                                prog_transition_drawn = true;
                            }
                        } else {
                            clear_prog_transition = true;
                        }
                    }
                    if let Some(idx) = prog_stinger_frame_idx
                        && let Some(frame_img) = self.stinger_preview_frames.get(idx)
                    {
                        if self.stinger_last_frame_idx != Some(idx)
                            || self.stinger_overlay_texture.is_none()
                        {
                            if let Some(tex) = &mut self.stinger_overlay_texture {
                                tex.set(frame_img.clone(), TextureOptions::LINEAR);
                            } else {
                                self.stinger_overlay_texture = Some(ui.ctx().load_texture(
                                    "obs_stinger_overlay",
                                    frame_img.clone(),
                                    TextureOptions::LINEAR,
                                ));
                            }
                            self.stinger_last_frame_idx = Some(idx);
                        }
                        if let Some(tex) = &self.stinger_overlay_texture {
                            painter.image(
                                tex.id(),
                                prog_stage,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                    }
                    if clear_prog_transition {
                        self.active_transition = None;
                    }
                    if !prog_transition_drawn
                        && !prog_stage_empty
                        && let Some(tex) = self
                            .program_preview_texture
                            .as_ref()
                            .or(self.preview_texture.as_ref())
                    {
                        painter.image(
                            tex.id(),
                            prog_stage,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    painter.rect_stroke(
                        prog_stage,
                        CornerRadius::ZERO,
                        Stroke::new(
                            1.0_f32,
                            if self.is_live {
                                ACCENT_CRIMSON
                            } else {
                                Color32::from_rgb(45, 54, 70)
                            },
                        ),
                        StrokeKind::Outside,
                    );

                    // Center Transition button stack
                    let mut mid_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_center_size(
                                mid_rect.center(),
                                Vec2::new(mid_rect.width(), 88.0),
                            ))
                            .layout(Layout::top_down(Align::Center)),
                    );
                    mid_ui.spacing_mut().item_spacing.y = 6.0;
                    if mid_ui
                        .add(
                            egui::Button::new(
                                RichText::new("Transition")
                                    .color(Color32::WHITE)
                                    .strong()
                                    .size(12.0),
                            )
                            .fill(OBS_BLUE_SELECTED)
                            .min_size(Vec2::new(mid_rect.width() - 4.0, 28.0)),
                        )
                        .on_hover_text("Push Preview to live Program")
                        .clicked()
                    {
                        self.execute_studio_transition();
                    }
                    mid_ui.label(
                        RichText::new(format!(
                            "{}\n{} ms",
                            self.profile.transition.kind.label(),
                            self.profile.transition.duration_ms
                        ))
                        .color(TEXT_MUTED)
                        .size(10.5),
                    );
                }

                let scale_x = stage_rect.width() / cw.max(1.0);
                let scale_y = stage_rect.height() / ch.max(1.0);

                if !stage_empty
                    && (vp_resp.clicked() || vp_resp.secondary_clicked())
                    && let Some(pos) = vp_resp.interact_pointer_pos()
                {
                    let mut picked = None;
                    for layer in self.active_scene().layers.iter().rev() {
                        if !layer.visible {
                            continue;
                        }
                        let lr = canvas_to_screen_rect(
                            stage_rect,
                            cw,
                            ch,
                            layer.x,
                            layer.y,
                            layer.width,
                            layer.height,
                        );
                        if lr.contains(pos) {
                            picked = Some(layer.id.clone());
                            break;
                        }
                    }
                    self.selected_layer_id = picked;
                }

                if !stage_empty
                    && vp_resp.drag_started()
                    && let Some(pos) = vp_resp.interact_pointer_pos()
                {
                    let mut started_drag = None;
                    if let Some(sel_id) = &self.selected_layer_id
                        && let Some(sel_layer) = self
                            .active_scene()
                            .layers
                            .iter()
                            .find(|l| &l.id == sel_id && l.visible)
                    {
                        let lr = canvas_to_screen_rect(
                            stage_rect,
                            cw,
                            ch,
                            sel_layer.x,
                            sel_layer.y,
                            sel_layer.width,
                            sel_layer.height,
                        );
                        if let Some(handle) = hit_test_handles(lr, pos, 9.0)
                            && sel_layer.allows_drag(handle)
                        {
                            started_drag = Some((sel_layer.id.clone(), handle));
                        }
                    }

                    if started_drag.is_none() {
                        for layer in self.active_scene().layers.iter().rev() {
                            if !layer.visible || layer.locked {
                                continue;
                            }
                            let lr = canvas_to_screen_rect(
                                stage_rect,
                                cw,
                                ch,
                                layer.x,
                                layer.y,
                                layer.width,
                                layer.height,
                            );
                            if let Some(handle) = hit_test_handles(lr, pos, 9.0) {
                                started_drag = Some((layer.id.clone(), handle));
                                break;
                            }
                        }
                    }

                    if let Some((layer_id, handle)) = started_drag {
                        let raw_layer = self
                            .active_scene()
                            .layers
                            .iter()
                            .find(|l| l.id == layer_id)
                            .cloned();
                        if let Some(raw_layer) = raw_layer {
                            self.pending_auto_frame_layers.remove(&layer_id);
                            self.selected_layer_id = Some(layer_id.clone());
                            self.active_drag = Some(ActiveCanvasDrag {
                                layer_id,
                                handle,
                                last_bridge_push: Instant::now(),
                                raw_layer,
                            });
                        }
                    }
                }

                if vp_resp.dragged()
                    && let Some(drag_state) = &mut self.active_drag
                {
                    let delta_screen = vp_resp.drag_delta();
                    if delta_screen.length_sq() > 0.0 {
                        let delta_canvas = Vec2::new(
                            delta_screen.x / scale_x.max(0.01),
                            delta_screen.y / scale_y.max(0.01),
                        );
                        let target_id = drag_state.layer_id.clone();
                        let handle = drag_state.handle;
                        let should_push =
                            drag_state.last_bridge_push.elapsed() >= Duration::from_millis(100);
                        if should_push {
                            drag_state.last_bridge_push = Instant::now();
                        }

                        let mut updated_clone = None;
                        let mut guides = SnapGuides::default();
                        let raw = &mut drag_state.raw_layer;
                        if let Some(l) = self
                            .profile
                            .scenes
                            .get_mut(self.profile.active_scene_idx)
                            .and_then(|s| s.layers.iter_mut().find(|l| l.id == target_id))
                            && l.allows_drag(handle)
                        {
                            guides = apply_drag_step(raw, l, handle, delta_canvas, cw, ch, 12.0);
                            updated_clone = Some(l.clone());
                        }
                        self.snap_guides = guides;
                        ui.ctx().request_repaint();
                        if should_push && let Some(layer_copy) = updated_clone {
                            self.push_single_layer_transform(&layer_copy);
                        }
                    }
                }

                if vp_resp.drag_stopped()
                    && let Some(done_drag) = self.active_drag.take()
                {
                    self.snap_guides = SnapGuides::default();
                    let found = self
                        .active_scene()
                        .layers
                        .iter()
                        .find(|l| l.id == done_drag.layer_id)
                        .cloned();
                    if let Some(l) = found {
                        self.push_single_layer_transform(&l);
                        self.save_profile();
                    }
                }

                for layer in &self.active_scene().layers {
                    if !layer.visible {
                        continue;
                    }
                    let lr = canvas_to_screen_rect(
                        stage_rect,
                        cw,
                        ch,
                        layer.x,
                        layer.y,
                        layer.width,
                        layer.height,
                    );
                    let is_selected = self.selected_layer_id.as_deref() == Some(layer.id.as_str());
                    if is_selected {
                        let box_col = if layer.locked {
                            STATE_AMBER
                        } else {
                            ACCENT_CRIMSON
                        };
                        painter.rect_stroke(
                            lr,
                            CornerRadius::ZERO,
                            Stroke::new(1.5_f32, box_col),
                            StrokeKind::Outside,
                        );

                        for (handle, hp) in handle_positions(lr) {
                            if layer.allows_drag(handle) {
                                let hrect = Rect::from_center_size(hp, Vec2::splat(8.0));
                                painter.rect_filled(hrect, CornerRadius::same(1), Color32::WHITE);
                                painter.rect_stroke(
                                    hrect,
                                    CornerRadius::same(1),
                                    Stroke::new(1.5_f32, box_col),
                                    StrokeKind::Outside,
                                );
                            }
                        }

                        let tag = format!(
                            "{}  {:.0}x{:.0}",
                            layer_display_name(&layer.name),
                            layer.width,
                            layer.height
                        );
                        let galley =
                            painter.layout_no_wrap(tag, FontId::proportional(11.0), TEXT_PRIMARY);
                        let tag_origin = Pos2::new(
                            lr.min.x.max(stage_rect.min.x + 6.0),
                            (lr.min.y - 22.0).max(stage_rect.min.y + 6.0),
                        );
                        let pill_rect = Rect::from_min_size(
                            tag_origin,
                            Vec2::new(galley.size().x + 12.0, galley.size().y + 4.0),
                        );
                        painter.rect_filled(
                            pill_rect,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(15, 18, 24, 220),
                        );
                        painter.galley(
                            Pos2::new(pill_rect.min.x + 6.0, pill_rect.min.y + 2.0),
                            galley,
                            TEXT_PRIMARY,
                        );
                    }
                }

                if self.active_drag.is_some() {
                    let guide = Stroke::new(1.0_f32, ACCENT_CRIMSON);
                    if let Some(gx) = self.snap_guides.x {
                        let x = stage_rect.min.x + gx * scale_x;
                        painter.line_segment(
                            [
                                Pos2::new(x, stage_rect.min.y),
                                Pos2::new(x, stage_rect.max.y),
                            ],
                            guide,
                        );
                    }
                    if let Some(gy) = self.snap_guides.y {
                        let y = stage_rect.min.y + gy * scale_y;
                        painter.line_segment(
                            [
                                Pos2::new(stage_rect.min.x, y),
                                Pos2::new(stage_rect.max.x, y),
                            ],
                            guide,
                        );
                    }
                }

                if self.active_drag.is_none() {
                    let mut source = None;
                    let mut edit = None;
                    vp_resp.context_menu(|ui| {
                        let layers = &self.active_scene().layers;
                        if let Some(id) = &self.selected_layer_id
                            && let Some(pos) = layers.iter().position(|l| &l.id == id)
                        {
                            if let Some(action) = layer_menu_items(
                                ui,
                                &layers[pos],
                                pos + 1 < layers.len(),
                                pos > 0,
                                !self.visual_filter_clipboard.is_empty(),
                                &self.profile.hotkeys,
                            ) {
                                edit = Some((id.clone(), action));
                            }
                        } else {
                            source = sources_add_popup_menu(ui, |k| self.source_available(k));
                        }
                    });
                    if let Some((id, action)) = edit {
                        self.apply_layer_action(&id, action);
                    }
                    if let Some(choice) = source {
                        self.choose_source(choice);
                    }
                }

                if stage_empty {
                    let kinds = [
                        LayerKind::Monitor,
                        LayerKind::Window,
                        LayerKind::Game,
                        LayerKind::Camera,
                        LayerKind::Image,
                    ];
                    let btn_w = 84.0_f32;
                    let gap = 6.0_f32;
                    let row_w = btn_w * kinds.len() as f32 + gap * (kinds.len() - 1) as f32;
                    let area = Rect::from_center_size(stage_rect.center(), Vec2::new(row_w, 60.0));
                    painter.text(
                        Pos2::new(area.center().x, area.min.y + 8.0),
                        egui::Align2::CENTER_CENTER,
                        "Add a source",
                        FontId::proportional(12.5),
                        TEXT_SECONDARY,
                    );
                    let mut empty_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_max(
                                Pos2::new(area.min.x, area.min.y + 24.0),
                                area.max,
                            ))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    empty_ui.spacing_mut().item_spacing.x = gap;
                    for kind in kinds {
                        let btn = egui::Button::new(
                            RichText::new(kind.badge())
                                .color(TEXT_PRIMARY)
                                .strong()
                                .size(12.5),
                        )
                        .fill(BG_DOCK)
                        .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                        .corner_radius(CornerRadius::same(5))
                        .min_size(Vec2::new(btn_w, 32.0));
                        if empty_ui.add(btn).clicked() {
                            self.quick_add_source(kind);
                        }
                    }
                }

                ui.add_space(4.0);
                self.ui_canvas_zoom_bar(ui, panel_w);
                ui.add_space(4.0);
                self.ui_transform_quick_bar(ui, panel_w);
            });
    }

    pub(super) fn ui_canvas_zoom_bar(&mut self, ui: &mut egui::Ui, bar_w: f32) {
        ui.allocate_ui_with_layout(
            Vec2::new(bar_w, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let pct = (self.last_canvas_scale * 100.0).round() as i32;
                if ui
                    .add(egui::Button::new(RichText::new("-").size(12.0)).min_size(Vec2::new(22.0, 20.0)))
                    .on_hover_text("Zoom out")
                    .clicked()
                {
                    let next = (self.last_canvas_scale - 0.1).clamp(0.15, 3.0);
                    self.canvas_zoom = CanvasZoomMode::Manual(next);
                }
                ui.label(
                    RichText::new(format!("{pct}%"))
                        .color(TEXT_SECONDARY)
                        .size(11.5),
                );
                if ui
                    .add(egui::Button::new(RichText::new("+").size(12.0)).min_size(Vec2::new(22.0, 20.0)))
                    .on_hover_text("Zoom in")
                    .clicked()
                {
                    let next = (self.last_canvas_scale + 0.1).clamp(0.15, 3.0);
                    self.canvas_zoom = CanvasZoomMode::Manual(next);
                }

                let cur_mode_lbl = match self.canvas_zoom {
                    CanvasZoomMode::ScaleToWindow => "Scale to Window".to_string(),
                    CanvasZoomMode::Manual(z) => format!("Manual ({}%)", (z * 100.0).round() as i32),
                };
                egui::ComboBox::from_id_salt("obs_canvas_zoom_combo")
                    .selected_text(cur_mode_lbl)
                    .width(126.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                matches!(self.canvas_zoom, CanvasZoomMode::ScaleToWindow),
                                "Scale to Window",
                            )
                            .clicked()
                        {
                            self.canvas_zoom = CanvasZoomMode::ScaleToWindow;
                            self.canvas_pan = Vec2::ZERO;
                        }
                        for (lbl, scale) in [
                            ("Canvas (100%)", 1.0_f32),
                            ("50%", 0.5),
                            ("75%", 0.75),
                            ("150%", 1.5),
                            ("200%", 2.0),
                        ] {
                            let active = matches!(self.canvas_zoom, CanvasZoomMode::Manual(z) if (z - scale).abs() < 0.02);
                            if ui.selectable_label(active, lbl).clicked() {
                                self.canvas_zoom = CanvasZoomMode::Manual(scale);
                                self.canvas_pan = Vec2::ZERO;
                            }
                        }
                    });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} x {}  |  {} FPS",
                            self.profile.width, self.profile.height, self.profile.fps
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                });
            },
        );
    }

    pub(super) fn ui_transform_quick_bar(&mut self, ui: &mut egui::Ui, bar_w: f32) {
        egui::Frame::new()
            .fill(BG_DOCK)
            .stroke(Stroke::new(1.0_f32, BORDER_DOCK))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width((bar_w - 18.0).max(200.0));
                ui.set_height(DOCK_BUTTON_H);
                let sel_id = self
                    .selected_layer_id
                    .clone()
                    .filter(|id| self.active_scene().layers.iter().any(|l| &l.id == id));

                if sel_id.is_none() {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new("No source selected")
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );
                        icon_label_button(
                            ui,
                            ObsIcon::Gear,
                            "Properties",
                            94.0,
                            DOCK_BUTTON_H,
                            false,
                        );
                        icon_label_button(
                            ui,
                            ObsIcon::Filters,
                            "Filters",
                            78.0,
                            DOCK_BUTTON_H,
                            false,
                        );
                    });
                    return;
                }

                let Some(sel_id) = sel_id else {
                    return;
                };
                let mut changed_layer = None;
                let mut bar_action = None;

                if let Some(layer) = self
                    .active_scene_mut()
                    .layers
                    .iter_mut()
                    .find(|l| l.id == sel_id)
                {
                    let is_visual = layer.kind.is_visual_renderable();
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let bar_w = ui.available_width();
                        let (ic_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(19.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            ic_rect,
                            ObsIcon::for_layer(layer.kind),
                            TEXT_PRIMARY,
                        );
                        let name_max_w = if bar_w < 860.0 { 105.0 } else { 150.0 };
                        ui.scope(|ui| {
                            ui.set_max_width(name_max_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(layer_display_name(&layer.name))
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(12.0),
                                )
                                .truncate(),
                            );
                        });

                        // Exact Ref Image 1 OBS Source Context Buttons: [Gear Properties] [Filters]
                        if icon_label_button(
                            ui,
                            ObsIcon::Gear,
                            "Properties",
                            94.0,
                            DOCK_BUTTON_H,
                            true,
                        )
                        .clicked()
                        {
                            bar_action = Some(LayerAction::Properties);
                        }
                        let flt_count = layer.filters.len();
                        let flt_lbl = if flt_count > 0 {
                            format!("Filters ({flt_count})")
                        } else {
                            "Filters".to_string()
                        };
                        if icon_label_button(
                            ui,
                            ObsIcon::Filters,
                            &flt_lbl,
                            78.0,
                            DOCK_BUTTON_H,
                            is_visual,
                        )
                        .clicked()
                        {
                            bar_action = Some(LayerAction::Filters);
                        }

                        let mut modified = false;
                        if is_visual {
                            if bar_w >= 930.0 {
                                ui.separator();
                                modified |= transform_fields(ui, layer, 4);
                            } else {
                                ui.menu_button(RichText::new("Pos").size(11.5), |ui| {
                                    ui.set_min_width(150.0);
                                    egui::Grid::new("compact_transform_pos_grid")
                                        .num_columns(2)
                                        .spacing([8.0, 5.0])
                                        .show(ui, |ui| {
                                            modified |= transform_fields(ui, layer, 1);
                                        });
                                });
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for ((lbl, tip), action) in TRANSFORM_BAR_BUTTONS
                                    .iter()
                                    .zip(TRANSFORM_BAR_ACTIONS)
                                    .rev()
                                {
                                    if ui
                                        .add_enabled(
                                            action.enabled_for(layer),
                                            egui::Button::new(RichText::new(*lbl).size(11.5))
                                                .min_size(Vec2::new(0.0, DOCK_BUTTON_H)),
                                        )
                                        .on_hover_text(*tip)
                                        .clicked()
                                    {
                                        bar_action = Some(action);
                                    }
                                }
                            });
                        }

                        if modified {
                            changed_layer = Some(layer.clone());
                        }
                    });
                }

                if let Some(action) = bar_action {
                    self.apply_layer_action(&sel_id, action);
                }
                if let Some(updated) = changed_layer {
                    self.pending_auto_frame_layers.remove(&updated.id);
                    self.push_single_layer_transform(&updated);
                    self.save_profile();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_user_error_redacts_internal_pipes_and_os_error_codes() {
        assert_eq!(
            friendly_user_error(
                r"Timed out connecting to Named Pipe \\.\pipe\ttl_res_abc123: The system cannot find the file specified. (os error 2)"
            ),
            "Streaming engine failed to connect. Please restart the app."
        );
        assert_eq!(
            friendly_user_error("Bridge process disconnected unexpectedly"),
            "Streaming engine failed to connect. Please restart the app."
        );
        assert_eq!(
            friendly_user_error("RPC call timed out after 15s"),
            "Request timed out. Please try again."
        );
        assert_eq!(
            friendly_user_error("Failed reading config (os error 5)"),
            "Failed reading config"
        );
        assert_eq!(
            friendly_user_error("   "),
            "Something went wrong. Please try again."
        );
        assert_eq!(
            friendly_user_error("Add a visible source before recording."),
            "Add a visible source before recording."
        );
    }
}

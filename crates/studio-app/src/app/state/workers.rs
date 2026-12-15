use super::*;

pub(in crate::app) struct ActiveCanvasDrag {
    pub(in crate::app) layer_id: String,
    pub(in crate::app) handle: DragHandle,
    pub(in crate::app) last_bridge_push: Instant,
    pub(in crate::app) raw_layer: ObsLayer,
}

#[derive(Debug, Clone, Default)]
pub(in crate::app) struct ActiveBoostHandle {
    pub(in crate::app) task_id: String,
    pub(in crate::app) end_time: i64,
}

pub(in crate::app) fn optimize_bridge_response_pids(resp: &Value) {
    let mut pids = Vec::with_capacity(2);
    for key in ["pid", "bridgePid", "mediaServerPid"] {
        if let Some(p) = resp[key].as_u64()
            && p > 0
            && p <= u32::MAX as u64
            && !pids.contains(&(p as u32))
        {
            pids.push(p as u32);
        }
    }
    if !pids.is_empty() {
        let _ = optimize_media_child_processes(&pids);
    }
}

pub(in crate::app) struct PreviewJob {
    pub(in crate::app) preview_gen: u64,
    pub(in crate::app) program_gen: u64,
    pub(in crate::app) canvas_w: i32,
    pub(in crate::app) canvas_h: i32,
    pub(in crate::app) target_phys_size: Option<(u32, u32)>,
    pub(in crate::app) userdata_dir: PathBuf,
    pub(in crate::app) studio_mode: bool,
    pub(in crate::app) layers: Vec<ObsLayer>,
    pub(in crate::app) prog_layers: Option<Vec<ObsLayer>>,
    pub(in crate::app) has_camera_or_media: bool,
    pub(in crate::app) has_mediasdk_capture_layer: bool,
    pub(in crate::app) force_sdk_preview: bool,
    pub(in crate::app) allow_mediasdk_snapshot: bool,
    pub(in crate::app) fast_scale: bool,
    pub(in crate::app) is_dragging: bool,
    pub(in crate::app) client_opt: Option<Arc<BridgeClient>>,
}

pub(in crate::app) struct ActiveTransitionAnim {
    pub(in crate::app) kind: SceneTransitionKind,
    pub(in crate::app) duration_ms: u32,
    pub(in crate::app) direction: i32,
    pub(in crate::app) color: [u8; 4],
    pub(in crate::app) middle_progress: f32,
    pub(in crate::app) target_program: bool,
    pub(in crate::app) from_texture: Option<TextureHandle>,
    pub(in crate::app) created_at: Instant,
    pub(in crate::app) started_at: Option<Instant>,
}

pub(in crate::app) fn spawn_preview_worker(
    cache: Arc<std::sync::Mutex<PreviewImageCache>>,
    inflight: Arc<AtomicBool>,
    tx: mpsc::Sender<WorkerMsg>,
    egui_ctx: egui::Context,
) -> mpsc::SyncSender<PreviewJob> {
    let (job_tx, job_rx) = mpsc::sync_channel::<PreviewJob>(1);
    let _ = thread::Builder::new()
        .name("ttl-preview-worker".into())
        .spawn(move || {
            set_current_thread_below_normal();
            let mut last_mediasdk_snap = Instant::now() - Duration::from_secs(10);
            let mut sdk_preview_gen = None;
            let mut sdk_program_gen = None;
            let mut last_preview_sig: Option<(u64, usize, usize, u64)> = None;
            let mut last_program_sig: Option<(u64, usize, usize, u64)> = None;
            type BoundsCacheVal = ((i32, i32, i32, i32), (u32, u32, u32, u32, u32, u32));
            let mut last_browser_bounds: HashMap<String, BoundsCacheVal> = HashMap::new();
            while let Ok(job) = job_rx.recv() {
                let (req_w, req_h) = job
                    .target_phys_size
                    .map(|(w, h)| (w.clamp(160, 1920), h.clamp(90, 1920)))
                    .unwrap_or((1280, 720));

                let mut frame_img = None;
                let compose = || {
                    let mut guard = cache.lock().ok()?;
                    compose_local_obs_preview(
                        job.canvas_w,
                        job.canvas_h,
                        &job.layers,
                        &mut guard,
                        job.target_phys_size,
                        job.fast_scale || job.is_dragging,
                        Some(job.userdata_dir.as_path()),
                    )
                };
                // The local GDI compositor has no camera, video or phone frames. Switching
                // to it during a drag drops those sources even when the SDK is still healthy.
                let prefer_sdk = (job.has_camera_or_media || job.force_sdk_preview)
                    && !job.studio_mode
                    && job.client_opt.is_some();
                let local_res = if prefer_sdk { None } else { compose() };

                let snap_cooldown_ms = if prefer_sdk && !job.is_dragging {
                    16
                } else {
                    33
                };
                let snap_cooldown_ok = (prefer_sdk
                    || (!job.is_dragging && job.allow_mediasdk_snapshot))
                    && last_mediasdk_snap.elapsed() >= Duration::from_millis(snap_cooldown_ms);
                let should_query_mediasdk = snap_cooldown_ok
                    && !job.studio_mode
                    && (job.force_sdk_preview
                        || (job.has_mediasdk_capture_layer
                            && (job.has_camera_or_media
                                || local_res
                                    .as_ref()
                                    .is_none_or(|res| res.needs_mediasdk_fallback))));

                if should_query_mediasdk && let Some(client) = &job.client_opt {
                    last_mediasdk_snap = Instant::now();
                    let snap_w = req_w.min(960);
                    let snap_h = req_h.min(960);
                    if let Ok(snap) = client.call(
                        "mediasdk.capturePreviewFrame",
                        json!({ "maxWidth": snap_w, "maxHeight": snap_h, "jpegQuality": 65 }),
                        Duration::from_millis(2200),
                    ) && snap["ok"].as_bool().unwrap_or(false)
                        && let Some(p) = snap["path"].as_str()
                    {
                        frame_img =
                            load_image_file_to_color_image(Path::new(p), job.target_phys_size);
                    }
                }

                // Keep a successful SDK frame between snapshots, but never drop a valid
                // local composition when capture fails or the scene generation changes.
                if frame_img.is_some() {
                    sdk_preview_gen = Some(job.preview_gen);
                } else if should_query_mediasdk
                    || sdk_preview_gen != Some(job.preview_gen)
                    || (job.is_dragging && !prefer_sdk)
                    || job.studio_mode
                    || job.client_opt.is_none()
                    || !job.allow_mediasdk_snapshot && !prefer_sdk
                    || local_res
                        .as_ref()
                        .is_some_and(|r| !r.needs_mediasdk_fallback)
                {
                    sdk_preview_gen = None;
                    frame_img = local_res.or_else(compose).map(|r| r.image);
                }

                let mut sent_any = false;
                if let Some(p_layers) = job.prog_layers {
                    let mut prog_img = None;
                    let has_video = p_layers.iter().any(|l| {
                        l.visible
                            && matches!(
                                l.kind,
                                LayerKind::Camera | LayerKind::Media | LayerKind::MobileCast
                            )
                    });
                    if (job.allow_mediasdk_snapshot || has_video)
                        && last_mediasdk_snap.elapsed()
                            >= Duration::from_millis(if has_video { 33 } else { 300 })
                        && let Some(client) = &job.client_opt
                    {
                        sdk_program_gen = None;
                        last_mediasdk_snap = Instant::now();
                        if let Ok(snap) = client.call(
                            "mediasdk.capturePreviewFrame",
                            json!({ "maxWidth": req_w, "maxHeight": req_h, "jpegQuality": 78 }),
                            Duration::from_millis(1800),
                        ) && snap["ok"].as_bool().unwrap_or(false)
                            && let Some(p) = snap["path"].as_str()
                        {
                            prog_img =
                                load_image_file_to_color_image(Path::new(p), job.target_phys_size);
                        }
                    }
                    if prog_img.is_some() {
                        sdk_program_gen = Some(job.program_gen);
                    } else if (sdk_program_gen != Some(job.program_gen)
                        || job.client_opt.is_none()
                        || !(job.allow_mediasdk_snapshot || has_video))
                        && let Ok(mut guard) = cache.lock()
                        && let Some(res) = compose_local_obs_preview(
                            job.canvas_w,
                            job.canvas_h,
                            &p_layers,
                            &mut guard,
                            job.target_phys_size,
                            job.fast_scale,
                            Some(job.userdata_dir.as_path()),
                        )
                    {
                        prog_img = Some(res.image);
                    }
                    if let Some(img) = prog_img {
                        let sig = (
                            job.program_gen,
                            img.size[0],
                            img.size[1],
                            preview_frame_fingerprint(&img),
                        );
                        if last_program_sig != Some(sig) {
                            last_program_sig = Some(sig);
                            let _ = tx.send(WorkerMsg::ProgramPreviewFrameReady {
                                scene_gen: job.program_gen,
                                image: img,
                            });
                            sent_any = true;
                        }
                    }
                }

                if let Some(img) = frame_img {
                    let sig = (
                        job.preview_gen,
                        img.size[0],
                        img.size[1],
                        preview_frame_fingerprint(&img),
                    );
                    if last_preview_sig != Some(sig) {
                        last_preview_sig = Some(sig);
                        let _ = tx.send(WorkerMsg::PreviewFrameReady {
                            scene_gen: job.preview_gen,
                            image: img,
                        });
                        sent_any = true;
                    }
                }
                if !job.is_dragging
                    && job
                        .layers
                        .iter()
                        .any(|l| l.visible && l.kind == LayerKind::Browser)
                    && let Ok(mut guard) = cache.lock()
                {
                    let mut changed_bounds = Vec::new();
                    for layer in &job.layers {
                        if !layer.visible
                            || layer.kind != LayerKind::Browser
                            || !browser_auto_fit_enabled(layer)
                        {
                            continue;
                        }
                        let path = browser_frame_latest_path(&job.userdata_dir, &layer.id);
                        let path_str = path.to_string_lossy();
                        if let Some(b) = guard.visible_content_bounds(path_str.as_ref()) {
                            let crop_key = (
                                layer.crop_left.round() as i32,
                                layer.crop_top.round() as i32,
                                layer.crop_right.round() as i32,
                                layer.crop_bottom.round() as i32,
                            );
                            if last_browser_bounds.get(&layer.id) != Some(&(crop_key, b)) {
                                last_browser_bounds.insert(layer.id.clone(), (crop_key, b));
                                changed_bounds.push(BrowserContentBounds {
                                    layer_id: layer.id.clone(),
                                    img_w: b.0,
                                    img_h: b.1,
                                    min_x: b.2,
                                    min_y: b.3,
                                    max_x: b.4,
                                    max_y: b.5,
                                });
                            }
                        }
                    }
                    if !changed_bounds.is_empty() {
                        let _ = tx.send(WorkerMsg::BrowserContentBoundsReady(changed_bounds));
                        sent_any = true;
                    }
                }

                inflight.store(false, Ordering::SeqCst);
                if sent_any {
                    egui_ctx.request_repaint();
                }
            }
        });
    job_tx
}

#[test]
fn unavailable_capture_does_not_freeze_or_discard_other_sources() {
    let (tx, rx) = mpsc::channel();
    let mut cache = PreviewImageCache::default();
    cache.put_original(
        "mem://visible".into(),
        image::RgbaImage::from_pixel(64, 64, image::Rgba([7, 210, 60, 255])),
    );
    let worker = spawn_preview_worker(
        Arc::new(std::sync::Mutex::new(cache)),
        Arc::new(AtomicBool::new(false)),
        tx,
        egui::Context::default(),
    );
    for (generation, visible) in [(1, true), (2, false), (3, true)] {
        let layers = vec![
            ObsLayer {
                kind: LayerKind::Window,
                payload: json!({"hwnd":"0"}),
                ..Default::default()
            },
            ObsLayer {
                kind: LayerKind::Image,
                image_path: "mem://visible".into(),
                visible,
                ..Default::default()
            },
        ];
        worker
            .send(PreviewJob {
                preview_gen: generation,
                program_gen: 0,
                canvas_w: 160,
                canvas_h: 90,
                target_phys_size: Some((160, 90)),
                userdata_dir: PathBuf::new(),
                studio_mode: false,
                layers,
                prog_layers: None,
                has_camera_or_media: false,
                has_mediasdk_capture_layer: true,
                force_sdk_preview: false,
                allow_mediasdk_snapshot: true,
                fast_scale: true,
                is_dragging: false,
                client_opt: None,
            })
            .unwrap();
        let WorkerMsg::PreviewFrameReady { scene_gen, image } =
            rx.recv_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("expected a newly composed frame");
        };
        assert_eq!(scene_gen, generation);
        assert_eq!(
            image.pixels[0].to_array(),
            if visible {
                [7, 210, 60, 255]
            } else {
                [11, 13, 17, 255]
            }
        );
    }
}
pub(in crate::app) fn spawn_audio_peaks_worker(
    inflight: Arc<AtomicBool>,
    tx: mpsc::Sender<WorkerMsg>,
) -> mpsc::SyncSender<Arc<BridgeClient>> {
    let (req_tx, req_rx) = mpsc::sync_channel::<Arc<BridgeClient>>(1);
    let _ = thread::Builder::new()
        .name("ttl-peaks-worker".into())
        .spawn(move || {
            let mut prev_nonzero = false;
            while let Ok(client) = req_rx.recv() {
                if let Ok(res) = client.call(
                    "mediasdk.getAudioPeaks",
                    json!({}),
                    Duration::from_millis(900),
                ) && let Some(obj) = res.get("peaks").and_then(Value::as_object)
                {
                    let mut map = HashMap::with_capacity(obj.len());
                    let mut any_nonzero = false;
                    for (k, v) in obj {
                        let l = v
                            .get(0)
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0)
                            .clamp(0.0, 1.0) as f32;
                        let r = v
                            .get(1)
                            .and_then(Value::as_f64)
                            .unwrap_or(l as f64)
                            .clamp(0.0, 1.0) as f32;
                        if l > 0.0005 || r > 0.0005 {
                            any_nonzero = true;
                        }
                        map.insert(k.clone(), [l, r]);
                    }
                    if any_nonzero || prev_nonzero {
                        let _ = tx.send(WorkerMsg::AudioPeaksUpdated(map));
                    }
                    prev_nonzero = any_nonzero;
                }
                inflight.store(false, Ordering::SeqCst);
            }
        });
    req_tx
}

pub(in crate::app) struct ImageRequest {
    pub client: Option<Arc<BridgeClient>>,
    pub url: String,
    pub fallbacks: Vec<String>,
    pub gift_cache: Option<PathBuf>,
}

fn cached_gift(
    cache: &Path,
    url: &str,
    fetch: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<ColorImage> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    // Renewed signatures on the same CDN asset must not force another download.
    let mut hash = DefaultHasher::new();
    url.split('?').next()?.hash(&mut hash);
    let file = cache.join(format!("{:016x}.img", hash.finish()));
    if let Ok(bytes) = std::fs::read(&file)
        && let Some(image) = decode_avatar_bytes_to_color_image(&bytes)
    {
        return Some(image);
    }
    let bytes = fetch()?;
    let image = decode_avatar_bytes_to_color_image(&bytes)?;
    if std::fs::create_dir_all(cache).is_ok() {
        let _ = std::fs::write(file, bytes);
    }
    Some(image)
}

#[test]
fn gift_cache_skips_download_on_reopen_and_does_not_cache_invalid_images() {
    let dir = std::env::temp_dir().join(next_unique_id("gift_cache"));
    let url = "https://p16-webcast.tiktokcdn.com/img/rose.webp";
    assert!(cached_gift(&dir, url, || Some(vec![0, 1, 2])).is_none());
    assert!(!dir.exists());
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(3, 3, image::Rgba([7, 30, 45, 255]))
        .write_to(&mut bytes, image::ImageFormat::WebP)
        .unwrap();
    let first = cached_gift(&dir, url, || Some(bytes.into_inner())).unwrap();
    let offline = cached_gift(&dir, &format!("{url}?expires=123"), || {
        panic!("already cached")
    })
    .unwrap();
    assert_eq!(first.pixels, offline.pixels);
    assert_eq!(offline.pixels[0].to_array(), [7, 30, 45, 255]);
    std::fs::remove_dir_all(dir).unwrap();
}

pub(in crate::app) fn spawn_avatar_worker(
    tx: mpsc::Sender<WorkerMsg>,
    egui_ctx: egui::Context,
) -> mpsc::SyncSender<ImageRequest> {
    let (req_tx, req_rx) = mpsc::sync_channel::<ImageRequest>(96);
    let shared_rx = Arc::new(std::sync::Mutex::new(req_rx));
    for idx in 0..3 {
        let worker_rx = Arc::clone(&shared_rx);
        let worker_tx = tx.clone();
        let worker_ctx = egui_ctx.clone();
        let _ = thread::Builder::new()
            .name(format!("ttl-avatar-worker-{idx}"))
            .spawn(move || {
                set_current_thread_below_normal();
                loop {
                    let next_item = match worker_rx.lock() {
                        Ok(guard) => guard.recv().ok(),
                        Err(_) => None,
                    };
                    let Some(ImageRequest {
                        client,
                        url,
                        fallbacks,
                        gift_cache,
                    }) = next_item
                    else {
                        break;
                    };
                    let fetch = || {
                        let res = client
                            .as_ref()?
                            .call(
                                "im.fetchAvatar",
                                json!({"url":url,"fallbackUrls":fallbacks}),
                                Duration::from_millis(12_000),
                            )
                            .ok()?;
                        if !res["ok"].as_bool()? {
                            return None;
                        }
                        decode_base64_bytes(res["pngBase64"].as_str()?)
                    };
                    let image = if let Some(cache) = gift_cache {
                        cached_gift(&cache, &url, fetch)
                    } else {
                        fetch().and_then(|bytes| decode_avatar_bytes_to_color_image(&bytes))
                    };
                    let response = if client.is_none() && image.is_none() {
                        WorkerMsg::GiftCacheMiss(url)
                    } else {
                        WorkerMsg::AvatarLoaded { url, image }
                    };
                    let _ = worker_tx.send(response);
                    worker_ctx.request_repaint();
                }
            });
    }
    req_tx
}

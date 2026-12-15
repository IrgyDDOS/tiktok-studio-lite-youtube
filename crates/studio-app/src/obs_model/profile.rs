use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameTag {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostCard {
    pub id: String,
    pub task_id: String,
    pub name: String,
    pub status: i64,
    pub expire_time: i64,
    pub effective_duration_sec: i64,
    pub card_source: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DockLayout {
    pub weights: [f32; 5],
    pub height: f32,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self {
            weights: [0.145, 0.195, 0.285, 0.155, 0.220],
            height: 254.0,
        }
    }
}

pub const YOUTUBE_CATEGORIES: &[(&str, &str)] = &[
    ("20", "Gaming"),
    ("24", "Entertainment"),
    ("22", "People & Blogs"),
    ("10", "Music"),
    ("17", "Sports"),
    ("23", "Comedy"),
    ("27", "Education"),
    ("28", "Science & Technology"),
    ("25", "News & Politics"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YoutubeBroadcastItem {
    pub id: String,
    pub title: String,
    pub privacy_status: String,
    pub scheduled_start_time: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum YoutubeAuthMode {
    #[default]
    GoogleAccount,
    StreamKey,
}

fn default_youtube_rtmp_url() -> String {
    "rtmp://a.rtmp.youtube.com/live2".into()
}

fn default_youtube_privacy() -> String {
    "public".into()
}

fn default_youtube_latency() -> String {
    "low".into()
}

fn default_youtube_category_id() -> String {
    "20".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YoutubeStreamSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub auth_mode: YoutubeAuthMode,
    #[serde(default = "default_youtube_rtmp_url")]
    pub rtmp_url: String,
    #[serde(default)]
    pub stream_key: String,
    #[serde(default = "default_true")]
    pub sync_title_with_tiktok: bool,
    #[serde(default)]
    pub custom_title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_youtube_category_id")]
    pub category_id: String,
    #[serde(default = "default_youtube_privacy")]
    pub privacy: String,
    #[serde(default = "default_youtube_latency")]
    pub latency: String,
    #[serde(default)]
    pub made_for_kids: bool,
    #[serde(default = "default_true")]
    pub enable_dvr: bool,
    #[serde(default = "default_true")]
    pub enable_auto_start: bool,
    #[serde(default = "default_true")]
    pub enable_auto_stop: bool,
    #[serde(default)]
    pub thumbnail_path: String,
    #[serde(default)]
    pub existing_broadcast_id: String,
    #[serde(default)]
    pub last_channel_title: String,
    #[serde(default)]
    pub last_channel_handle: String,
}

impl Default for YoutubeStreamSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            auth_mode: YoutubeAuthMode::GoogleAccount,
            rtmp_url: default_youtube_rtmp_url(),
            stream_key: String::new(),
            sync_title_with_tiktok: true,
            custom_title: String::new(),
            description: String::new(),
            category_id: default_youtube_category_id(),
            privacy: default_youtube_privacy(),
            latency: default_youtube_latency(),
            made_for_kids: false,
            enable_dvr: true,
            enable_auto_start: true,
            enable_auto_stop: true,
            thumbnail_path: String::new(),
            existing_broadcast_id: String::new(),
            last_channel_title: String::new(),
            last_channel_handle: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObsProfile {
    pub scenes: Vec<ObsScene>,
    pub active_scene_idx: usize,
    pub audio_channels: Vec<ObsAudioChannel>,
    #[serde(default)]
    pub audio_default_migrated: bool,
    pub room_title: String,
    pub is_game_topic: bool,
    pub game_tag_id: String,
    #[serde(default)]
    pub game_tag_name: String,
    #[serde(default)]
    pub cached_game_tags: Vec<GameTag>,
    pub is_portrait: bool,
    pub width: i32,
    pub height: i32,
    pub fps: i32,
    pub bitrate_kbps: i32,
    pub audio_bitrate_kbps: i32,
    pub video_codec_name: String,
    pub auto_adapt_enabled: bool,
    pub preview_enabled: bool,
    pub probe_upload_mbps: f64,
    #[serde(default)]
    pub last_nickname: String,
    #[serde(default)]
    pub last_uid: String,
    #[serde(default)]
    pub transition: SceneTransitionConfig,
    #[serde(default)]
    pub mixer_layout: AudioMixerLayout,
    #[serde(default)]
    pub record_output_dir: String,
    #[serde(default = "default_record_format")]
    pub record_format: String,
    #[serde(default)]
    pub record_bitrate_kbps: i32,
    #[serde(default)]
    pub eco_mode: bool,
    #[serde(default = "default_true")]
    pub show_live_feed: bool,
    #[serde(default)]
    pub hidden_docks: [bool; 5],
    #[serde(default)]
    pub dock_layout: DockLayout,
    #[serde(default = "default_true")]
    pub download_gift_images: bool,
    #[serde(default)]
    pub show_canvas_grid: bool,
    #[serde(default)]
    pub live_feed_settings: LiveFeedSettings,
    #[serde(default)]
    pub hotkeys: HotkeyMap,
    #[serde(default)]
    pub youtube: YoutubeStreamSettings,
}

impl Default for ObsProfile {
    fn default() -> Self {
        Self {
            scenes: vec![ObsScene {
                id: "scene_1".into(),
                name: "Scene 1".into(),
                layers: Vec::new(),
            }],
            active_scene_idx: 0,
            audio_channels: Vec::new(),
            audio_default_migrated: false,
            room_title: "Live Stream".into(),
            is_game_topic: true,
            game_tag_id: String::new(),
            game_tag_name: String::new(),
            cached_game_tags: Vec::new(),
            is_portrait: false,
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 6000,
            audio_bitrate_kbps: 160,
            video_codec_name: "h264".into(),
            auto_adapt_enabled: true,
            preview_enabled: true,
            probe_upload_mbps: 10.0,
            last_nickname: String::new(),
            last_uid: String::new(),
            transition: SceneTransitionConfig::default(),
            mixer_layout: AudioMixerLayout::Horizontal,
            record_output_dir: String::new(),
            record_format: default_record_format(),
            record_bitrate_kbps: 0,
            eco_mode: false,
            show_live_feed: true,
            hidden_docks: [false; 5],
            dock_layout: DockLayout::default(),
            download_gift_images: true,
            show_canvas_grid: false,
            live_feed_settings: LiveFeedSettings::default(),
            hotkeys: HotkeyMap::default(),
            youtube: YoutubeStreamSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimePowerInput {
    pub minimized: bool,
    pub focused: bool,
    pub preview_enabled: bool,
    pub has_visible_layers: bool,
    pub has_audio_channels: bool,
    pub is_live: bool,
    pub is_recording: bool,
    pub eco_mode: bool,
    pub busy_or_polling: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeCadence {
    pub preview_interval_ms: Option<u64>,
    pub peaks_interval_ms: Option<u64>,
    pub repaint_interval_ms: Option<u64>,
    pub drop_preview_buffers: bool,
    pub preview_paused_by_eco: bool,
    pub allow_mediasdk_snapshot: bool,
    pub fast_preview_scale: bool,
    pub max_preview_dim: u32,
}

/// Computes adaptive polling and repaint intervals so preview stays fluid and comfortable to
/// watch (50-60 FPS focused, 30-36 FPS on a 2nd monitor via 2ms fast CPU GDI BitBlt), while
/// skipping GPU-stalling MediaSDK snapshot readbacks during unfocused live gaming.
pub fn compute_runtime_cadence(input: RuntimePowerInput) -> RuntimeCadence {
    if input.minimized {
        let repaint = if input.is_live || input.is_recording || input.busy_or_polling {
            Some(1000)
        } else {
            None
        };
        return RuntimeCadence {
            preview_interval_ms: None,
            peaks_interval_ms: None,
            repaint_interval_ms: repaint,
            drop_preview_buffers: true,
            preview_paused_by_eco: false,
            allow_mediasdk_snapshot: false,
            fast_preview_scale: true,
            max_preview_dim: 0,
        };
    }

    let preview_paused_by_eco =
        input.eco_mode && input.preview_enabled && (input.is_live || input.is_recording);
    let preview_active =
        input.preview_enabled && input.has_visible_layers && !preview_paused_by_eco;

    let preview_interval_ms = if !preview_active {
        None
    } else if input.eco_mode {
        Some(if input.focused { 200 } else { 600 })
    } else if input.is_live || input.is_recording {
        // Fluid 50 FPS focused / ~36 FPS 2nd-monitor gaming using fast unoccluded GDI BitBlt (~2ms CPU, 0% GPU)
        Some(if input.focused { 20 } else { 28 })
    } else if !input.focused {
        // Keep 2nd-monitor preview smooth (~30 FPS) even before going live
        Some(33)
    } else {
        Some(16)
    };

    let peaks_interval_ms = if !input.has_audio_channels {
        None
    } else if input.eco_mode {
        Some(if input.focused { 250 } else { 500 })
    } else if !input.focused {
        Some(180)
    } else {
        Some(100)
    };

    let mut repaint_ms: Option<u64> = None;
    for candidate in [
        preview_interval_ms,
        peaks_interval_ms,
        if input.busy_or_polling {
            Some(150)
        } else {
            None
        },
        if input.is_live || input.is_recording {
            Some(500)
        } else {
            None
        },
    ]
    .into_iter()
    .flatten()
    {
        repaint_ms = Some(repaint_ms.map_or(candidate, |cur| cur.min(candidate)));
    }

    let max_preview_dim = if input.eco_mode {
        640
    } else if input.is_live || input.is_recording {
        if input.focused { 1024 } else { 960 }
    } else if !input.focused {
        1024
    } else {
        1280
    };
    let drop_preview_buffers = !input.preview_enabled || preview_paused_by_eco;
    // Never trigger MediaSDK GPU-to-disk JPEG CreateSnapshot while unfocused during active
    // streaming/recording (protects 3D games / heavy shaders from GPU pipeline stalls).
    let allow_mediasdk_snapshot =
        preview_active && (input.focused || !(input.is_live || input.is_recording));
    // COLORONCOLOR GDI stretch + fast Triangle overlay scaling keeps 60 FPS preview & drag smooth.
    let fast_preview_scale = true;

    RuntimeCadence {
        preview_interval_ms,
        peaks_interval_ms,
        repaint_interval_ms: repaint_ms,
        drop_preview_buffers,
        preview_paused_by_eco,
        allow_mediasdk_snapshot,
        fast_preview_scale,
        max_preview_dim,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamSyncAction {
    None,
    /// Temporarily adjust MediaSDK ABR offset (negative kbps drains send queue; 0 restores full target).
    SetAbrOffset(i32),
    /// Flush stale RTMP/RTMPQ send buffer by reconnecting ingest on the exact same LIVE room.
    ResyncStream {
        reason: String,
        delay_ms: i64,
    },
    /// Auto-resync exhausted after repeated network drops; end live cleanly.
    GiveUpDisconnect(String),
}

#[derive(Debug, Clone, Default)]
pub struct StreamSyncMonitor {
    delay_high_streak: u32,
    stall_streak: u32,
    healthy_streak: u32,
    abr_throttled: bool,
    consecutive_resyncs: u32,
}

impl StreamSyncMonitor {
    pub const MAX_CONSECUTIVE_RESYNCS: u32 = 5;
    pub const RESYNC_COOLDOWN_SECS: u64 = 25;

    pub fn evaluate(
        &mut self,
        is_streaming: bool,
        package_delay_ms: i64,
        send_bitrate_kbps: f64,
        enc_fps: f64,
        last_resync_elapsed_secs: u64,
        last_error: &str,
    ) -> StreamSyncAction {
        let can_resync = last_resync_elapsed_secs >= Self::RESYNC_COOLDOWN_SECS
            && self.consecutive_resyncs < Self::MAX_CONSECUTIVE_RESYNCS;

        if !is_streaming {
            self.delay_high_streak = 0;
            self.stall_streak = 0;
            self.healthy_streak = 0;
            if self.consecutive_resyncs < Self::MAX_CONSECUTIVE_RESYNCS {
                return StreamSyncAction::ResyncStream {
                    reason: if last_error.trim().is_empty() {
                        "signal drop".into()
                    } else {
                        last_error.trim().to_string()
                    },
                    delay_ms: package_delay_ms.max(0),
                };
            }
            return StreamSyncAction::GiveUpDisconnect(if last_error.trim().is_empty() {
                "Stream disconnected after retry limit".into()
            } else {
                last_error.trim().to_string()
            });
        }

        let delay = package_delay_ms.max(0);
        let stalled = enc_fps >= 5.0 && send_bitrate_kbps < 80.0;

        if delay >= 4000 {
            self.delay_high_streak = self.delay_high_streak.saturating_add(1);
            self.healthy_streak = 0;
        } else {
            self.delay_high_streak = 0;
        }

        if stalled {
            self.stall_streak = self.stall_streak.saturating_add(1);
            self.healthy_streak = 0;
        } else {
            self.stall_streak = 0;
        }

        // Immediate flush on extreme send-queue backlog (>=7s), sustained backlog (>=4s for 2 ticks),
        // or stalled upload (<80 kbps for 3 ticks while encoder keeps producing frames).
        if can_resync && (delay >= 7000 || self.delay_high_streak >= 2) {
            self.delay_high_streak = 0;
            self.stall_streak = 0;
            return StreamSyncAction::ResyncStream {
                reason: format!("high delay ({:.1}s)", delay as f64 / 1000.0),
                delay_ms: delay,
            };
        }
        if can_resync && self.stall_streak >= 3 {
            self.stall_streak = 0;
            self.delay_high_streak = 0;
            return StreamSyncAction::ResyncStream {
                reason: "upload stall".into(),
                delay_ms: delay,
            };
        }

        // Stage 1: shed bitrate proactively via ABRConfig when backlog hits >=1.5s, restore once <0.8s.
        if delay >= 1500 && !self.abr_throttled {
            self.abr_throttled = true;
            return StreamSyncAction::SetAbrOffset(-600);
        }
        if delay < 800 && !stalled {
            self.healthy_streak = self.healthy_streak.saturating_add(1);
            if self.healthy_streak >= 10 {
                self.consecutive_resyncs = 0;
            }
            if self.abr_throttled {
                self.abr_throttled = false;
                return StreamSyncAction::SetAbrOffset(0);
            }
        }

        StreamSyncAction::None
    }

    pub fn record_resync_attempt(&mut self, succeeded: bool) {
        self.delay_high_streak = 0;
        self.stall_streak = 0;
        self.healthy_streak = 0;
        self.abr_throttled = false;
        if succeeded {
            self.consecutive_resyncs = self.consecutive_resyncs.saturating_add(1);
        } else {
            self.consecutive_resyncs = Self::MAX_CONSECUTIVE_RESYNCS;
        }
    }
}

/// Returns true only when live stream telemetry indicates real sustained encoding/CPU/network
/// stress (not merely 95-99% 3D shader GPU usage while dedicated NVENC hardware holds full FPS).
pub fn is_live_stream_genuinely_stressed(
    enc_fps: f64,
    target_fps: i32,
    cpu_pct: f64,
    send_bitrate_kbps: f64,
    target_bitrate_kbps: i32,
) -> bool {
    let fps_stressed = target_fps > 0 && enc_fps > 0.5 && enc_fps < (target_fps as f64) * 0.82;
    let cpu_stressed = cpu_pct >= 93.0;
    let net_stressed = target_bitrate_kbps > 0
        && send_bitrate_kbps > 1.0
        && send_bitrate_kbps < (target_bitrate_kbps as f64) * 0.45;
    fps_stressed || cpu_stressed || net_stressed
}

/// Scales the stage physical preview target down to `max_dim` when Eco mode caps preview resolution.
pub fn effective_preview_target_size(
    stage_phys: Option<(u32, u32)>,
    canvas_w: i32,
    canvas_h: i32,
    max_dim: u32,
) -> Option<(u32, u32)> {
    let base = stage_phys.or(if canvas_w > 0 && canvas_h > 0 {
        Some((canvas_w as u32, canvas_h as u32))
    } else {
        None
    })?;
    let cap = max_dim.max(64);
    let longest = base.0.max(base.1);
    if longest <= cap {
        return Some(base);
    }
    let scale = (cap as f32) / (longest as f32);
    let w = ((base.0 as f32 * scale).round() as u32).max(64);
    let h = ((base.1 as f32 * scale).round() as u32).max(64);
    Some((w, h))
}

#[derive(Debug, Clone)]
pub struct SourceCandidate {
    pub kind: LayerKind,
    pub key: String,
    pub label: String,
    pub source_width: f32,
    pub source_height: f32,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct AudioCandidate {
    pub kind: AudioChannelKind,
    pub id: String,
    pub label: String,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct EncoderCandidate {
    pub label: String,
    pub codec: String,
}

#[derive(Debug, Clone, Default)]
pub struct HardwareCatalog {
    pub monitors: Vec<SourceCandidate>,
    pub games: Vec<SourceCandidate>,
    pub windows: Vec<SourceCandidate>,
    pub cameras: Vec<SourceCandidate>,
    pub mics: Vec<AudioCandidate>,
    pub speakers: Vec<AudioCandidate>,
    pub app_audios: Vec<AudioCandidate>,
    pub encoders: Vec<EncoderCandidate>,
    pub default_mic_id: String,
    pub default_speaker_id: String,
    pub app_audio_supported: bool,
}

pub fn go_live_blocker(
    engine_ready: bool,
    busy: bool,
    logged_in: bool,
    layers: &[ObsLayer],
) -> Option<&'static str> {
    if !engine_ready {
        Some("Starting")
    } else if busy {
        Some("Please wait")
    } else if !logged_in {
        Some("Sign in first")
    } else if !layers.iter().any(|l| l.visible) {
        Some("Add a source")
    } else {
        None
    }
}

pub fn boost_use_blocker(
    logged_in: bool,
    is_live: bool,
    active_boost: bool,
    card_expired: bool,
) -> Option<&'static str> {
    if !logged_in {
        Some("Sign in first")
    } else if card_expired {
        Some("Expired")
    } else if active_boost {
        Some("Already active")
    } else if !is_live {
        Some("Go live first")
    } else {
        None
    }
}

pub fn format_boost_duration(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    if secs < 60 {
        return format!("{secs}s");
    }
    if secs < 3600 {
        return format!("{}m", secs / 60);
    }
    let hours = secs / 3600;
    let rem_mins = (secs % 3600) / 60;
    if rem_mins == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {rem_mins}m")
    }
}

pub fn format_boost_expiry(expire_unix: i64, now_unix: i64) -> String {
    if expire_unix <= 0 {
        return String::new();
    }
    let remaining = expire_unix.saturating_sub(now_unix);
    if remaining <= 0 {
        "Expired".to_string()
    } else if remaining < 60 {
        "<1m left".to_string()
    } else if remaining < 3600 {
        format!("{}m left", remaining / 60)
    } else if remaining < 86_400 {
        format!("{}h left", remaining / 3600)
    } else {
        format!("{}d left", remaining / 86_400)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkHealth {
    Unknown,
    Good,
    Fair,
    Poor,
}

/// Health from the latest stats tick: send bitrate against the target and frames dropped
/// since the previous tick. No ticks yet means no verdict.
pub fn link_health(
    send_kbps: f64,
    target_kbps: i32,
    drops_since_last: i64,
    ticks: u32,
) -> LinkHealth {
    if ticks == 0 || target_kbps <= 0 || !send_kbps.is_finite() {
        return LinkHealth::Unknown;
    }
    let ratio = send_kbps / f64::from(target_kbps);
    if ratio < 0.4 || drops_since_last > 30 {
        LinkHealth::Poor
    } else if ratio < 0.7 || drops_since_last > 0 {
        LinkHealth::Fair
    } else {
        LinkHealth::Good
    }
}

/// Bounded undo/redo of whole snapshots. `record` takes the state from before an edit.
pub struct UndoHistory<T> {
    undo: VecDeque<T>,
    redo: Vec<T>,
    cap: usize,
}

impl<T> UndoHistory<T> {
    pub fn new(cap: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            cap: cap.max(1),
        }
    }

    pub fn record(&mut self, before: T) {
        self.undo.push_back(before);
        while self.undo.len() > self.cap {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, current: T) -> Option<T> {
        let prev = self.undo.pop_back()?;
        self.redo.push(current);
        Some(prev)
    }

    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.redo.pop()?;
        self.undo.push_back(current);
        while self.undo.len() > self.cap {
            self.undo.pop_front();
        }
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

pub fn decode_base64_bytes(input: &str) -> Option<Vec<u8>> {
    let clean = input
        .trim()
        .strip_prefix("data:image/png;base64,")
        .or_else(|| input.trim().strip_prefix("data:image/jpeg;base64,"))
        .unwrap_or_else(|| input.trim());
    if clean.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;

    for b in clean.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

pub fn parse_json_u64(v: &Value) -> u64 {
    if let Some(n) = v.as_u64() {
        return n;
    }
    if let Some(n) = v.as_i64()
        && n >= 0
    {
        return n as u64;
    }
    v.as_str()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn parse_json_i64(v: &Value) -> i64 {
    if let Some(n) = v.as_i64() {
        return n;
    }
    if let Some(n) = v.as_u64() {
        return i64::try_from(n).unwrap_or(i64::MAX);
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
    {
        return f.round() as i64;
    }
    v.as_str()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

pub fn parse_json_id(v: &Value) -> String {
    v.as_str()
        .map(str::trim)
        .map(str::to_string)
        .or_else(|| v.as_i64().map(|n| n.to_string()))
        .or_else(|| v.as_u64().map(|n| n.to_string()))
        .unwrap_or_default()
}

pub fn parse_boost_cards(raw: &Value) -> Vec<BoostCard> {
    let Some(arr) = raw.get("cards").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let id = parse_json_id(&item["id"]);
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let task_id = parse_json_id(&item["taskId"]);
        let raw_name = item["name"].as_str().unwrap_or("").trim();
        let name = if raw_name.is_empty() {
            "Boost Card".to_string()
        } else {
            raw_name.to_string()
        };
        let status = parse_json_i64(&item["status"]);
        let raw_expire = parse_json_i64(&item["expireTime"]);
        let expire_time = if raw_expire >= 1_000_000_000_000 {
            raw_expire / 1000
        } else {
            raw_expire.max(0)
        };
        let effective_duration_sec = parse_json_i64(&item["effectiveDurationSec"]).max(0);
        let card_source = parse_json_id(&item["cardSource"]);
        out.push(BoostCard {
            id,
            task_id,
            name,
            status,
            expire_time,
            effective_duration_sec,
            card_source,
        });
    }
    out
}

pub fn parse_game_tags(raw: &Value) -> Vec<GameTag> {
    let Some(arr) = raw.get("tags").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let id = item["id"]
            .as_str()
            .map(str::trim)
            .map(str::to_string)
            .or_else(|| item["id"].as_i64().map(|n| n.to_string()))
            .or_else(|| item["id"].as_u64().map(|n| n.to_string()))
            .unwrap_or_default();
        let name = item["name"].as_str().unwrap_or("").trim().to_string();
        if id.is_empty() || name.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        out.push(GameTag { id, name });
    }
    out
}

pub fn filter_game_tags<'a>(tags: &'a [GameTag], query: &str) -> Vec<&'a GameTag> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return tags.iter().collect();
    }
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for tag in tags {
        let lower = tag.name.to_ascii_lowercase();
        if lower.starts_with(&q) {
            prefix.push(tag);
        } else if lower.contains(&q) {
            contains.push(tag);
        }
    }
    prefix.extend(contains);
    prefix
}

fn normalize_match_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = true;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn contains_whole_phrase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let left_ok = abs == 0 || bytes[abs - 1] == b' ';
        let right_ok = end == bytes.len() || bytes[end] == b' ';
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.is_empty() {
        return b_bytes.len();
    }
    if b_bytes.is_empty() {
        return a_bytes.len();
    }
    let mut prev: Vec<usize> = (0..=b_bytes.len()).collect();
    let mut curr = vec![0usize; b_bytes.len() + 1];
    for (i, &ca) in a_bytes.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_bytes.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_bytes.len()]
}

fn known_exe_tag_alias(exe_lower: &str) -> Option<&'static str> {
    match exe_lower {
        "javaw.exe" | "minecraft.windows.exe" | "minecraft.exe" => Some("minecraft"),
        "cs2.exe" => Some("counter strike 2"),
        "gta5.exe" => Some("grand theft auto v"),
        "r5apex.exe" => Some("apex legends"),
        "robloxplayerbeta.exe" => Some("roblox"),
        "tslgame.exe" => Some("pubg battlegrounds"),
        _ => None,
    }
}

pub fn match_game_tag<'a>(
    tags: &'a [GameTag],
    exe_name: &str,
    window_title: &str,
) -> Option<&'a GameTag> {
    if tags.is_empty() {
        return None;
    }
    let exe_base = normalize_exe_name(exe_name);
    let exe_lower = exe_base.to_ascii_lowercase();
    let exe_stem = exe_lower.strip_suffix(".exe").unwrap_or(&exe_lower);
    let exe_norm = normalize_match_text(exe_stem);
    let exe_compact = exe_norm.replace(' ', "");
    let title_norm = normalize_match_text(window_title);
    let title_compact = title_norm.replace(' ', "");
    let title_tokens: Vec<&str> = title_norm.split_whitespace().collect();
    let alias = known_exe_tag_alias(&exe_lower);

    let mut best: Option<(usize, &'a GameTag)> = None;
    for tag in tags {
        let tag_norm = normalize_match_text(&tag.name);
        if tag_norm.is_empty() {
            continue;
        }
        let tag_compact = tag_norm.replace(' ', "");
        let mut score = 0usize;

        if let Some(target_alias) = alias {
            if tag_norm == target_alias {
                score = score.max(1000);
            } else if tag_norm.starts_with(target_alias)
                && tag_norm.as_bytes().get(target_alias.len()) == Some(&b' ')
            {
                score = score.max(900);
            }
        }

        if !title_norm.is_empty() && title_norm == tag_norm {
            score = score.max(850);
        }
        if !exe_norm.is_empty() && exe_norm == tag_norm {
            score = score.max(820);
        }
        if tag_compact.len() >= 4 && !exe_compact.is_empty() && exe_compact == tag_compact {
            score = score.max(820);
        }
        if tag_norm.len() >= 3 && !title_norm.is_empty() {
            if title_norm.starts_with(&tag_norm)
                && title_norm
                    .as_bytes()
                    .get(tag_norm.len())
                    .is_none_or(|&b| b == b' ')
            {
                score = score.max(700 + tag_norm.len().min(50));
            } else if contains_whole_phrase(&title_norm, &tag_norm) {
                score = score.max(600 + tag_norm.len().min(50));
            }
        }
        if tag_compact.len() >= 4 && !exe_compact.is_empty() && exe_compact.contains(&tag_compact) {
            score = score.max(550 + tag_compact.len().min(50));
        }
        if title_norm.len() >= 4 && contains_whole_phrase(&tag_norm, &title_norm) {
            score = score.max(450 + title_norm.len().min(50));
        }

        if score == 0 && tag_compact.len() >= 5 {
            let tag_tokens: Vec<&str> = tag_norm.split_whitespace().collect();
            if !title_tokens.is_empty() && !tag_tokens.is_empty() {
                let matched_chars: usize = tag_tokens
                    .iter()
                    .filter(|tt| title_tokens.contains(tt))
                    .map(|tt| tt.len())
                    .sum();
                let total_chars: usize = tag_tokens.iter().map(|tt| tt.len()).sum();
                if total_chars > 0 && matched_chars >= 4 {
                    let ratio = (matched_chars as f32) / (total_chars as f32);
                    if ratio >= 0.70 {
                        score = score.max(300 + (ratio * 100.0) as usize);
                    }
                }
            }

            let candidates = [
                title_compact.as_str(),
                exe_compact.as_str(),
                title_tokens.first().copied().unwrap_or(""),
            ];
            for cand in candidates {
                if cand.len() < 5 {
                    continue;
                }
                let max_len = cand.len().max(tag_compact.len());
                if cand.len().abs_diff(tag_compact.len()) > 2 {
                    continue;
                }
                let dist = levenshtein_distance(cand, &tag_compact);
                let sim = 1.0 - (dist as f32) / (max_len as f32);
                if dist <= 2 && sim >= 0.80 {
                    score = score.max(250 + (sim * 100.0) as usize);
                }
            }
        }

        if score > 0 && best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, tag));
        }
    }
    best.map(|(_, tag)| tag)
}

pub fn build_create_room_params(title: &str, is_game_topic: bool, game_tag_id: &str) -> Value {
    let trimmed_tag = game_tag_id.trim();
    if is_game_topic {
        json!({
            "title": title,
            "isGameTopic": true,
            "hashtagId": GAMING_HASHTAG_ID,
            "gameTagId": if trimmed_tag.is_empty() { Value::Null } else { Value::String(trimmed_tag.to_string()) },
        })
    } else {
        json!({
            "title": title,
            "isGameTopic": false,
            "hashtagId": Value::Null,
            "gameTagId": Value::Null,
        })
    }
}

pub fn is_self_studio_window(title: &str, execute_name: &str) -> bool {
    let t = title.trim().to_ascii_lowercase();
    if t.contains("tiktok studio lite") || t.contains("tiktok live studio lite") {
        return true;
    }
    let base = execute_name
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    base == "tiktok-studio-lite.exe"
        || base.starts_with("tiktok-studio-lite.")
        || base == "mediasdk_server.exe"
        || base == "tiktok live studio.exe"
}

pub fn parse_hardware_catalog(raw: &Value) -> HardwareCatalog {
    let mut cat = HardwareCatalog {
        default_mic_id: raw
            .get("defaultMicId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        default_speaker_id: raw
            .get("defaultSpeakerId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        ..Default::default()
    };

    if let Some(monitors) = raw.get("monitors").and_then(Value::as_array) {
        for (i, m) in monitors.iter().enumerate() {
            let w = m["rect"]["width"].as_f64().unwrap_or(1920.0) as f32;
            let h = m["rect"]["height"].as_f64().unwrap_or(1080.0) as f32;
            let key = m["did"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("monitor_{i}"), str::to_string);
            cat.monitors.push(SourceCandidate {
                kind: LayerKind::Monitor,
                key,
                label: format!("Display {} ({}x{})", i + 1, w as i32, h as i32),
                source_width: w.max(64.0),
                source_height: h.max(64.0),
                payload: m.clone(),
            });
        }
    }

    if let Some(games) = raw.get("games").and_then(Value::as_array) {
        for (i, g) in games.iter().enumerate() {
            let exe = g["executeName"].as_str().unwrap_or("");
            let title = g["titleName"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| (!exe.trim().is_empty()).then_some(exe))
                .unwrap_or("Game")
                .trim();
            if is_self_studio_window(title, exe) {
                continue;
            }
            let w = g["windowSize"]["x"].as_f64().unwrap_or(1920.0) as f32;
            let h = g["windowSize"]["y"].as_f64().unwrap_or(1080.0) as f32;
            let hwnd = g["hwnd"]
                .as_str()
                .map(str::to_string)
                .or_else(|| g["hwnd"].as_u64().map(|n| n.to_string()))
                .unwrap_or_else(|| format!("game_{i}"));
            let exe_short = exe.rsplit(['\\', '/']).next().unwrap_or(exe).trim();
            let game_label = if exe_short.is_empty() || title.eq_ignore_ascii_case(exe_short) {
                title.to_string()
            } else {
                format!("[{exe_short}] {title}")
            };
            cat.games.push(SourceCandidate {
                kind: LayerKind::Game,
                key: format!("game_{hwnd}"),
                label: game_label,
                source_width: if w > 32.0 { w } else { 1920.0 },
                source_height: if h > 32.0 { h } else { 1080.0 },
                payload: g.clone(),
            });
        }
    }

    if let Some(windows) = raw.get("windows").and_then(Value::as_array) {
        for (i, wobj) in windows.iter().enumerate() {
            let title = wobj["titleName"].as_str().unwrap_or("").trim();
            let exe = wobj["executeName"].as_str().unwrap_or("");
            if title.is_empty() || is_self_studio_window(title, exe) {
                continue;
            }
            let w = wobj["windowSize"]["x"].as_f64().unwrap_or(1280.0) as f32;
            let h = wobj["windowSize"]["y"].as_f64().unwrap_or(720.0) as f32;
            let hwnd = wobj["hwnd"]
                .as_str()
                .map(str::to_string)
                .or_else(|| wobj["hwnd"].as_u64().map(|n| n.to_string()))
                .unwrap_or_else(|| format!("win_{i}"));
            let exe_short = exe.rsplit(['\\', '/']).next().unwrap_or(exe).trim();
            let label = if exe_short.is_empty() {
                title.to_string()
            } else {
                format!("[{exe_short}] {title}")
            };
            cat.windows.push(SourceCandidate {
                kind: LayerKind::Window,
                key: format!("win_{hwnd}"),
                label,
                source_width: if w > 32.0 { w } else { 1280.0 },
                source_height: if h > 32.0 { h } else { 720.0 },
                payload: wobj.clone(),
            });
        }
    }

    if let Some(cameras) = raw.get("cameras").and_then(Value::as_array) {
        for (i, cam) in cameras.iter().enumerate() {
            let name = cam["name"].as_str().unwrap_or("Camera").trim();
            let id = cam["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("cam_{i}"), str::to_string);
            cat.cameras.push(SourceCandidate {
                kind: LayerKind::Camera,
                key: format!("cam_{id}"),
                label: name.to_string(),
                source_width: 1280.0,
                source_height: 720.0,
                payload: cam.clone(),
            });
        }
    }

    if let Some(mics) = raw.get("microphones").and_then(Value::as_array) {
        for (i, m) in mics.iter().enumerate() {
            let name = m["name"].as_str().unwrap_or("Microphone").trim();
            let id = m["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("mic_{i}"), str::to_string);
            if id == DEFAULT_AUDIO_DEVICE_ID {
                continue;
            }
            cat.mics.push(AudioCandidate {
                kind: AudioChannelKind::Mic,
                id,
                label: name.to_string(),
                payload: m.clone(),
            });
        }
    }
    if !cat.mics.is_empty() || !cat.default_mic_id.is_empty() {
        cat.mics.insert(
            0,
            AudioCandidate {
                kind: AudioChannelKind::Mic,
                id: DEFAULT_AUDIO_DEVICE_ID.to_string(),
                label: "Default".to_string(),
                payload: default_audio_device_payload("Default"),
            },
        );
    }

    if let Some(speakers) = raw.get("speakers").and_then(Value::as_array) {
        for (i, s) in speakers.iter().enumerate() {
            let name = s["name"].as_str().unwrap_or("Speakers").trim();
            let id = s["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("spk_{i}"), str::to_string);
            if id == DEFAULT_AUDIO_DEVICE_ID {
                continue;
            }
            cat.speakers.push(AudioCandidate {
                kind: AudioChannelKind::Speaker,
                id,
                label: name.to_string(),
                payload: s.clone(),
            });
        }
    }
    if !cat.speakers.is_empty() || !cat.default_speaker_id.is_empty() {
        cat.speakers.insert(
            0,
            AudioCandidate {
                kind: AudioChannelKind::Speaker,
                id: DEFAULT_AUDIO_DEVICE_ID.to_string(),
                label: "Default".to_string(),
                payload: default_audio_device_payload("Default"),
            },
        );
    }

    if let Some(apps) = raw.get("appAudios").and_then(Value::as_array) {
        for (i, a) in apps.iter().enumerate() {
            let exe_name = normalize_exe_name(
                a["exeName"]
                    .as_str()
                    .or_else(|| a["exe"].as_str())
                    .unwrap_or(""),
            );
            let title = a["windowTitle"]
                .as_str()
                .or_else(|| a["name"].as_str())
                .unwrap_or("")
                .trim();
            let display = if !title.is_empty() {
                title
            } else if !exe_name.is_empty() {
                exe_name.as_str()
            } else {
                continue;
            };
            let label = if !exe_name.is_empty()
                && !display
                    .to_ascii_lowercase()
                    .contains(&exe_name.to_ascii_lowercase())
            {
                format!("{display} ({exe_name})")
            } else {
                display.to_string()
            };
            let pid = parse_json_u64(&a["pid"]);
            let id = a["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| (pid > 0).then(|| pid.to_string()))
                .or_else(|| {
                    (!exe_name.is_empty()).then(|| format!("app:{}", exe_name.to_ascii_lowercase()))
                })
                .unwrap_or_else(|| format!("app_aud_{i}"));
            cat.app_audios.push(AudioCandidate {
                kind: AudioChannelKind::App,
                id,
                label,
                payload: a.clone(),
            });
        }
    }

    cat.app_audio_supported = raw
        .get("appAudioSupported")
        .and_then(Value::as_bool)
        .unwrap_or(!cat.app_audios.is_empty());

    if let Some(encs) = raw.get("videoEncoders").and_then(Value::as_array) {
        for e in encs {
            let name = e["name"].as_str().unwrap_or("").trim();
            let codec = e["codec"].as_str().unwrap_or("h264").trim();
            let hw = e["hardware"].as_bool().unwrap_or(false);
            if !name.is_empty() {
                cat.encoders.push(EncoderCandidate {
                    label: format!(
                        "{} ({}, {})",
                        name,
                        codec.to_uppercase(),
                        if hw { "Hardware" } else { "Software" }
                    ),
                    codec: codec.to_string(),
                });
            }
        }
    }

    cat
}

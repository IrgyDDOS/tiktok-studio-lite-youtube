use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioChannelKind {
    Mic,
    Speaker,
    App,
}

impl AudioChannelKind {
    pub fn bridge_key(self) -> &'static str {
        match self {
            Self::Mic => "mic",
            Self::Speaker => "speaker",
            Self::App => "app",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mic => "Microphone",
            Self::Speaker => "Desktop Audio",
            Self::App => "App Audio",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppAudioTarget {
    #[serde(default)]
    pub pid: u64,
    #[serde(default, rename = "exeName")]
    pub exe_name: String,
    #[serde(default, rename = "windowTitle")]
    pub window_title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AudioMixerLayout {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioFilterClipboard {
    pub ans_option: i32,
    pub agc_option: i32,
    pub aec_option: i32,
    pub mono: bool,
    pub sync_offset_ms: u32,
    pub balance: f32,
    pub monitor_type: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObsAudioChannel {
    pub id: String,
    pub name: String,
    pub kind: AudioChannelKind,
    pub device_id: String,
    pub device_payload: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<AppAudioTarget>,
    pub volume: f32, // 0.0 .. 2.0 (1.0 = 0.0 dB / 100%)
    pub muted: bool,
    pub sync_offset_ms: u32,
    pub mono: bool,
    pub ans_option: i32, // 0=Off, 1=Low, 2=Med, 3=High, 5=Auto
    pub agc_option: i32, // 0=Auto, 1=Off, 2=On
    #[serde(default)]
    pub aec_option: i32, // 0=Off, 1=On, 2=Auto
    #[serde(default)]
    pub balance: f32, // -1.0 (Left) .. 0.0 (Center) .. +1.0 (Right)
    #[serde(default = "default_audio_monitor_type")]
    pub monitor_type: i32, // 1=Monitor Off (Stream Only), 2=Monitor Only, 3=Monitor and Output
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl Default for ObsAudioChannel {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: AudioChannelKind::Mic,
            device_id: DEFAULT_AUDIO_DEVICE_ID.into(),
            device_payload: default_audio_device_payload("Default"),
            target: None,
            volume: 1.0,
            muted: false,
            sync_offset_ms: 0,
            mono: false,
            ans_option: 0,
            agc_option: 1,
            aec_option: 0,
            balance: 0.0,
            monitor_type: 1,
            locked: false,
            hidden: false,
        }
    }
}

impl ObsAudioChannel {
    pub fn copy_filters(&self) -> AudioFilterClipboard {
        AudioFilterClipboard {
            ans_option: self.ans_option,
            agc_option: self.agc_option,
            aec_option: self.aec_option,
            mono: self.mono,
            sync_offset_ms: self.sync_offset_ms,
            balance: self.balance,
            monitor_type: self.monitor_type,
        }
    }

    pub fn paste_filters(&mut self, clip: &AudioFilterClipboard) {
        self.ans_option = clip.ans_option;
        self.agc_option = clip.agc_option;
        self.aec_option = clip.aec_option;
        self.mono = clip.mono;
        self.sync_offset_ms = clip.sync_offset_ms;
        self.balance = clip.balance.clamp(-1.0, 1.0);
        self.monitor_type = clip.monitor_type.clamp(1, 3);
    }
    pub fn effective_app_target(&self) -> Option<AppAudioTarget> {
        if self.kind != AudioChannelKind::App {
            return None;
        }
        if let Some(target) = &self.target {
            return Some(target.clone());
        }
        let target =
            app_target_from_audio_payload(&self.device_payload, &self.device_id, &self.name);
        if target.exe_name.is_empty() && target.pid == 0 && target.window_title.is_empty() {
            None
        } else {
            Some(target)
        }
    }

    pub fn to_bridge_json(&self) -> Value {
        let mut dev = self.device_payload.clone();
        if !dev.is_object() {
            dev = json!({});
        }
        if let Some(obj) = dev.as_object_mut() {
            if self.device_id == DEFAULT_AUDIO_DEVICE_ID {
                obj.insert("id".into(), Value::String(DEFAULT_AUDIO_DEVICE_ID.into()));
                if obj
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .is_empty()
                {
                    obj.insert("name".into(), Value::String("Default".into()));
                }
            } else if !self.device_id.is_empty()
                && obj
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .is_empty()
            {
                obj.insert("id".into(), Value::String(self.device_id.clone()));
            }
        }
        let mut out = json!({
            "id": self.id,
            "name": self.name,
            "kind": self.kind.bridge_key(),
            "device": dev,
            "volume": self.volume,
            "muted": self.muted,
            "syncOffsetMs": self.sync_offset_ms,
            "mono": self.mono,
            "ansOption": self.ans_option,
            "agcOption": self.agc_option,
            "aecOption": self.aec_option,
            "balance": self.balance,
            "monitorType": self.monitor_type,
        });
        if self.kind == AudioChannelKind::App
            && let Some(target) = self.effective_app_target()
            && let Some(obj) = out.as_object_mut()
        {
            obj.insert(
                "target".into(),
                json!({
                    "pid": target.pid,
                    "exeName": target.exe_name,
                    "windowTitle": target.window_title,
                }),
            );
        }
        out
    }
}

/// Default audio channels created on fresh install so both system output and mic input
/// automatically follow the active Windows default devices without manual setup.
pub fn default_initial_audio_channels() -> Vec<ObsAudioChannel> {
    vec![
        ObsAudioChannel {
            id: "aud_spk_default".into(),
            name: "Desktop Audio".into(),
            kind: AudioChannelKind::Speaker,
            device_id: DEFAULT_AUDIO_DEVICE_ID.into(),
            device_payload: default_audio_device_payload("Default"),
            ans_option: 0,
            agc_option: 1,
            ..ObsAudioChannel::default()
        },
        ObsAudioChannel {
            id: "aud_mic_default".into(),
            name: "Mic/Aux".into(),
            kind: AudioChannelKind::Mic,
            device_id: DEFAULT_AUDIO_DEVICE_ID.into(),
            device_payload: default_audio_device_payload("Default"),
            ans_option: 0,
            agc_option: 1,
            ..ObsAudioChannel::default()
        },
    ]
}

/// Maps a normalized linear peak (0.0 .. 1.0) into OBS dB meter space (-60.0 .. 0.0 dB).
pub fn linear_peak_to_db(peak: f32) -> f32 {
    if !peak.is_finite() || peak <= 0.001 {
        return -60.0;
    }
    (20.0 * peak.clamp(0.001, 1.0).log10()).clamp(-60.0, 0.0)
}

/// Maps a dB value (-60.0 .. 0.0) to a linear OBS meter fill fraction (0.0 .. 1.0).
pub fn db_to_meter_fraction(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    ((db.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Fader value from a pointer x position: 0.0 ..= 2.0 gain, snapped to whole percent.
pub fn fader_value_from_x(x: f32, track_min: f32, track_max: f32) -> f32 {
    let span = (track_max - track_min).max(1.0);
    let t = ((x - track_min) / span).clamp(0.0, 1.0);
    (t * 200.0).round() / 100.0
}

#[cfg(test)]
pub fn fader_step(volume: f32, notches: i32) -> f32 {
    let pct = (volume * 100.0).round() as i32 + notches * 5;
    (pct.clamp(0, 200) as f32) / 100.0
}

pub fn linear_gain_to_db_label(volume: f32, muted: bool) -> String {
    if muted || volume <= 0.0001 {
        "-inf dB".to_string()
    } else {
        let db = 20.0 * volume.log10();
        format!("{db:+.1} dB")
    }
}

pub fn default_audio_device_payload(name: &str) -> Value {
    json!({
        "id": DEFAULT_AUDIO_DEVICE_ID,
        "name": name,
    })
}

pub fn normalize_exe_name(raw: &str) -> String {
    raw.trim()
        .rsplit(['\\', '/'])
        .find(|seg| !seg.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn app_target_from_source_payload(
    payload: &Value,
    fallback_title: &str,
) -> Option<AppAudioTarget> {
    let pid = parse_json_u64(&payload["pid"]).max(parse_json_u64(&payload["processId"]));
    let raw_exe = payload["executeName"]
        .as_str()
        .or_else(|| payload["exeName"].as_str())
        .or_else(|| payload["exe"].as_str())
        .unwrap_or("");
    let exe_name = normalize_exe_name(raw_exe);
    let window_title = payload["titleName"]
        .as_str()
        .or_else(|| payload["windowTitle"].as_str())
        .or_else(|| payload["title"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_title.trim())
        .to_string();
    if exe_name.is_empty() && pid == 0 {
        return None;
    }
    Some(AppAudioTarget {
        pid,
        exe_name,
        window_title,
    })
}

pub fn app_target_from_audio_payload(payload: &Value, id: &str, label: &str) -> AppAudioTarget {
    let mut pid = parse_json_u64(&payload["pid"]).max(parse_json_u64(&payload["processId"]));
    if pid == 0 {
        pid = id.trim().parse::<u64>().unwrap_or(0);
    }
    let raw_exe = payload["exeName"]
        .as_str()
        .or_else(|| payload["exe"].as_str())
        .or_else(|| payload["executeName"].as_str())
        .unwrap_or("");
    let exe_name = normalize_exe_name(raw_exe);
    let window_title = payload["windowTitle"]
        .as_str()
        .or_else(|| payload["titleName"].as_str())
        .or_else(|| payload["name"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| label.trim())
        .to_string();
    AppAudioTarget {
        pid,
        exe_name,
        window_title,
    }
}

/// One-time migration: moves the auto-created Desktop Audio channel (`aud_spk_*`)
/// onto the system default output device while leaving user-added channels untouched.
pub fn migrate_audio_defaults(profile: &mut ObsProfile) -> bool {
    if profile.audio_default_migrated {
        return false;
    }
    profile.audio_default_migrated = true;
    for ch in &mut profile.audio_channels {
        if ch.kind == AudioChannelKind::Speaker && ch.id.starts_with("aud_spk_") {
            ch.device_id = DEFAULT_AUDIO_DEVICE_ID.to_string();
            ch.device_payload = default_audio_device_payload("Default");
        }
    }
    true
}

pub fn resolve_audio_channel_device_label(
    ch: &ObsAudioChannel,
    catalog: &HardwareCatalog,
) -> String {
    match ch.kind {
        AudioChannelKind::Mic => {
            if ch.device_id == DEFAULT_AUDIO_DEVICE_ID {
                if !catalog.default_mic_id.is_empty()
                    && let Some(dev) = catalog
                        .mics
                        .iter()
                        .find(|m| m.id != DEFAULT_AUDIO_DEVICE_ID && m.id == catalog.default_mic_id)
                {
                    return dev.label.clone();
                }
                return "Default".to_string();
            }
            if let Some(dev) = catalog.mics.iter().find(|m| m.id == ch.device_id) {
                return dev.label.clone();
            }
        }
        AudioChannelKind::Speaker => {
            if ch.device_id == DEFAULT_AUDIO_DEVICE_ID {
                if !catalog.default_speaker_id.is_empty()
                    && let Some(dev) = catalog.speakers.iter().find(|s| {
                        s.id != DEFAULT_AUDIO_DEVICE_ID && s.id == catalog.default_speaker_id
                    })
                {
                    return dev.label.clone();
                }
                return "Default".to_string();
            }
            if let Some(dev) = catalog.speakers.iter().find(|s| s.id == ch.device_id) {
                return dev.label.clone();
            }
        }
        AudioChannelKind::App => {
            if let Some(dev) = catalog.app_audios.iter().find(|a| a.id == ch.device_id) {
                return dev.label.clone();
            }
            if let Some(target) = ch.effective_app_target() {
                if !target.exe_name.is_empty()
                    && let Some(dev) = catalog.app_audios.iter().find(|a| {
                        let cand_target =
                            app_target_from_audio_payload(&a.payload, &a.id, &a.label);
                        !cand_target.exe_name.is_empty()
                            && cand_target.exe_name.eq_ignore_ascii_case(&target.exe_name)
                    })
                {
                    return dev.label.clone();
                }
                if !target.exe_name.is_empty() {
                    return target.exe_name;
                }
                if !target.window_title.is_empty() {
                    return target.window_title;
                }
            }
        }
    }

    ch.device_payload["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| ch.device_id.clone(), str::to_string)
}

impl HardwareCatalog {
    pub fn source_audio_channel(
        &self,
        layer: &ObsLayer,
        existing_channels: &[ObsAudioChannel],
        capture_audio: bool,
        new_channel_id: impl FnOnce() -> String,
    ) -> Option<ObsAudioChannel> {
        if !capture_audio
            || !self.app_audio_supported
            || !matches!(layer.kind, LayerKind::Game | LayerKind::Window)
        {
            return None;
        }
        let target = app_target_from_source_payload(&layer.payload, &layer.name)?;
        let already_exists = existing_channels.iter().any(|ch| {
            if ch.kind != AudioChannelKind::App {
                return false;
            }
            let Some(existing) = ch.effective_app_target() else {
                return false;
            };
            if !target.exe_name.is_empty() && !existing.exe_name.is_empty() {
                existing.exe_name.eq_ignore_ascii_case(&target.exe_name)
            } else {
                target.pid != 0 && existing.pid == target.pid
            }
        });
        if already_exists {
            return None;
        }

        let base_name = layer_display_name(&layer.name);
        let channel_name = if base_name.is_empty() {
            if !target.exe_name.is_empty() {
                format!("{} Audio", target.exe_name)
            } else {
                "App Audio".to_string()
            }
        } else {
            format!("{base_name} Audio")
        };
        let device_id = if !target.exe_name.is_empty() {
            format!("app:{}", target.exe_name.to_ascii_lowercase())
        } else {
            target.pid.to_string()
        };
        let dev_name = if !target.window_title.is_empty() {
            target.window_title.clone()
        } else {
            target.exe_name.clone()
        };
        let device_payload = json!({
            "id": if target.pid > 0 { target.pid.to_string() } else { device_id.clone() },
            "name": dev_name,
            "exe": target.exe_name,
            "pid": target.pid,
            "exeName": target.exe_name,
            "windowTitle": target.window_title,
        });

        Some(ObsAudioChannel {
            id: new_channel_id(),
            name: channel_name,
            kind: AudioChannelKind::App,
            device_id,
            device_payload,
            target: Some(target),
            ..ObsAudioChannel::default()
        })
    }
}

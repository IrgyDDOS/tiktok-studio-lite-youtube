use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;

pub const MAX_LIVE_FEED_ITEMS: usize = 300;
const MAX_LIKED_USER_CACHE: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveFeedKind {
    Chat,
    HostChat,
    Gift,
    Follow,
    Share,
    Like,
    Join,
    Subscribe,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LiveFeedFilter {
    #[default]
    All,
    Chat,
    Gifts,
    Activity,
}

impl LiveFeedFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Chat, Self::Gifts, Self::Activity];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Chat => "Chat",
            Self::Gifts => "Gifts",
            Self::Activity => "Activity",
        }
    }

    pub fn matches(self, kind: LiveFeedKind) -> bool {
        match self {
            Self::All => true,
            Self::Chat => matches!(kind, LiveFeedKind::Chat | LiveFeedKind::HostChat),
            Self::Gifts => matches!(kind, LiveFeedKind::Gift),
            Self::Activity => matches!(
                kind,
                LiveFeedKind::Follow
                    | LiveFeedKind::Share
                    | LiveFeedKind::Like
                    | LiveFeedKind::Join
                    | LiveFeedKind::Subscribe
                    | LiveFeedKind::System
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveFeedSettings {
    #[serde(default)]
    pub filter: LiveFeedFilter,
    #[serde(default)]
    pub light_cards: bool,
    #[serde(default = "default_true")]
    pub auto_scroll: bool,
    #[serde(default = "default_true")]
    pub show_chat: bool,
    #[serde(default = "default_true")]
    pub show_gifts: bool,
    #[serde(default = "default_true")]
    pub show_follows_shares: bool,
    #[serde(default = "default_true")]
    pub show_likes: bool,
    #[serde(default = "default_true")]
    pub show_joins: bool,
    #[serde(default = "default_true")]
    pub sound_enabled: bool,
    #[serde(default = "default_true")]
    pub sound_follow: bool,
    #[serde(default = "default_true")]
    pub sound_gift: bool,
    #[serde(default = "default_true")]
    pub sound_share: bool,
    #[serde(default)]
    pub custom_sound_follow: String,
    #[serde(default)]
    pub custom_sound_gift: String,
    #[serde(default)]
    pub custom_sound_share: String,
    #[serde(default)]
    pub popout_transparent: bool,
    #[serde(default = "default_popout_opacity_pct")]
    pub popout_opacity_pct: u8,
    #[serde(default)]
    pub popout_clear_bg: bool,
    #[serde(default)]
    pub alert_custom_css: String,
    #[serde(default)]
    pub alert_bg_image_path: String,
    #[serde(default)]
    pub alert_use_custom_bg_color: bool,
    #[serde(default = "default_alert_bg_rgba")]
    pub alert_bg_rgba: [u8; 4],
}

fn default_popout_opacity_pct() -> u8 {
    75
}

fn default_alert_bg_rgba() -> [u8; 4] {
    [20, 24, 33, 244]
}

impl Default for LiveFeedSettings {
    fn default() -> Self {
        Self {
            filter: LiveFeedFilter::All,
            light_cards: false,
            auto_scroll: true,
            show_chat: true,
            show_gifts: true,
            show_follows_shares: true,
            show_likes: true,
            show_joins: true,
            sound_enabled: true,
            sound_follow: true,
            sound_gift: true,
            sound_share: true,
            custom_sound_follow: String::new(),
            custom_sound_gift: String::new(),
            custom_sound_share: String::new(),
            popout_transparent: false,
            popout_opacity_pct: default_popout_opacity_pct(),
            popout_clear_bg: false,
            alert_custom_css: String::new(),
            alert_bg_image_path: String::new(),
            alert_use_custom_bg_color: false,
            alert_bg_rgba: default_alert_bg_rgba(),
        }
    }
}

impl LiveFeedSettings {
    pub fn sound_enabled_for(&self, kind: LiveFeedKind) -> bool {
        if !self.sound_enabled {
            return false;
        }
        match kind {
            LiveFeedKind::Follow => self.sound_follow,
            LiveFeedKind::Gift => self.sound_gift,
            LiveFeedKind::Share => self.sound_share,
            _ => false,
        }
    }

    pub fn custom_sound_for(&self, kind: LiveFeedKind) -> &str {
        match kind {
            LiveFeedKind::Follow => self.custom_sound_follow.trim(),
            LiveFeedKind::Gift => self.custom_sound_gift.trim(),
            LiveFeedKind::Share => self.custom_sound_share.trim(),
            _ => "",
        }
    }

    pub fn matches(&self, kind: LiveFeedKind) -> bool {
        if !self.filter.matches(kind) {
            return false;
        }
        match kind {
            LiveFeedKind::Chat | LiveFeedKind::HostChat => self.show_chat,
            LiveFeedKind::Gift => self.show_gifts,
            LiveFeedKind::Follow | LiveFeedKind::Share | LiveFeedKind::Subscribe => {
                self.show_follows_shares
            }
            LiveFeedKind::Like => self.show_likes,
            LiveFeedKind::Join => self.show_joins,
            LiveFeedKind::System => true,
        }
    }

    pub fn is_filtered(&self) -> bool {
        self.filter != LiveFeedFilter::All
            || !self.show_chat
            || !self.show_gifts
            || !self.show_follows_shares
            || !self.show_likes
            || !self.show_joins
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveFeedItem {
    pub id: String,
    pub kind: LiveFeedKind,
    pub user_id: String,
    pub username: String,
    pub display_id: String,
    pub text: String,
    pub gift_id: String,
    pub gift_name: String,
    pub group_id: String,
    pub count: u64,
    pub diamonds: u64,
    pub repeat_end: bool,
    pub avatar_url: String,
    pub avatar_fallback_urls: Vec<String>,
    pub is_follower: bool,
    pub badge_level: u32,
    pub fan_tier: String,
}

#[derive(Debug, Clone, Default)]
pub struct LiveFeedState {
    pub items: VecDeque<LiveFeedItem>,
    liked_users: VecDeque<String>,
    pub viewer_count: u64,
    pub total_likes: u64,
    pub total_diamonds: u64,
    pub follow_count: u64,
    pub share_count: u64,
    pub connected: bool,
    pub transport: String,
    pub unread_while_scrolled: usize,
    next_seq: u64,
}

impl LiveFeedState {
    fn gen_id(&mut self, prefix: &str) -> String {
        self.next_seq = self.next_seq.saturating_add(1);
        format!("{prefix}_{}", self.next_seq)
    }
    pub fn reset_for_new_room(&mut self) {
        self.items.clear();
        self.liked_users.clear();
        self.viewer_count = 0;
        self.total_likes = 0;
        self.total_diamonds = 0;
        self.follow_count = 0;
        self.share_count = 0;
        self.connected = false;
        self.transport.clear();
        self.unread_while_scrolled = 0;
    }

    pub fn clear_messages(&mut self) {
        self.items.clear();
        self.liked_users.clear();
        self.unread_while_scrolled = 0;
    }

    fn push_bounded(&mut self, item: LiveFeedItem) {
        if self.items.len() >= MAX_LIVE_FEED_ITEMS {
            self.items.pop_front();
        }
        self.items.push_back(item);
    }

    pub fn push_host_chat(&mut self, nickname: &str, avatar_url: &str, content: &str) {
        let text = content.trim();
        if text.is_empty() {
            return;
        }
        let user = if nickname.trim().is_empty() {
            "Host"
        } else {
            nickname.trim()
        };
        let id = self.gen_id("host_chat");
        self.push_bounded(LiveFeedItem {
            id,
            kind: LiveFeedKind::HostChat,
            user_id: String::new(),
            username: user.to_string(),
            display_id: String::new(),
            text: text.to_string(),
            gift_id: String::new(),
            gift_name: String::new(),
            group_id: String::new(),
            count: 1,
            diamonds: 0,
            repeat_end: true,
            avatar_url: avatar_url.trim().to_string(),
            avatar_fallback_urls: Vec::new(),
            is_follower: false,
            badge_level: 0,
            fan_tier: String::new(),
        });
    }

    pub fn ingest_im_events(&mut self, data: &Value, host_uid: &str) -> usize {
        if let Some(v) = data["viewerCount"].as_u64() {
            self.viewer_count = v;
        }
        if let Some(l) = data["totalLikes"].as_u64()
            && l >= self.total_likes
        {
            self.total_likes = l;
        }
        if let Some(t) = data["transport"].as_str()
            && !t.is_empty()
        {
            self.transport = t.to_string();
            self.connected = true;
        }

        let Some(events) = data["events"].as_array() else {
            return 0;
        };
        let mut added = 0usize;

        for ev in events {
            let kind_str = ev["kind"].as_str().unwrap_or("");
            let msg_id = ev["msgId"].as_str().unwrap_or("").to_string();
            let user_id = ev["userId"].as_str().unwrap_or("").to_string();
            let username = ev["username"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Viewer")
                .trim()
                .to_string();
            let display_id = ev["displayId"].as_str().unwrap_or("").trim().to_string();
            let text = ev["text"].as_str().unwrap_or("").trim().to_string();
            let avatar_url = ev["avatarUrl"].as_str().unwrap_or("").trim().to_string();
            let avatar_fallback_urls: Vec<String> = ev["avatarUrls"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && *s != avatar_url.as_str())
                        .take(5)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let is_follower = ev["isFollower"].as_bool().unwrap_or(false);
            let badge_level = ev["badgeLevel"].as_u64().unwrap_or(0).min(999) as u32;
            let fan_tier = ev["fanTier"].as_str().unwrap_or("").trim().to_string();

            match kind_str {
                "chat" => {
                    if text.is_empty() {
                        continue;
                    }
                    // Host's own replies are already shown optimistically on send
                    if !host_uid.is_empty() && user_id == host_uid {
                        continue;
                    }
                    let id = if msg_id.is_empty() {
                        self.gen_id("chat")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::Chat,
                        user_id,
                        username,
                        display_id,
                        text,
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count: 1,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url,
                        avatar_fallback_urls,
                        is_follower,
                        badge_level,
                        fan_tier,
                    });
                    added += 1;
                }
                "gift" => {
                    let gift_id = ev["giftId"].as_str().unwrap_or("").to_string();
                    let gift_name = ev["giftName"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Gift")
                        .trim()
                        .to_string();
                    let group_id = ev["groupId"].as_str().unwrap_or("").to_string();
                    let count = ev["count"].as_u64().unwrap_or(1).max(1);
                    let diamonds = ev["diamonds"].as_u64().unwrap_or(0);
                    let repeat_end = ev["repeatEnd"].as_bool().unwrap_or(false);
                    let is_combo = ev["isCombo"].as_bool().unwrap_or(false);

                    // Merge live combo streak in-place when same sender + gift + group is still active
                    let merged = if is_combo {
                        self.items
                            .iter_mut()
                            .rev()
                            .take(40)
                            .find(|it| {
                                it.kind == LiveFeedKind::Gift
                                    && !it.repeat_end
                                    && it.user_id == user_id
                                    && it.gift_id == gift_id
                                    && (group_id.is_empty() || it.group_id == group_id)
                            })
                            .map(|existing| {
                                let delta_diamonds = diamonds.saturating_sub(existing.diamonds);
                                self.total_diamonds =
                                    self.total_diamonds.saturating_add(delta_diamonds);
                                existing.count = existing.count.max(count);
                                existing.diamonds = existing.diamonds.max(diamonds);
                                existing.repeat_end = repeat_end;
                                if existing.avatar_url.is_empty() && !avatar_url.is_empty() {
                                    existing.avatar_url = avatar_url.clone();
                                    existing.avatar_fallback_urls = avatar_fallback_urls.clone();
                                }
                            })
                            .is_some()
                    } else {
                        false
                    };

                    if !merged {
                        self.total_diamonds = self.total_diamonds.saturating_add(diamonds);
                        let id = if msg_id.is_empty() {
                            self.gen_id("gift")
                        } else {
                            msg_id
                        };
                        self.push_bounded(LiveFeedItem {
                            id,
                            kind: LiveFeedKind::Gift,
                            user_id,
                            username,
                            display_id,
                            text: format!("sent {gift_name}"),
                            gift_id,
                            gift_name,
                            group_id,
                            count,
                            diamonds,
                            repeat_end: repeat_end || !is_combo,
                            avatar_url,
                            avatar_fallback_urls,
                            is_follower,
                            badge_level,
                            fan_tier,
                        });
                        added += 1;
                    }
                }
                "follow" => {
                    self.follow_count = self.follow_count.saturating_add(1);
                    let id = if msg_id.is_empty() {
                        self.gen_id("follow")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::Follow,
                        user_id,
                        username,
                        display_id,
                        text: "followed you".into(),
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count: 1,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url,
                        avatar_fallback_urls,
                        is_follower: true,
                        badge_level,
                        fan_tier,
                    });
                    added += 1;
                }
                "share" => {
                    self.share_count = self.share_count.saturating_add(1);
                    let id = if msg_id.is_empty() {
                        self.gen_id("share")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::Share,
                        user_id,
                        username,
                        display_id,
                        text: "shared the LIVE".into(),
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count: 1,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url,
                        avatar_fallback_urls,
                        is_follower,
                        badge_level,
                        fan_tier,
                    });
                    added += 1;
                }
                "like" => {
                    let count = ev["count"].as_u64().unwrap_or(1).max(1);
                    if let Some(tot) = ev["totalLikes"].as_u64()
                        && tot >= self.total_likes
                    {
                        self.total_likes = tot;
                    }
                    // Match OG 8504.a255e9e0.js: show each liker once per 300-user window
                    let like_key = if !user_id.is_empty() {
                        user_id.clone()
                    } else {
                        username.clone()
                    };
                    if self.liked_users.iter().any(|u| u == &like_key) {
                        continue;
                    }
                    if self.liked_users.len() >= MAX_LIKED_USER_CACHE {
                        self.liked_users.pop_front();
                    }
                    self.liked_users.push_back(like_key);
                    let id = if msg_id.is_empty() {
                        self.gen_id("like")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::Like,
                        user_id,
                        username,
                        display_id,
                        text: "liked the LIVE".into(),
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url,
                        avatar_fallback_urls,
                        is_follower,
                        badge_level,
                        fan_tier,
                    });
                    added += 1;
                }
                "join" => {
                    let count = ev["count"].as_u64().unwrap_or(0);
                    let id = if msg_id.is_empty() {
                        self.gen_id("join")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::Join,
                        user_id,
                        username,
                        display_id,
                        text: "joined".into(),
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url,
                        avatar_fallback_urls,
                        is_follower,
                        badge_level,
                        fan_tier,
                    });
                    added += 1;
                }
                "subscribe" => {
                    let months = ev["count"].as_u64().unwrap_or(1).max(1);
                    let txt = if text.is_empty() {
                        if months > 1 {
                            format!("subscribed ({months} months)")
                        } else {
                            "subscribed".into()
                        }
                    } else {
                        text
                    };
                    let id = if msg_id.is_empty() {
                        self.gen_id("sub")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::Subscribe,
                        user_id,
                        username,
                        display_id,
                        text: txt,
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count: months,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url,
                        avatar_fallback_urls,
                        is_follower: true,
                        badge_level,
                        fan_tier,
                    });
                    added += 1;
                }
                "system" => {
                    if text.is_empty() {
                        continue;
                    }
                    let id = if msg_id.is_empty() {
                        self.gen_id("sys")
                    } else {
                        msg_id
                    };
                    self.push_bounded(LiveFeedItem {
                        id,
                        kind: LiveFeedKind::System,
                        user_id: String::new(),
                        username: "TikTok LIVE".into(),
                        display_id: String::new(),
                        text,
                        gift_id: String::new(),
                        gift_name: String::new(),
                        group_id: String::new(),
                        count: 0,
                        diamonds: 0,
                        repeat_end: true,
                        avatar_url: String::new(),
                        avatar_fallback_urls: Vec::new(),
                        is_follower: false,
                        badge_level: 0,
                        fan_tier: String::new(),
                    });
                    added += 1;
                }
                _ => {}
            }
        }
        added
    }

    pub fn populate_demo_preview(&mut self) {
        self.reset_for_new_room();
        self.connected = true;
        self.transport = "ws".into();
        self.viewer_count = 148;
        self.total_likes = 2450;
        let sample = json!({
            "transport": "ws",
            "viewerCount": 148,
            "totalLikes": 2450,
            "events": [
                { "kind": "share", "msgId": "d5", "userId": "14", "username": "Budi", "text": "shared the LIVE", "badgeLevel": 8 },
                { "kind": "subscribe", "msgId": "d7", "userId": "16", "username": "Tia", "count": 3, "text": "subscribed (3 months)", "fanTier": "III", "isFollower": true },
                { "kind": "join", "msgId": "d1", "userId": "11", "username": "Raka", "text": "joined" },
                { "kind": "chat", "msgId": "d3", "userId": "11", "username": "Raka", "text": "Gas mabar Minecraft bang, lancar banget streamnya!", "badgeLevel": 21 },
                { "kind": "follow", "msgId": "d2", "userId": "12", "username": "Dika", "text": "followed the host", "badgeLevel": 21, "fanTier": "IV", "isFollower": true },
                { "kind": "like", "msgId": "d6", "userId": "15", "username": "Sari", "count": 30, "totalLikes": 2480 },
                { "kind": "gift", "msgId": "d4", "userId": "13", "username": "Nadia", "giftId": "5655", "giftName": "Rose", "count": 15, "diamonds": 15, "isCombo": true, "repeatEnd": true, "groupId": "g1", "badgeLevel": 15 }
            ]
        });
        let _ = self.ingest_im_events(&sample, "");
        self.push_host_chat("hayyzeed", "", "Makasih gift & follow-nya guys!");
    }
}

pub fn detect_alert_sound_kind(
    im_data: &Value,
    settings: &LiveFeedSettings,
) -> Option<LiveFeedKind> {
    if !settings.sound_enabled {
        return None;
    }
    let events = im_data.get("events").and_then(Value::as_array)?;
    let mut found_follow = false;
    let mut found_share = false;
    for ev in events {
        match ev.get("kind").and_then(Value::as_str).unwrap_or("") {
            "gift" if settings.sound_enabled_for(LiveFeedKind::Gift) => {
                return Some(LiveFeedKind::Gift);
            }
            "follow" if settings.sound_enabled_for(LiveFeedKind::Follow) => found_follow = true,
            "share" if settings.sound_enabled_for(LiveFeedKind::Share) => found_share = true,
            _ => {}
        }
    }
    if found_follow {
        Some(LiveFeedKind::Follow)
    } else if found_share {
        Some(LiveFeedKind::Share)
    } else {
        None
    }
}

pub fn format_compact_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedCssPreset {
    TacticalDefault,
    MinimalClean,
    TikTokNeon,
    GlassOverlay,
}

impl FeedCssPreset {
    pub const ALL: [Self; 4] = [
        Self::TacticalDefault,
        Self::MinimalClean,
        Self::TikTokNeon,
        Self::GlassOverlay,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TacticalDefault => "Tactical HUD",
            Self::MinimalClean => "Minimal Clean",
            Self::TikTokNeon => "TikTok Neon",
            Self::GlassOverlay => "Glass Overlay",
        }
    }

    pub fn css_source(self) -> &'static str {
        match self {
            Self::TacticalDefault => "",
            Self::MinimalClean => {
                ":root {\n  --card-bg: rgba(18, 22, 30, 0.96);\n  --card-text: #f1f5f9;\n  --card-radius: 8px;\n  --border-width: 1.5px;\n  --inner-border: none;\n  --avatar-brackets: false;\n  --follow-color: #22c55e;\n  --gift-color: #f59e0b;\n  --share-color: #38bdf8;\n  --like-color: #fb7185;\n  --join-color: #64748b;\n  --chat-color: #334155;\n}"
            }
            Self::TikTokNeon => {
                ":root {\n  --card-bg: #0b0e16;\n  --card-text: #f8fafc;\n  --card-radius: 6px;\n  --border-width: 2.2px;\n  --inner-border: none;\n  --avatar-brackets: true;\n  --follow-color: #00f2ea;\n  --gift-color: #facc15;\n  --share-color: #38bdf8;\n  --like-color: #fe2c55;\n  --join-color: #2563eb;\n  --chat-color: #3b4254;\n}"
            }
            Self::GlassOverlay => {
                ":root {\n  --card-bg: rgba(14, 18, 26, 0.62);\n  --card-text: #f8fafc;\n  --card-radius: 10px;\n  --border-width: 1.4px;\n  --inner-border: none;\n  --avatar-brackets: false;\n  --follow-color: #34d399;\n  --gift-color: #fbbf24;\n  --share-color: #38bdf8;\n}"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedEventColors {
    pub ribbon_top: [u8; 3],
    pub ribbon_bot: [u8; 3],
    pub ribbon_tail: [u8; 3],
    pub frame_outer: [u8; 3],
    pub frame_corner_dark: [u8; 3],
    pub avatar_bg: [u8; 3],
    pub avatar_fg: [u8; 3],
}

impl FeedEventColors {
    pub fn from_accent(rgb: [u8; 3]) -> Self {
        let scale = |c: u8, f: f32| -> u8 { ((c as f32) * f).round().clamp(0.0, 255.0) as u8 };
        let tint = |c: u8, f: f32| -> u8 {
            ((c as f32) + (255.0 - c as f32) * f)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self {
            ribbon_top: [tint(rgb[0], 0.14), tint(rgb[1], 0.14), tint(rgb[2], 0.14)],
            ribbon_bot: [
                scale(rgb[0], 0.66),
                scale(rgb[1], 0.66),
                scale(rgb[2], 0.66),
            ],
            ribbon_tail: [
                scale(rgb[0], 0.46),
                scale(rgb[1], 0.46),
                scale(rgb[2], 0.46),
            ],
            frame_outer: rgb,
            frame_corner_dark: [
                scale(rgb[0], 0.58),
                scale(rgb[1], 0.58),
                scale(rgb[2], 0.58),
            ],
            avatar_bg: [
                scale(rgb[0], 0.22).max(14),
                scale(rgb[1], 0.22).max(16),
                scale(rgb[2], 0.22).max(22),
            ],
            avatar_fg: [tint(rgb[0], 0.72), tint(rgb[1], 0.72), tint(rgb[2], 0.72)],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledFeedTheme {
    pub card_bg: [u8; 4],
    pub card_text: [u8; 4],
    pub inner_border: Option<[u8; 4]>,
    pub corner_radius: u8,
    pub border_width: f32,
    pub font_size: f32,
    pub avatar_brackets: bool,
    pub corner_bars: bool,
    pub follow: FeedEventColors,
    pub gift: FeedEventColors,
    pub share: FeedEventColors,
    pub like: FeedEventColors,
    pub join: FeedEventColors,
    pub subscribe: FeedEventColors,
    pub host: FeedEventColors,
    pub chat: FeedEventColors,
    pub chat_follower: FeedEventColors,
}

impl CompiledFeedTheme {
    pub fn default_for(light_cards: bool) -> Self {
        let (card_bg, card_text, inner_border) = if light_cards {
            (
                [244, 246, 249, 255],
                [30, 36, 44, 255],
                Some([186, 158, 108, 255]),
            )
        } else {
            (
                [20, 24, 33, 255],
                [238, 242, 248, 255],
                Some([148, 124, 82, 255]),
            )
        };
        Self {
            card_bg,
            card_text,
            inner_border,
            corner_radius: 0,
            border_width: 2.8,
            font_size: 11.5,
            avatar_brackets: true,
            corner_bars: true,
            follow: FeedEventColors {
                ribbon_top: [146, 212, 34],
                ribbon_bot: [86, 138, 10],
                ribbon_tail: [62, 104, 8],
                frame_outer: [118, 178, 20],
                frame_corner_dark: [76, 122, 12],
                avatar_bg: [28, 48, 20],
                avatar_fg: [224, 252, 168],
            },
            gift: FeedEventColors {
                ribbon_top: [232, 162, 28],
                ribbon_bot: [168, 98, 10],
                ribbon_tail: [124, 70, 6],
                frame_outer: [198, 124, 16],
                frame_corner_dark: [138, 82, 10],
                avatar_bg: [54, 34, 14],
                avatar_fg: [254, 240, 138],
            },
            share: FeedEventColors {
                ribbon_top: [36, 174, 206],
                ribbon_bot: [18, 114, 142],
                ribbon_tail: [12, 82, 106],
                frame_outer: [26, 142, 174],
                frame_corner_dark: [16, 94, 120],
                avatar_bg: [16, 42, 56],
                avatar_fg: [186, 230, 253],
            },
            like: FeedEventColors {
                ribbon_top: [244, 72, 114],
                ribbon_bot: [180, 24, 66],
                ribbon_tail: [132, 16, 48],
                frame_outer: [218, 44, 88],
                frame_corner_dark: [148, 22, 58],
                avatar_bg: [56, 20, 34],
                avatar_fg: [255, 214, 224],
            },
            join: FeedEventColors {
                ribbon_top: [58, 146, 184],
                ribbon_bot: [30, 88, 122],
                ribbon_tail: [20, 62, 88],
                frame_outer: [46, 118, 154],
                frame_corner_dark: [26, 74, 102],
                avatar_bg: [18, 38, 52],
                avatar_fg: [186, 234, 252],
            },
            subscribe: FeedEventColors {
                ribbon_top: [148, 98, 250],
                ribbon_bot: [94, 44, 198],
                ribbon_tail: [66, 28, 148],
                frame_outer: [124, 68, 232],
                frame_corner_dark: [80, 38, 168],
                avatar_bg: [38, 22, 68],
                avatar_fg: [233, 213, 255],
            },
            host: FeedEventColors {
                ribbon_top: [254, 52, 92],
                ribbon_bot: [184, 22, 58],
                ribbon_tail: [134, 14, 42],
                frame_outer: [225, 34, 76],
                frame_corner_dark: [154, 18, 50],
                avatar_bg: [58, 18, 32],
                avatar_fg: [255, 228, 230],
            },
            chat: FeedEventColors {
                ribbon_top: [80, 84, 92],
                ribbon_bot: [44, 47, 54],
                ribbon_tail: [30, 33, 38],
                frame_outer: [64, 67, 74],
                frame_corner_dark: [44, 46, 52],
                avatar_bg: [42, 47, 58],
                avatar_fg: [226, 232, 240],
            },
            chat_follower: FeedEventColors {
                ribbon_top: [138, 198, 30],
                ribbon_bot: [88, 136, 10],
                ribbon_tail: [64, 102, 8],
                frame_outer: [112, 168, 18],
                frame_corner_dark: [76, 118, 12],
                avatar_bg: [30, 48, 22],
                avatar_fg: [217, 249, 157],
            },
        }
    }
}

fn strip_css_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

pub fn parse_css_color_rgba(raw: &str) -> Option<[u8; 4]> {
    let s = raw.trim().trim_end_matches("!important").trim();
    if s.eq_ignore_ascii_case("transparent") {
        return Some([0, 0, 0, 0]);
    }
    if let Some(hex) = s.strip_prefix('#') {
        let hex = hex.trim();
        return match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                Some([r, g, b, 255])
            }
            4 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                let a = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
                Some([r, g, b, a])
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some([r, g, b, 255])
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                Some([r, g, b, a])
            }
            _ => None,
        };
    }
    let low = s.to_ascii_lowercase();
    let inner = low
        .strip_prefix("rgba(")
        .or_else(|| low.strip_prefix("rgb("))
        .and_then(|rest| rest.strip_suffix(')'))?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    let parse_chan = |p: &str| -> Option<u8> {
        if let Some(pct) = p.strip_suffix('%') {
            let v: f32 = pct.trim().parse().ok()?;
            Some((v.clamp(0.0, 100.0) * 2.55).round() as u8)
        } else {
            let v: f32 = p.parse().ok()?;
            Some(v.round().clamp(0.0, 255.0) as u8)
        }
    };
    let r = parse_chan(parts[0])?;
    let g = parse_chan(parts[1])?;
    let b = parse_chan(parts[2])?;
    let a = if let Some(ap) = parts.get(3) {
        if let Some(pct) = ap.strip_suffix('%') {
            let v: f32 = pct.trim().parse().ok()?;
            (v.clamp(0.0, 100.0) * 2.55).round() as u8
        } else {
            let v: f32 = ap.parse().ok()?;
            if v <= 1.0 {
                (v.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                v.round().clamp(0.0, 255.0) as u8
            }
        }
    } else {
        255
    };
    Some([r, g, b, a])
}

fn parse_css_px(raw: &str) -> Option<f32> {
    let s = raw
        .trim()
        .trim_end_matches("!important")
        .trim()
        .trim_end_matches("px")
        .trim();
    s.parse::<f32>().ok()
}

fn parse_css_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "show" | "on" => Some(true),
        "false" | "0" | "no" | "none" | "hide" | "off" | "hidden" => Some(false),
        _ => None,
    }
}

fn apply_css_decl(theme: &mut CompiledFeedTheme, scope: &str, prop: &str, val: &str) {
    let key = prop.trim().to_ascii_lowercase();
    let val = val.trim();
    if key.is_empty() || val.is_empty() {
        return;
    }
    let set_accent = |dst: &mut FeedEventColors, v: &str| {
        if let Some(c) = parse_css_color_rgba(v) {
            *dst = FeedEventColors::from_accent([c[0], c[1], c[2]]);
        }
    };

    // Selector-scoped shorthand rules (.follow { border-color: #00f2ea; }, .card { border-radius: 8px; })
    let sc = scope.trim().to_ascii_lowercase();
    if sc.contains(".follow")
        && matches!(
            key.as_str(),
            "color" | "border-color" | "background" | "accent-color"
        )
    {
        set_accent(&mut theme.follow, val);
        set_accent(&mut theme.chat_follower, val);
        return;
    }
    if sc.contains(".gift")
        && matches!(
            key.as_str(),
            "color" | "border-color" | "background" | "accent-color"
        )
    {
        set_accent(&mut theme.gift, val);
        return;
    }
    if sc.contains(".share")
        && matches!(
            key.as_str(),
            "color" | "border-color" | "background" | "accent-color"
        )
    {
        set_accent(&mut theme.share, val);
        return;
    }
    if sc.contains(".like")
        && matches!(
            key.as_str(),
            "color" | "border-color" | "background" | "accent-color"
        )
    {
        set_accent(&mut theme.like, val);
        return;
    }
    if sc.contains(".join")
        && matches!(
            key.as_str(),
            "color" | "border-color" | "background" | "accent-color"
        )
    {
        set_accent(&mut theme.join, val);
        return;
    }
    if sc.contains(".chat")
        && matches!(
            key.as_str(),
            "color" | "border-color" | "background" | "accent-color"
        )
    {
        set_accent(&mut theme.chat, val);
        return;
    }

    match key.as_str() {
        "--card-bg" | "background" | "background-color" => {
            if let Some(c) = parse_css_color_rgba(val) {
                theme.card_bg = c;
            }
        }
        "--card-text" | "color" => {
            if let Some(c) = parse_css_color_rgba(val) {
                theme.card_text = c;
            }
        }
        "--card-radius" | "border-radius" => {
            if let Some(px) = parse_css_px(val) {
                theme.corner_radius = px.round().clamp(0.0, 28.0) as u8;
                if theme.corner_radius >= 4 {
                    theme.corner_bars = false;
                }
            }
        }
        "--border-width" | "border-width" => {
            if let Some(px) = parse_css_px(val) {
                theme.border_width = px.clamp(0.0, 8.0);
            }
        }
        "--inner-border" => {
            if parse_css_bool(val) == Some(false) {
                theme.inner_border = None;
            } else if let Some(c) = parse_css_color_rgba(val) {
                theme.inner_border = if c[3] == 0 { None } else { Some(c) };
            }
        }
        "--avatar-brackets" => {
            if let Some(b) = parse_css_bool(val) {
                theme.avatar_brackets = b;
            }
        }
        "--corner-bars" => {
            if let Some(b) = parse_css_bool(val) {
                theme.corner_bars = b;
            }
        }
        "--font-size" | "font-size" => {
            if let Some(px) = parse_css_px(val) {
                theme.font_size = px.clamp(9.0, 18.0);
            }
        }
        "--follow-color" => {
            set_accent(&mut theme.follow, val);
            set_accent(&mut theme.chat_follower, val);
        }
        "--gift-color" => set_accent(&mut theme.gift, val),
        "--share-color" => set_accent(&mut theme.share, val),
        "--like-color" => set_accent(&mut theme.like, val),
        "--join-color" => set_accent(&mut theme.join, val),
        "--sub-color" => set_accent(&mut theme.subscribe, val),
        "--host-color" => set_accent(&mut theme.host, val),
        "--chat-color" => set_accent(&mut theme.chat, val),
        _ => {}
    }
}

/// Compiles user CSS rules / custom properties into a flat native `CompiledFeedTheme` struct
/// (0 MB Chromium overhead, parsed only when CSS text changes).
pub fn compile_feed_theme_css(raw_css: &str, light_cards: bool) -> CompiledFeedTheme {
    let mut theme = CompiledFeedTheme::default_for(light_cards);
    let cleaned = strip_css_comments(raw_css);
    if cleaned.trim().is_empty() {
        return theme;
    }

    let parse_decls = |theme: &mut CompiledFeedTheme, scope: &str, block: &str| {
        for decl in block.split(';') {
            if let Some((k, v)) = decl.split_once(':') {
                apply_css_decl(theme, scope, k, v);
            }
        }
    };

    if cleaned.contains('{') {
        let mut rest = cleaned.as_str();
        while let Some(open_idx) = rest.find('{') {
            let selector = &rest[..open_idx];
            let after_open = &rest[open_idx + 1..];
            if let Some(close_idx) = after_open.find('}') {
                parse_decls(&mut theme, selector, &after_open[..close_idx]);
                rest = &after_open[close_idx + 1..];
            } else {
                parse_decls(&mut theme, selector, after_open);
                break;
            }
        }
    } else {
        parse_decls(&mut theme, ":root", &cleaned);
    }

    theme
}

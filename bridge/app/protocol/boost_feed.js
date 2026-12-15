'use strict';

const zlib = require('node:zlib');
const protobuf = require('protobufjs');
const { PROTO_TO_OBJECT_OPTS } = require('./stream_audio.js');

function parseGameTagsResponse(rawResponse) {
  const root = rawResponse && typeof rawResponse === 'object' ? rawResponse : {};
  const data = root.data && typeof root.data === 'object' ? root.data : root;

  let rawList = [];
  if (Array.isArray(data.game_tag_list)) {
    rawList = data.game_tag_list;
  } else if (Array.isArray(data.game_tags)) {
    rawList = data.game_tags;
  } else if (Array.isArray(data.tags)) {
    rawList = data.tags;
  } else {
    const topics =
      (Array.isArray(data.live_studio_hashtag) && data.live_studio_hashtag) ||
      (Array.isArray(data.third_party_hashtag) && data.third_party_hashtag) ||
      (Array.isArray(data.hashtag) && data.hashtag) ||
      [];
    const gamingTopic = topics.find(
      (t) => t && (Number(t.id) === 5 || Number(t.first_topic && t.first_topic.id) === 5)
    );
    if (gamingTopic && Array.isArray(gamingTopic.second_topic)) {
      rawList = gamingTopic.second_topic;
    }
  }

  const tags = [];
  const seen = new Set();
  for (const item of rawList) {
    if (!item || typeof item !== 'object') continue;
    const rawId = item.id !== undefined && item.id !== null ? String(item.id).trim() : '';
    if (!rawId || rawId === '0') continue;
    const name = String(
      item.show_name || item.full_name || item.short_name || item.name || item.title || ''
    ).trim();
    if (!name) continue;
    if (seen.has(rawId)) continue;
    seen.add(rawId);
    tags.push({ id: rawId, name });
  }

  return { tags };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/async/30186.09d686bd.js getCreateRoomParams (H)
// Gaming hashtag id = 5; fallback game_tag_id = -1 ("Other Game") when Gaming is selected without a specific tag.
function buildCreateRoomTopicParams(params = {}, createInfo = null) {
  const p = params && typeof params === 'object' ? params : {};
  const ci = createInfo && typeof createInfo === 'object' ? createInfo : null;

  const explicitHashtag =
    p.hashtagId !== undefined && p.hashtagId !== null && String(p.hashtagId).trim() !== ''
      ? String(p.hashtagId).trim()
      : '';
  const explicitGameTag =
    p.gameTagId !== undefined && p.gameTagId !== null && String(p.gameTagId).trim() !== ''
      ? String(p.gameTagId).trim()
      : '';

  let hashtagId;
  if (explicitHashtag) {
    hashtagId = explicitHashtag;
  } else if (p.isGameTopic === false) {
    hashtagId = '0';
  } else if (explicitGameTag && explicitGameTag !== '0') {
    hashtagId = '5';
  } else if (p.isGameTopic === true) {
    hashtagId = '5';
  } else if (ci && ci.hashtag && ci.hashtag.id) {
    hashtagId = String(ci.hashtag.id);
  } else {
    hashtagId = '5';
  }

  let gameTagId = '0';
  if (hashtagId !== '5' && p.isGameTopic === false) {
    gameTagId = '0';
  } else if (explicitGameTag) {
    gameTagId = explicitGameTag;
  } else if (hashtagId === '5') {
    if (ci && ci.game_tag && ci.game_tag.id && String(ci.game_tag.id) !== '0') {
      gameTagId = String(ci.game_tag.id);
    } else if (
      ci &&
      ci.hashtag &&
      ci.hashtag.game_tag &&
      ci.hashtag.game_tag.id &&
      String(ci.hashtag.game_tag.id) !== '0'
    ) {
      gameTagId = String(ci.hashtag.game_tag.id);
    } else {
      gameTagId = '-1';
    }
  }

  return { hashtagId, gameTagId };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/modal.00e4f184.js (M={1:1,4:1,2:2,3:3,5:4,6:5})
const BOOST_CARD_GOAL_TIER_LEVEL = Object.freeze({
  1: 1,
  4: 1,
  2: 2,
  3: 3,
  5: 4,
  6: 5,
});

// Provenance: TikTok LIVE Studio 1.41.2 static/js/modal.00e4f184.js consume error status codes
const BOOST_CARD_CONSUME_ERROR_MESSAGES = Object.freeze({
  4003078: "You can't use boost cards right now. Try again later.",
  4003079: 'You can only use one boost card per LIVE.',
  4003080: 'Too many creators are using boost cards right now. Try again later.',
});

function pickNonEmptyString(...values) {
  for (const val of values) {
    if (val === undefined || val === null) continue;
    const s = String(val).trim();
    if (s.length > 0) return s;
  }
  return '';
}

function parseWebcastStatusCode(rawResponse) {
  if (!rawResponse || typeof rawResponse !== 'object') return -1;
  const raw = rawResponse.status_code;
  if (raw === undefined || raw === null || raw === '') return -1;
  const n = Number(raw);
  return Number.isFinite(n) ? Math.trunc(n) : -1;
}

function parseNonNegInt(raw) {
  if (raw === undefined || raw === null || raw === '') return 0;
  const n = Number(raw);
  return Number.isFinite(n) && n > 0 ? Math.trunc(n) : 0;
}

function normalizeUnixSeconds(raw) {
  const n = parseNonNegInt(raw);
  return n > 1e12 ? Math.floor(n / 1000) : n;
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/modal.00e4f184.js & static/js/28455.ec179f97.js:
// GET /webcast/boost/card/list/?ver=2
function buildBoostCardListQuery() {
  const qs = new URLSearchParams();
  qs.set('ver', '2');
  return qs.toString();
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/async/8504.a255e9e0.js updateBoostCards()
// and static/js/modal.00e4f184.js BoostCardUsePanel.
function normalizeBoostCardListResponse(rawResponse) {
  const root = rawResponse && typeof rawResponse === 'object' ? rawResponse : {};
  const data = root.data && typeof root.data === 'object' ? root.data : {};
  const statusCode = parseWebcastStatusCode(root);
  const ok = statusCode === 0;

  if (!ok) {
    const message =
      pickNonEmptyString(data.prompts, data.message, root.prompts, root.message) ||
      `Boost card list failed (status_code=${statusCode})`;
    return {
      ok: false,
      statusCode,
      message,
      cards: [],
      total: 0,
    };
  }

  let rawList = [];
  if (Array.isArray(data.cards)) {
    rawList = data.cards;
  } else if (Array.isArray(data.boost_cards)) {
    rawList = data.boost_cards;
  } else if (Array.isArray(data.card_list)) {
    rawList = data.card_list;
  }

  const cards = [];
  const seen = new Set();
  for (const item of rawList) {
    if (!item || typeof item !== 'object') continue;
    const id = pickNonEmptyString(item.id_str, item.id, item.card_id_str, item.card_id);
    if (!id || id === '0' || seen.has(id)) continue;
    seen.add(id);

    const taskId = pickNonEmptyString(item.task_id, item.taskId);
    const goalTier = parseNonNegInt(
      item.goal_tier !== undefined ? item.goal_tier : item.goalTier
    );
    const rawTier = parseNonNegInt(item.tier);
    const displayLevel =
      BOOST_CARD_GOAL_TIER_LEVEL[goalTier] || (goalTier > 0 ? goalTier : rawTier);

    const name =
      pickNonEmptyString(item.name, item.card_name, item.title) ||
      (displayLevel > 0 ? `Tier ${displayLevel} Boost Card` : 'Boost Card');

    let status = 0;
    const rawStatus =
      item.status !== undefined && item.status !== null && item.status !== ''
        ? item.status
        : item.card_status;
    if (rawStatus !== undefined && rawStatus !== null && rawStatus !== '') {
      const parsedStatus = Number(rawStatus);
      if (Number.isFinite(parsedStatus)) {
        status = Math.trunc(parsedStatus);
      }
    }

    const expireTime = normalizeUnixSeconds(
      item.expire_time !== undefined ? item.expire_time : item.expireTime
    );
    const effectiveDurationSec = parseNonNegInt(
      item.effective_duration !== undefined
        ? item.effective_duration
        : item.effectiveDuration !== undefined
          ? item.effectiveDuration
          : item.effective_duration_sec !== undefined
            ? item.effective_duration_sec
            : item.effectiveDurationSec
    );
    const cardSource = pickNonEmptyString(
      item.card_source,
      item.cardSource,
      item.task_source,
      item.taskSource
    );

    cards.push({
      id,
      taskId,
      name,
      status,
      expireTime,
      effectiveDurationSec,
      cardSource,
    });
  }

  return {
    ok: true,
    statusCode: 0,
    message: '',
    cards,
    total: cards.length,
  };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/modal.00e4f184.js:
// POST /webcast/boost/card/consume/ (x-www-form-urlencoded: card_id, room_id)
function buildConsumeBoostCardPayload(params = {}) {
  const p = params && typeof params === 'object' ? params : {};
  const roomId = pickNonEmptyString(p.roomId, p.room_id);
  const cardId = pickNonEmptyString(p.cardId, p.card_id);
  const taskId = pickNonEmptyString(p.taskId, p.task_id);

  if (!roomId || roomId === '0' || !cardId || cardId === '0') {
    return {
      ok: false,
      error: 'Missing required roomId or cardId',
      roomId: roomId === '0' ? '' : roomId,
      cardId: cardId === '0' ? '' : cardId,
      taskId,
      body: '',
    };
  }

  const form = new URLSearchParams();
  form.set('card_id', cardId);
  form.set('room_id', roomId);

  return {
    ok: true,
    error: '',
    roomId,
    cardId,
    taskId,
    body: form.toString(),
  };
}

function normalizeConsumeBoostCardResponse(rawResponse, fallbackTaskId = '') {
  const root = rawResponse && typeof rawResponse === 'object' ? rawResponse : {};
  const data = root.data && typeof root.data === 'object' ? root.data : {};
  const statusCode = parseWebcastStatusCode(root);
  const ok = statusCode === 0;
  const taskId = pickNonEmptyString(data.task_id, data.taskId, fallbackTaskId);

  if (!ok) {
    const message =
      pickNonEmptyString(data.prompts, data.message, root.prompts, root.message) ||
      BOOST_CARD_CONSUME_ERROR_MESSAGES[statusCode] ||
      `Consume boost card failed (status_code=${statusCode})`;
    return {
      ok: false,
      statusCode,
      message,
      taskId,
      endTime: 0,
    };
  }

  const endTime = normalizeUnixSeconds(
    data.boost_end_time !== undefined
      ? data.boost_end_time
      : data.end_time !== undefined
        ? data.end_time
        : data.endTime
  );

  return {
    ok: true,
    statusCode: 0,
    message: '',
    taskId,
    endTime,
  };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/28455.ec179f97.js (module 615041),
// static/js/liveChatFloat.32bc024a.js (module 615041), and static/js/modal.00e4f184.js:
// POST /webcast/boost/card/ack/ (x-www-form-urlencoded: room_id, ack_type where 1=new tip, 2=panel list)
function buildAckBoostCardPayload(params = {}) {
  const p = params && typeof params === 'object' ? params : {};
  const roomId = pickNonEmptyString(p.roomId, p.room_id);
  if (!roomId || roomId === '0') {
    return {
      ok: false,
      error: 'Missing required roomId',
      roomId: '',
      ackType: 2,
      body: '',
    };
  }

  const rawAckType = p.ackType !== undefined ? p.ackType : p.ack_type;
  const ackType = Number(rawAckType) === 1 ? 1 : 2;
  const form = new URLSearchParams();
  form.set('room_id', roomId);
  form.set('ack_type', String(ackType));

  return {
    ok: true,
    error: '',
    roomId,
    ackType,
    body: form.toString(),
  };
}

function normalizeAckBoostCardResponse(rawResponse) {
  const statusCode = parseWebcastStatusCode(rawResponse);
  return {
    ok: statusCode === 0,
    statusCode,
  };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/28455.ec179f97.js (module 852927):
// GET /webcast/boost/card/boosted_users/?room_id=<roomId>&need_points=true
function buildBoostedUsersQuery(params = {}) {
  const p = params && typeof params === 'object' ? params : {};
  const roomId = pickNonEmptyString(p.roomId, p.room_id);
  if (!roomId || roomId === '0') {
    return {
      ok: false,
      error: 'Missing required roomId',
      roomId: '',
      query: '',
    };
  }

  const qs = new URLSearchParams();
  qs.set('room_id', roomId);
  qs.set('need_points', 'true');

  return {
    ok: true,
    error: '',
    roomId,
    query: qs.toString(),
  };
}

function normalizeBoostedUsersResponse(rawResponse) {
  const root = rawResponse && typeof rawResponse === 'object' ? rawResponse : {};
  const data = root.data && typeof root.data === 'object' ? root.data : {};
  const statusCode = parseWebcastStatusCode(root);
  const ok = statusCode === 0;
  const boostedUsers = ok
    ? parseNonNegInt(
        data.total_users !== undefined
          ? data.total_users
          : data.boosted_users !== undefined
            ? data.boosted_users
            : data.boostedUsers
      )
    : 0;

  return {
    ok,
    statusCode,
    boostedUsers,
  };
}


const IM_SDK_VERSION_CODE = '300400';
const IM_WEBCAST_SDK_VERSION = '1.3.0';
const IM_MAX_INFLATE_BYTES = 8 * 1024 * 1024;

const IM_SOCIAL_ACTION = Object.freeze({
  FOLLOW: 1,
  UNFOLLOW: 2,
  SHARE: 3,
});

const IM_MEMBER_ACTION = Object.freeze({
  ENTER: 1,
  LEAVE: 2,
});

const WEBCAST_IM_PROTO_JSON = {
  nested: {
    webcast: {
      nested: {
        im: {
          nested: {
            PushHeader: {
              fields: {
                key: { type: 'string', id: 1 },
                value: { type: 'string', id: 2 },
              },
            },
            PushFrame: {
              fields: {
                seqid: { type: 'uint64', id: 1 },
                logid: { type: 'uint64', id: 2 },
                service: { type: 'uint64', id: 3 },
                method: { type: 'uint64', id: 4 },
                headers: { rule: 'repeated', type: 'PushHeader', id: 5 },
                payload_encoding: { type: 'string', id: 6 },
                payload_type: { type: 'string', id: 7 },
                payload: { type: 'bytes', id: 8 },
              },
            },
            Message: {
              fields: {
                method: { type: 'string', id: 1 },
                payload: { type: 'bytes', id: 2 },
                msg_id: { type: 'int64', id: 3 },
                msg_type: { type: 'int32', id: 4 },
              },
            },
            Response: {
              fields: {
                messages: { rule: 'repeated', type: 'Message', id: 1 },
                cursor: { type: 'string', id: 2 },
                fetch_interval: { type: 'int64', id: 3 },
                now: { type: 'int64', id: 4 },
                internal_ext: { type: 'string', id: 5 },
                fetch_type: { type: 'int32', id: 6 },
                route_params: { keyType: 'string', type: 'string', id: 7 },
                heartbeat_duration: { type: 'int64', id: 8 },
                need_ack: { type: 'bool', id: 9 },
                push_server: { type: 'string', id: 10 },
              },
            },
            Text: {
              fields: {
                key: { type: 'string', id: 1 },
                default_pattern: { type: 'string', id: 2 },
              },
            },
            Common: {
              fields: {
                method: { type: 'string', id: 1 },
                msg_id: { type: 'int64', id: 2 },
                room_id: { type: 'int64', id: 3 },
                create_time: { type: 'int64', id: 4 },
                describe: { type: 'string', id: 7 },
                display_text: { type: 'Text', id: 8 },
              },
            },
            // Verified against OG TikTok LIVE Studio 1.41.2 static/js/40693.87793bf9.js
            Image: {
              fields: {
                url_list: { rule: 'repeated', type: 'string', id: 1 },
                uri: { type: 'string', id: 2 },
              },
            },
            FollowInfo: {
              fields: {
                follow_status: { type: 'int64', id: 3 },
              },
            },
            PayGrade: {
              fields: {
                level: { type: 'int64', id: 6 },
              },
            },
            FansClubData: {
              fields: {
                club_name: { type: 'string', id: 1 },
                level: { type: 'int32', id: 2 },
              },
            },
            FansClub: {
              fields: {
                data: { type: 'FansClubData', id: 1 },
              },
            },
            User: {
              fields: {
                id: { type: 'int64', id: 1 },
                nickname: { type: 'string', id: 3 },
                avatar_thumb: { type: 'Image', id: 9 },
                avatar_medium: { type: 'Image', id: 10 },
                avatar_large: { type: 'Image', id: 11 },
                follow_info: { type: 'FollowInfo', id: 22 },
                pay_grade: { type: 'PayGrade', id: 23 },
                fans_club: { type: 'FansClub', id: 24 },
                display_id: { type: 'string', id: 38 },
              },
            },
            GiftStruct: {
              fields: {
                image: { type: 'Image', id: 1 },
                describe: { type: 'string', id: 2 },
                id: { type: 'int64', id: 5 },
                combo: { type: 'bool', id: 10 },
                type: { type: 'int32', id: 11 },
                diamond_count: { type: 'int32', id: 12 },
                name: { type: 'string', id: 16 },
              },
            },
            ChatMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                user: { type: 'User', id: 2 },
                content: { type: 'string', id: 3 },
              },
            },
            GiftMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                gift_id: { type: 'int64', id: 2 },
                group_count: { type: 'int64', id: 4 },
                repeat_count: { type: 'int64', id: 5 },
                combo_count: { type: 'int64', id: 6 },
                user: { type: 'User', id: 7 },
                repeat_end: { type: 'int32', id: 9 },
                group_id: { type: 'int64', id: 11 },
                gift: { type: 'GiftStruct', id: 15 },
              },
            },
            SocialMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                user: { type: 'User', id: 2 },
                share_type: { type: 'int64', id: 3 },
                action: { type: 'int64', id: 4 },
                follow_count: { type: 'int64', id: 6 },
                share_count: { type: 'int64', id: 8 },
              },
            },
            LikeMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                count: { type: 'int64', id: 2 },
                total: { type: 'int64', id: 3 },
                user: { type: 'User', id: 5 },
              },
            },
            MemberMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                user: { type: 'User', id: 2 },
                member_count: { type: 'int64', id: 3 },
                action: { type: 'int64', id: 10 },
                action_description: { type: 'string', id: 11 },
              },
            },
            RoomUserSeqMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                total: { type: 'int64', id: 3 },
                total_user: { type: 'int64', id: 7 },
              },
            },
            SubNotifyMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                user: { type: 'User', id: 2 },
                sub_month: { type: 'int64', id: 4 },
              },
            },
            EmoteChatMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                user: { type: 'User', id: 2 },
              },
            },
            RoomMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                content: { type: 'string', id: 2 },
                is_welcome: { type: 'bool', id: 7 },
              },
            },
            ControlMessage: {
              fields: {
                common: { type: 'Common', id: 1 },
                action: { type: 'int64', id: 2 },
                tips: { type: 'string', id: 3 },
              },
            },
          },
        },
      },
    },
  },
};

function safeNonNegInt(raw) {
  const n = Number(raw);
  if (!Number.isFinite(n) || n < 0) return 0;
  return Math.floor(n);
}

function scoreImageUrlFormat(urlStr) {
  try {
    const pathname = new URL(urlStr).pathname.toLowerCase();
    if (/\.(jpe?g|png)$/.test(pathname)) return 4;
    if (/\.(webp|gif)$/.test(pathname)) return 3;
    if (/\.avif$/.test(pathname)) return 2;
    if (/\.(heic|heif)$/.test(pathname)) return 0;
    return 1;
  } catch {
    return 0;
  }
}

function collectOrderedImageUrls(...imageObjs) {
  const candidates = [];
  const seen = new Set();
  let order = 0;
  for (const imgObj of imageObjs) {
    if (!imgObj || typeof imgObj !== 'object') continue;
    const list = Array.isArray(imgObj.url_list)
      ? imgObj.url_list
      : Array.isArray(imgObj.urlList)
        ? imgObj.urlList
        : Array.isArray(imgObj.urlListList)
          ? imgObj.urlListList
          : [];
    for (const raw of list) {
      let u = String(raw || '').trim();
      if (/^http:\/\//i.test(u)) {
        u = 'https://' + u.slice(7);
      }
      if (!/^https:\/\//i.test(u) || seen.has(u)) continue;
      seen.add(u);
      candidates.push({ url: u, score: scoreImageUrlFormat(u), order: order++ });
    }
  }
  candidates.sort((a, b) => b.score - a.score || a.order - b.order);
  return candidates.slice(0, 6).map((c) => c.url);
}

function selectPreferredImageUrl(...imageObjs) {
  const ordered = collectOrderedImageUrls(...imageObjs);
  return ordered.length > 0 ? ordered[0] : '';
}

function extractFirstImageUrl(imgObj) {
  return selectPreferredImageUrl(imgObj);
}

function detectAvatarImageMime(buf) {
  if (!buf || buf.length < 12) return '';
  // PNG: 89 50 4E 47 0D 0A 1A 0A
  if (
    buf[0] === 0x89 &&
    buf[1] === 0x50 &&
    buf[2] === 0x4e &&
    buf[3] === 0x47 &&
    buf[4] === 0x0d &&
    buf[5] === 0x0a &&
    buf[6] === 0x1a &&
    buf[7] === 0x0a
  ) {
    return 'image/png';
  }
  // JPEG: FF D8 FF
  if (buf[0] === 0xff && buf[1] === 0xd8 && buf[2] === 0xff) {
    return 'image/jpeg';
  }
  // WebP: RIFF....WEBP
  if (
    buf[0] === 0x52 &&
    buf[1] === 0x49 &&
    buf[2] === 0x46 &&
    buf[3] === 0x46 &&
    buf[8] === 0x57 &&
    buf[9] === 0x45 &&
    buf[10] === 0x42 &&
    buf[11] === 0x50
  ) {
    return 'image/webp';
  }
  // GIF: GIF87a / GIF89a
  if (
    buf[0] === 0x47 &&
    buf[1] === 0x49 &&
    buf[2] === 0x46 &&
    buf[3] === 0x38 &&
    (buf[4] === 0x37 || buf[4] === 0x39) &&
    buf[5] === 0x61
  ) {
    return 'image/gif';
  }
  // BMP: BM
  if (buf[0] === 0x42 && buf[1] === 0x4d) {
    return 'image/bmp';
  }
  // ISO BMFF (AVIF / HEIC / HEIF): ....ftyp<brand>
  if (buf[4] === 0x66 && buf[5] === 0x74 && buf[6] === 0x79 && buf[7] === 0x70) {
    const brandWindow = buf.subarray(8, Math.min(buf.length, 32)).toString('ascii').toLowerCase();
    if (brandWindow.includes('avif') || brandWindow.includes('avis')) {
      return 'image/avif';
    }
    if (
      brandWindow.includes('heic') ||
      brandWindow.includes('heix') ||
      brandWindow.includes('hevc') ||
      brandWindow.includes('hevx') ||
      brandWindow.includes('mif1') ||
      brandWindow.includes('msf1')
    ) {
      return 'image/heic';
    }
  }
  return '';
}

function isSupportedRawAvatarBuffer(buf) {
  const mime = detectAvatarImageMime(buf);
  return mime === 'image/png' || mime === 'image/jpeg' || mime === 'image/webp';
}

function formatFanLevelRoman(level) {
  const n = safeNonNegInt(level);
  if (n <= 0) return '';
  const romans = ['', 'I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X'];
  return n < romans.length ? romans[n] : String(n);
}

function formatImUser(userObj) {
  if (!userObj || typeof userObj !== 'object') {
    return {
      userId: '',
      username: 'Viewer',
      displayId: '',
      avatarUrl: '',
      avatarUrls: [],
      isFollower: false,
      badgeLevel: 0,
      fanTier: '',
    };
  }
  const userId = String(userObj.id || '').trim();
  const displayId = String(userObj.displayId || userObj.display_id || '').trim();
  const nickname = String(userObj.nickname || '').trim();
  const username = nickname || displayId || 'Viewer';
  const avatarUrls = collectOrderedImageUrls(
    userObj.avatar_thumb || userObj.avatarThumb,
    userObj.avatar_medium || userObj.avatarMedium,
    userObj.avatar_large || userObj.avatarLarge
  );
  const avatarUrl = avatarUrls[0] || '';
  const followInfo = userObj.follow_info || userObj.followInfo || null;
  const followStatus = safeNonNegInt(
    followInfo && (followInfo.follow_status ?? followInfo.followStatus)
  );
  const payGrade = userObj.pay_grade || userObj.payGrade || null;
  const badgeLevel = safeNonNegInt(payGrade && payGrade.level);
  const fansClub = userObj.fans_club || userObj.fansClub || null;
  const fansLevel = safeNonNegInt(fansClub && fansClub.data && fansClub.data.level);
  return {
    userId,
    username,
    displayId,
    avatarUrl,
    avatarUrls,
    isFollower: followStatus >= 1,
    badgeLevel,
    fanTier: formatFanLevelRoman(fansLevel),
  };
}

function createWebcastImCodec() {
  const root = protobuf.Root.fromJSON(WEBCAST_IM_PROTO_JSON);
  const PushFrame = root.lookupType('webcast.im.PushFrame');
  const Response = root.lookupType('webcast.im.Response');
  const ChatMessage = root.lookupType('webcast.im.ChatMessage');
  const GiftMessage = root.lookupType('webcast.im.GiftMessage');
  const SocialMessage = root.lookupType('webcast.im.SocialMessage');
  const LikeMessage = root.lookupType('webcast.im.LikeMessage');
  const MemberMessage = root.lookupType('webcast.im.MemberMessage');
  const RoomUserSeqMessage = root.lookupType('webcast.im.RoomUserSeqMessage');
  const SubNotifyMessage = root.lookupType('webcast.im.SubNotifyMessage');
  const EmoteChatMessage = root.lookupType('webcast.im.EmoteChatMessage');
  const RoomMessage = root.lookupType('webcast.im.RoomMessage');
  const ControlMessage = root.lookupType('webcast.im.ControlMessage');

  const toObjOpts = { longs: String, defaults: false, arrays: true, objects: true };

  function decodeResponse(buf) {
    if (!buf || buf.length === 0) return null;
    const u8 = Buffer.isBuffer(buf) ? buf : Buffer.from(buf);
    const decoded = Response.decode(u8);
    const obj = Response.toObject(decoded, { ...toObjOpts, bytes: Buffer });
    return {
      messages: Array.isArray(obj.messages) ? obj.messages : [],
      cursor: String(obj.cursor || ''),
      fetchInterval: safeNonNegInt(obj.fetch_interval || obj.fetchInterval || 1000),
      now: safeNonNegInt(obj.now || 0),
      internalExt: String(obj.internal_ext || obj.internalExt || ''),
      fetchType: safeNonNegInt(obj.fetch_type || obj.fetchType || 0),
      routeParams:
        obj.route_params && typeof obj.route_params === 'object'
          ? obj.route_params
          : obj.routeParams && typeof obj.routeParams === 'object'
            ? obj.routeParams
            : {},
      heartbeatDuration: safeNonNegInt(obj.heartbeat_duration || obj.heartbeatDuration || 10000),
      needAck: Boolean(obj.need_ack || obj.needAck),
      pushServer: String(obj.push_server || obj.pushServer || '').trim(),
    };
  }

  function decodePushFrame(buf) {
    if (!buf || buf.length === 0) return null;
    const u8 = Buffer.isBuffer(buf) ? buf : Buffer.from(buf);
    const frameMsg = PushFrame.decode(u8);
    const frameObj = PushFrame.toObject(frameMsg, { ...toObjOpts, bytes: Buffer });
    const headers = {};
    for (const h of Array.isArray(frameObj.headers) ? frameObj.headers : []) {
      if (h && h.key) {
        headers[String(h.key)] = String(h.value || '');
      }
    }
    const payloadType = String(frameObj.payload_type || frameObj.payloadType || '');
    const rawPayload = frameObj.payload ? Buffer.from(frameObj.payload) : Buffer.alloc(0);
    let response = null;
    let compressed = false;

    if (payloadType === 'msg' && rawPayload.length > 0) {
      let body = rawPayload;
      if (headers.compress_type === 'gzip') {
        compressed = true;
        body = zlib.gunzipSync(rawPayload, { maxOutputLength: IM_MAX_INFLATE_BYTES });
      }
      response = decodeResponse(body);
    }

    return {
      seqid: String(frameObj.seqid || '0'),
      logid: String(frameObj.logid || '0'),
      payloadType,
      headers,
      compressed,
      response,
    };
  }

  function encodeAckFrame(logid, internalExt) {
    const msg = PushFrame.create({
      logid: String(logid || '0'),
      payload_type: 'ack',
      payload: Buffer.from(String(internalExt || ''), 'utf8'),
    });
    return Buffer.from(PushFrame.encode(msg).finish());
  }

  function encodeHeartbeatFrame() {
    const msg = PushFrame.create({ payload_type: 'hb' });
    return Buffer.from(PushFrame.encode(msg).finish());
  }

  function normalizeImMessages(messages) {
    const events = [];
    let viewerCount = null;
    let totalLikes = null;

    for (const item of Array.isArray(messages) ? messages : []) {
      if (!item || !item.method || !item.payload) continue;
      const method = String(item.method);
      const payloadBuf = Buffer.isBuffer(item.payload) ? item.payload : Buffer.from(item.payload);
      const outerMsgId = String(item.msg_id || item.msgId || '');

      try {
        if (method === 'WebcastChatMessage') {
          const o = ChatMessage.toObject(ChatMessage.decode(payloadBuf), toObjOpts);
          const content = String(o.content || '').trim();
          if (!content) continue;
          const user = formatImUser(o.user);
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          events.push({
            kind: 'chat',
            msgId,
            ...user,
            text: content,
            timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
          });
        } else if (method === 'WebcastGiftMessage') {
          const o = GiftMessage.toObject(GiftMessage.decode(payloadBuf), toObjOpts);
          const user = formatImUser(o.user);
          const gift = o.gift && typeof o.gift === 'object' ? o.gift : {};
          const giftId = String(o.gift_id || o.giftId || gift.id || '');
          const giftName = String(gift.name || gift.describe || `Gift #${giftId || '?'}`).trim();
          const repeatCount = Math.max(
            1,
            safeNonNegInt(o.repeat_count || o.repeatCount),
            safeNonNegInt(o.combo_count || o.comboCount)
          );
          const diamondEach = safeNonNegInt(gift.diamond_count || gift.diamondCount);
          const repeatEnd = safeNonNegInt(o.repeat_end || o.repeatEnd);
          const isCombo = Boolean(gift.combo);
          const groupId = String(o.group_id || o.groupId || '');
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          events.push({
            kind: 'gift',
            msgId,
            ...user,
            giftId,
            giftName,
            giftIcon: selectPreferredImageUrl(gift.image),
            count: repeatCount,
            diamonds: diamondEach * repeatCount,
            repeatEnd: repeatEnd !== 0,
            isCombo,
            groupId,
            text: `sent ${giftName}`,
            timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
          });
        } else if (method === 'WebcastSocialMessage') {
          const o = SocialMessage.toObject(SocialMessage.decode(payloadBuf), toObjOpts);
          const action = safeNonNegInt(o.action);
          const user = formatImUser(o.user);
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          const ts = safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now();
          if (action === IM_SOCIAL_ACTION.FOLLOW) {
            events.push({
              kind: 'follow',
              msgId,
              ...user,
              count: safeNonNegInt(o.follow_count || o.followCount),
              text: 'followed the host',
              timestampMs: ts,
            });
          } else if (action === IM_SOCIAL_ACTION.SHARE) {
            events.push({
              kind: 'share',
              msgId,
              ...user,
              count: safeNonNegInt(o.share_count || o.shareCount),
              text: 'shared the LIVE',
              timestampMs: ts,
            });
          }
        } else if (method === 'WebcastLikeMessage') {
          const o = LikeMessage.toObject(LikeMessage.decode(payloadBuf), toObjOpts);
          const user = formatImUser(o.user);
          const count = Math.max(1, safeNonNegInt(o.count));
          const total = safeNonNegInt(o.total);
          if (total > 0) totalLikes = total;
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          events.push({
            kind: 'like',
            msgId,
            ...user,
            count,
            totalLikes: total,
            text: 'liked the LIVE',
            timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
          });
        } else if (method === 'WebcastMemberMessage') {
          const o = MemberMessage.toObject(MemberMessage.decode(payloadBuf), toObjOpts);
          const action = safeNonNegInt(o.action);
          const memberCount = safeNonNegInt(o.member_count || o.memberCount);
          if (memberCount > 0 && viewerCount === null) viewerCount = memberCount;
          if (action === IM_MEMBER_ACTION.ENTER) {
            const user = formatImUser(o.user);
            const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
            events.push({
              kind: 'join',
              msgId,
              ...user,
              count: memberCount,
              text: 'joined',
              timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
            });
          }
        } else if (method === 'WebcastRoomUserSeqMessage') {
          const o = RoomUserSeqMessage.toObject(RoomUserSeqMessage.decode(payloadBuf), toObjOpts);
          viewerCount = safeNonNegInt(o.total);
        } else if (method === 'WebcastSubNotifyMessage') {
          const o = SubNotifyMessage.toObject(SubNotifyMessage.decode(payloadBuf), toObjOpts);
          const user = formatImUser(o.user);
          const subMonth = Math.max(1, safeNonNegInt(o.sub_month || o.subMonth));
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          events.push({
            kind: 'subscribe',
            msgId,
            ...user,
            count: subMonth,
            text: subMonth > 1 ? `subscribed (${subMonth} months)` : 'subscribed',
            timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
          });
        } else if (method === 'WebcastEmoteChatMessage') {
          const o = EmoteChatMessage.toObject(EmoteChatMessage.decode(payloadBuf), toObjOpts);
          const user = formatImUser(o.user);
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          events.push({
            kind: 'chat',
            msgId,
            ...user,
            text: '[Emote]',
            timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
          });
        } else if (method === 'WebcastRoomMessage') {
          const o = RoomMessage.toObject(RoomMessage.decode(payloadBuf), toObjOpts);
          const content = String(o.content || (o.common && o.common.describe) || '').trim();
          if (!content) continue;
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          events.push({
            kind: 'system',
            msgId,
            userId: '',
            username: 'TikTok LIVE',
            displayId: '',
            text: content,
            timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
          });
        } else if (method === 'WebcastControlMessage') {
          const o = ControlMessage.toObject(ControlMessage.decode(payloadBuf), toObjOpts);
          const tips = String(o.tips || '').trim();
          const action = safeNonNegInt(o.action);
          const msgId = String((o.common && (o.common.msg_id || o.common.msgId)) || outerMsgId);
          if (tips) {
            events.push({
              kind: 'system',
              msgId,
              userId: '',
              username: 'TikTok LIVE',
              displayId: '',
              count: action,
              text: tips,
              timestampMs: safeNonNegInt(o.common && (o.common.create_time || o.common.createTime)) || Date.now(),
            });
          }
        }
      } catch {
        // Skip malformed individual sub-message without breaking the rest of the frame
      }
    }

    return { events, viewerCount, totalLikes };
  }

  return {
    root,
    PushFrame,
    Response,
    ChatMessage,
    GiftMessage,
    SocialMessage,
    LikeMessage,
    MemberMessage,
    RoomUserSeqMessage,
    SubNotifyMessage,
    RoomMessage,
    decodeResponse,
    decodePushFrame,
    encodeAckFrame,
    encodeHeartbeatFrame,
    normalizeImMessages,
  };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/async/97291.67755e8f.js + async/8504.a255e9e0.js
function buildImFetchUrl({
  host = 'https://webcast.tiktokv.com',
  roomId,
  deviceId = '',
  cursor = '',
  internalExt = '',
  fetchRule = 1,
  lastRtt = '0',
  tz = 'UTC',
  locale = 'en-US',
} = {}) {
  const cleanHost = String(host || 'https://webcast.tiktokv.com').replace(/\/+$/, '');
  const u = new URL(`${cleanHost}/webcast/im/fetch/`);
  const did = String(deviceId || '').trim();
  const params = {
    aid: '8311',
    app_name: 'tiktok_live_studio',
    channel: 'studio',
    live_id: '12',
    device_platform: 'web',
    sup_ws_ds_opt: '1',
    version_code: IM_SDK_VERSION_CODE,
    resp_content_type: 'protobuf',
    did_rule: did ? '0' : '3',
    device_id: did,
    identity: 'anchor',
    room_id: String(roomId || '').trim(),
    fetch_rule: String(fetchRule || 1),
    cursor: String(cursor || ''),
    internal_ext: String(internalExt || ''),
    last_rtt: String(lastRtt ?? '0'),
    app_language: 'en',
    browser_language: String(locale || 'en-US'),
    tz_name: String(tz || 'UTC'),
  };
  for (const [k, v] of Object.entries(params)) {
    u.searchParams.set(k, v);
  }
  return u.toString();
}

function buildImWebSocketUrl({
  pushServer,
  routeParams = {},
  roomId,
  deviceId = '',
  cursor = '',
  internalExt = '',
} = {}) {
  const base = String(pushServer || '').trim();
  if (!base) return '';
  const u = new URL(base);
  const query = {
    app_name: 'tiktok_live_studio',
    aid: '8311',
    channel: 'studio',
    live_id: '12',
    sup_ws_ds_opt: '1',
    version_code: IM_SDK_VERSION_CODE,
    webcast_sdk_version: IM_WEBCAST_SDK_VERSION,
    update_version_code: IM_WEBCAST_SDK_VERSION,
    compress: 'gzip',
    identity: 'anchor',
    room_id: String(roomId || '').trim(),
    device_id: String(deviceId || '').trim(),
    cursor: String(cursor || ''),
    internal_ext: String(internalExt || ''),
    ...(routeParams && typeof routeParams === 'object' ? routeParams : {}),
  };
  for (const [k, v] of Object.entries(query)) {
    if (v !== undefined && v !== null) {
      u.searchParams.set(k, String(v));
    }
  }
  return u.toString();
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/36399.62a12b47.js (/webcast/room/chat/)
function buildRoomChatPayload({ roomId, content, nowMs = Date.now() } = {}) {
  const rid = String(roomId || '').trim();
  const text = String(content || '').trim();
  if (!rid) throw new Error('room_id is required');
  if (!text) throw new Error('content is required');
  return {
    room_id: rid,
    content: text,
    client_start_timestamp_millisecond: Math.floor(Number(nowMs) || Date.now()),
  };
}


module.exports = {
  parseGameTagsResponse,
  buildCreateRoomTopicParams,
  buildBoostCardListQuery,
  normalizeBoostCardListResponse,
  buildConsumeBoostCardPayload,
  normalizeConsumeBoostCardResponse,
  buildAckBoostCardPayload,
  normalizeAckBoostCardResponse,
  buildBoostedUsersQuery,
  normalizeBoostedUsersResponse,
  IM_SOCIAL_ACTION,
  IM_MEMBER_ACTION,
  createWebcastImCodec,
  collectOrderedImageUrls,
  selectPreferredImageUrl,
  detectAvatarImageMime,
  isSupportedRawAvatarBuffer,
  buildImFetchUrl,
  buildImWebSocketUrl,
  buildRoomChatPayload,
};

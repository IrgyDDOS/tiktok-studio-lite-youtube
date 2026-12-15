'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');
const {
  BLOAT_EXCLUSIONS,
  STREAM_OUTPUT_ACTION,
  STREAM_OUTPUT_CODE,
  DEFAULT_AUDIO_DEVICE_ID,
  isDefaultAudioDeviceId,
  parsePositivePid,
  isSelfStudioWindow,
  filterEnumeratedCaptureWindows,
  mergeCaptureWindows,
  filterEnumeratedAppAudios,
  resolveAudioDeviceForChannel,
  detectDefaultAudioChanges,
  resolveAppAudioTarget,
  normalizeEnumeratedAudioEncoders,
  resolveAudioEncoder,
  resolveVideoEncoder,
  normalizeStartStreamConfig,
  classifyStreamEvent,
  normalizeAudioOptions,
  shouldCaptureGameViaWindowWgc,
  resolveLiveWindowParam,
  computeWindowClientCrop,
  selectWindowClientCropForCapturedSize,
  normalizeClientCropFromVisualAttr,
  resolveVisualClientCropState,
  buildClientAreaWindowCreateParams,
  resolveLayerWithLiveSourceSize,
  shouldResyncDynamicVisual,
  composeLayerTransformWithClientCrop,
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
  VISUAL_FILTER_TYPE,
  buildVisualFilterPayload,
  normalizeAudioMonitorType,
  normalizeAecOption,
  buildAudioSettingParam,
  buildFavCreateParam,
  buildRecordStreamConfig,
  buildCanvasTransitionFilterPayload,
  shouldUseMediaSdkSceneTransition,
  analyzeBitmapPixels,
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
  createProtoCodec,
  dispatchRpcLine,
  verifyPipeHelloLine,
  createAuthenticatedPipeServers,
  validateBrowserSourceUrl,
  isAllowedBrowserNavigationUrl,
  redactUrl,
  redactInlineUrls,
  sanitizeBrowserLayerId,
  clampBrowserSourceDimensions,
  sanitizeBrowserUserAgent,
  isSolidOpaqueWhiteBgra,
  buildSceneLayerSignature,
  browserFrameArtifactFilenames,
  isManagedBrowserFrameFile,
  deleteBrowserFrameFiles,
  cleanupStaleBrowserFrameFiles,
  normalizeConsoleMessageArgs,
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  orderVisualIdsTopToBottom,
} = require('../app/protocol_core.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');
const createFeedRpcHandlers = require('../app/rpc/feed.js');

test('parseGameTagsResponse and buildCreateRoomTopicParams match 1.41.2 hashtag list and room/create topic rules', () => {
  const parsed = parseGameTagsResponse({
    status_code: 0,
    data: {
      live_studio_hashtag: [{ id: 5, title: 'Gaming' }],
      game_tag_list: [
        { id: 105, show_name: 'Minecraft', full_name: 'Minecraft', short_name: 'MC' },
        { id: 105, show_name: 'Minecraft Duplicate' }, // dedupe by id
        { id: 0, show_name: 'Invalid Zero' },
        { id: 110, full_name: 'Roblox' },
        { id: 106, show_name: 'Mobile Legends: Bang Bang' },
        { id: 999, show_name: '   ' },
      ],
    },
  });
  assert.deepEqual(parsed, {
    tags: [
      { id: '105', name: 'Minecraft' },
      { id: '110', name: 'Roblox' },
      { id: '106', name: 'Mobile Legends: Bang Bang' },
    ],
  });

  // Gaming topic with selected Minecraft tag (even if prior createInfo had a non-gaming hashtag)
  assert.deepEqual(
    buildCreateRoomTopicParams(
      { isGameTopic: true, hashtagId: 5, gameTagId: '105' },
      { hashtag: { id: 1 }, game_tag: { id: 0 } }
    ),
    { hashtagId: '5', gameTagId: '105' }
  );

  // Explicit gameTagId without hashtagId forces hashtag 5 (Gaming)
  assert.deepEqual(
    buildCreateRoomTopicParams({ gameTagId: '105' }, { hashtag: { id: 1 } }),
    { hashtagId: '5', gameTagId: '105' }
  );

  // Gaming topic without chosen game tag falls back to Other Game (-1) when createInfo has no game_tag
  assert.deepEqual(
    buildCreateRoomTopicParams({ isGameTopic: true }, {}),
    { hashtagId: '5', gameTagId: '-1' }
  );

  // Non-gaming topic clears both hashtagId and gameTagId
  assert.deepEqual(
    buildCreateRoomTopicParams({ isGameTopic: false, gameTagId: '105' }, { hashtag: { id: 5 }, game_tag: { id: 105 } }),
    { hashtagId: '0', gameTagId: '0' }
  );
});

test('createWebcastImCodec round-trips gzipped PushFrame, ack/hb frames, and Chat/Gift/Follow/Share/Like/Join/Sub/Viewer messages', () => {
  const zlib = require('node:zlib');
  const codec = createWebcastImCodec();

  const chatBuf = codec.ChatMessage.encode({
    common: { msg_id: '1001', create_time: '1765000001000' },
    user: {
      id: '42',
      nickname: 'Raka',
      display_id: 'raka_gg',
      avatar_thumb: { url_list: ['https://p16-sign-sg.tiktokcdn.com/raka.webp'] },
      follow_info: { follow_status: '1' },
      pay_grade: { level: '21' },
      fans_club: { data: { club_name: 'Team', level: 4 } },
    },
    content: 'gas mabar minecraft!',
  }).finish();

  const giftBuf = codec.GiftMessage.encode({
    common: { msg_id: '1002', create_time: '1765000002000' },
    gift_id: '5655',
    repeat_count: '5',
    combo_count: '5',
    repeat_end: 0,
    group_id: 'grp_9',
    user: { id: '77', nickname: 'Nadia', display_id: 'nadia_live' },
    gift: { id: '5655', name: 'Rose', diamond_count: 1, combo: true,
      image: { url_list: ['https://p16-sign-sg.tiktokcdn.com/rose.png'] } },
  }).finish();

  const followBuf = codec.SocialMessage.encode({
    common: { msg_id: '1003', create_time: '1765000003000' },
    user: { id: '88', nickname: 'Dika', display_id: 'dika01' },
    action: String(IM_SOCIAL_ACTION.FOLLOW),
    follow_count: '12',
  }).finish();

  const shareBuf = codec.SocialMessage.encode({
    common: { msg_id: '1004', create_time: '1765000004000' },
    user: { id: '89', nickname: 'Budi', display_id: 'budi_tv' },
    action: String(IM_SOCIAL_ACTION.SHARE),
    share_count: '4',
  }).finish();

  const likeBuf = codec.LikeMessage.encode({
    common: { msg_id: '1005', create_time: '1765000005000' },
    user: { id: '90', nickname: 'Sari', display_id: 'sari99' },
    count: '15',
    total: '420',
  }).finish();

  const joinBuf = codec.MemberMessage.encode({
    common: { msg_id: '1006', create_time: '1765000006000' },
    user: { id: '91', nickname: 'Eko', display_id: 'eko_id' },
    member_count: '38',
    action: String(IM_MEMBER_ACTION.ENTER),
  }).finish();

  const subBuf = codec.SubNotifyMessage.encode({
    common: { msg_id: '1007', create_time: '1765000007000' },
    user: { id: '92', nickname: 'Tia', display_id: 'tia_sub' },
    sub_month: '3',
  }).finish();

  const seqBuf = codec.RoomUserSeqMessage.encode({
    common: { msg_id: '1008' },
    total: '64',
    total_user: '250',
  }).finish();

  const respBytes = codec.Response.encode({
    messages: [
      { method: 'WebcastChatMessage', payload: chatBuf, msg_id: '1001' },
      { method: 'WebcastGiftMessage', payload: giftBuf, msg_id: '1002' },
      { method: 'WebcastSocialMessage', payload: followBuf, msg_id: '1003' },
      { method: 'WebcastSocialMessage', payload: shareBuf, msg_id: '1004' },
      { method: 'WebcastLikeMessage', payload: likeBuf, msg_id: '1005' },
      { method: 'WebcastMemberMessage', payload: joinBuf, msg_id: '1006' },
      { method: 'WebcastSubNotifyMessage', payload: subBuf, msg_id: '1007' },
      { method: 'WebcastRoomUserSeqMessage', payload: seqBuf, msg_id: '1008' },
    ],
    cursor: 'cur_abc',
    fetch_interval: '1500',
    internal_ext: 'ext_xyz',
    fetch_type: 1,
    route_params: { wrss: 'sg1' },
    heartbeat_duration: '10000',
    need_ack: true,
    push_server: 'wss://webcast-ws.tiktokv.com/webcast/im/push/',
  }).finish();

  const gz = zlib.gzipSync(Buffer.from(respBytes));
  const frameBytes = codec.PushFrame.encode({
    seqid: '1',
    logid: '998877',
    headers: [{ key: 'compress_type', value: 'gzip' }],
    payload_type: 'msg',
    payload: gz,
  }).finish();

  const decoded = codec.decodePushFrame(frameBytes);
  assert.equal(decoded.compressed, true);
  assert.equal(decoded.logid, '998877');
  assert.equal(decoded.response.needAck, true);
  assert.equal(decoded.response.cursor, 'cur_abc');
  assert.equal(decoded.response.routeParams.wrss, 'sg1');

  const norm = codec.normalizeImMessages(decoded.response.messages);
  assert.equal(norm.viewerCount, 64);
  assert.equal(norm.totalLikes, 420);
  assert.equal(norm.events.length, 7);
  assert.equal(norm.events[0].kind, 'chat');
  assert.equal(norm.events[0].text, 'gas mabar minecraft!');
  assert.equal(norm.events[0].avatarUrl, 'https://p16-sign-sg.tiktokcdn.com/raka.webp');
  assert.equal(norm.events[0].isFollower, true);
  assert.equal(norm.events[0].badgeLevel, 21);
  assert.equal(norm.events[0].fanTier, 'IV');
  assert.equal(norm.events[1].kind, 'gift');
  assert.equal(norm.events[1].giftName, 'Rose');
  assert.equal(norm.events[1].giftIcon, 'https://p16-sign-sg.tiktokcdn.com/rose.png');
  assert.equal(norm.events[1].count, 5);
  assert.equal(norm.events[1].diamonds, 5);
  assert.equal(norm.events[2].kind, 'follow');
  assert.equal(norm.events[3].kind, 'share');
  assert.equal(norm.events[4].kind, 'like');
  assert.equal(norm.events[5].kind, 'join');
  assert.equal(norm.events[6].kind, 'subscribe');
  assert.equal(norm.events[6].text, 'subscribed (3 months)');

  const ack = codec.decodePushFrame(codec.encodeAckFrame('998877', 'ext_xyz'));
  assert.equal(ack.payloadType, 'ack');
  assert.equal(ack.logid, '998877');
  const hb = codec.decodePushFrame(codec.encodeHeartbeatFrame());
  assert.equal(hb.payloadType, 'hb');

  const fetchUrl = buildImFetchUrl({ roomId: '750123', deviceId: 'dev1', cursor: 'c1' });
  assert.ok(fetchUrl.includes('/webcast/im/fetch/'));
  assert.ok(fetchUrl.includes('room_id=750123'));
  assert.ok(fetchUrl.includes('identity=anchor'));
  assert.ok(fetchUrl.includes('resp_content_type=protobuf'));

  const wsUrl = buildImWebSocketUrl({
    pushServer: 'wss://webcast-ws.tiktokv.com/webcast/im/push/',
    routeParams: { wrss: 'sg1' },
    roomId: '750123',
    cursor: 'c1',
  });
  assert.ok(wsUrl.startsWith('wss://webcast-ws.tiktokv.com/webcast/im/push/?'));
  assert.ok(wsUrl.includes('compress=gzip'));
  assert.ok(wsUrl.includes('wrss=sg1'));

  const chatBody = buildRoomChatPayload({ roomId: '750123', content: 'halo guys', nowMs: 1765000009999 });
  assert.deepEqual(chatBody, {
    room_id: '750123',
    content: 'halo guys',
    client_start_timestamp_millisecond: 1765000009999,
  });
});

test('selectPreferredImageUrl prefers JPEG/PNG over WebP/HEIC and preserves signed CDN query parameters verbatim', () => {
  const thumb = {
    url_list: [
      'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.heic?x-expires=179&x-signature=sig1',
      'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.webp?x-expires=179&x-signature=sig2',
      'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.jpeg?x-expires=179&x-signature=sig3',
    ],
  };
  assert.equal(
    selectPreferredImageUrl(thumb),
    'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.jpeg?x-expires=179&x-signature=sig3'
  );
  assert.deepEqual(collectOrderedImageUrls(thumb), [
    'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.jpeg?x-expires=179&x-signature=sig3',
    'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.webp?x-expires=179&x-signature=sig2',
    'https://p16-sign-sg.tiktokcdn.com/avt/abc~tplv-tiktokx-cropcenter:100:100.heic?x-expires=179&x-signature=sig1',
  ]);

  // Falls back cleanly to avatar_large if thumb/medium are absent
  const largeOnly = {
    url_list: ['https://p16-sign-sg.tiktokcdn.com/avt/large.webp?x-signature=sig4'],
  };
  assert.equal(
    selectPreferredImageUrl(null, undefined, largeOnly),
    'https://p16-sign-sg.tiktokcdn.com/avt/large.webp?x-signature=sig4'
  );

  // Magic-byte validation accepts PNG, JPEG, and WebP while rejecting HTML/403 text
  assert.equal(
    isSupportedRawAvatarBuffer(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0])),
    true
  );
  assert.equal(
    isSupportedRawAvatarBuffer(Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1])),
    true
  );
  assert.equal(
    isSupportedRawAvatarBuffer(Buffer.from('RIFF\x24\x00\x00\x00WEBPVP8 ', 'latin1')),
    true
  );
  assert.equal(isSupportedRawAvatarBuffer(Buffer.from('<html>403 Forbidden</html>', 'utf8')), false);

  // detectAvatarImageMime distinguishes PNG, JPEG, WebP, GIF, BMP, AVIF, and HEIC headers
  assert.equal(
    detectAvatarImageMime(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0])),
    'image/png'
  );
  assert.equal(
    detectAvatarImageMime(Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1])),
    'image/jpeg'
  );
  assert.equal(
    detectAvatarImageMime(Buffer.from('RIFF\x24\x00\x00\x00WEBPVP8X', 'latin1')),
    'image/webp'
  );
  assert.equal(
    detectAvatarImageMime(Buffer.from('GIF89a\x01\x00\x01\x00\x00\x00', 'latin1')),
    'image/gif'
  );
  assert.equal(
    detectAvatarImageMime(Buffer.from('BM\x36\x00\x00\x00\x00\x00\x00\x00\x36\x00', 'latin1')),
    'image/bmp'
  );
  assert.equal(
    detectAvatarImageMime(Buffer.from('\x00\x00\x00\x1cftypavif\x00\x00\x00\x00avifmif1', 'latin1')),
    'image/avif'
  );
  assert.equal(
    detectAvatarImageMime(Buffer.from('\x00\x00\x00\x1cftypheic\x00\x00\x00\x00mif1heic', 'latin1')),
    'image/heic'
  );
  assert.equal(detectAvatarImageMime(Buffer.from('<html>403 Forbidden</html>', 'utf8')), '');

  // http:// URLs upgrade to https://, urlListList is accepted, AVIF ranks above HEIC, cap is 6
  const mixed = collectOrderedImageUrls(
    {
      urlListList: [
        'http://p16-sign-sg.tiktokcdn.com/avt/a.heic?sig=1',
        'http://p16-sign-sg.tiktokcdn.com/avt/b.avif?sig=2',
        'https://p16-sign-sg.tiktokcdn.com/avt/c.webp?sig=3',
        'https://p16-sign-sg.tiktokcdn.com/avt/d.jpeg?sig=4',
        'https://p16-sign-sg.tiktokcdn.com/avt/e.png?sig=5',
        'https://p16-sign-sg.tiktokcdn.com/avt/f.gif?sig=6',
        'https://p16-sign-sg.tiktokcdn.com/avt/g.heic?sig=7',
      ],
    }
  );
  assert.equal(mixed.length, 6);
  assert.equal(mixed[0], 'https://p16-sign-sg.tiktokcdn.com/avt/d.jpeg?sig=4');
  assert.equal(mixed[1], 'https://p16-sign-sg.tiktokcdn.com/avt/e.png?sig=5');
  assert.equal(mixed[2], 'https://p16-sign-sg.tiktokcdn.com/avt/c.webp?sig=3');
  assert.equal(mixed[3], 'https://p16-sign-sg.tiktokcdn.com/avt/f.gif?sig=6');
  assert.equal(mixed[4], 'https://p16-sign-sg.tiktokcdn.com/avt/b.avif?sig=2');
  assert.equal(mixed[5], 'https://p16-sign-sg.tiktokcdn.com/avt/a.heic?sig=1');
});

test('catalog uses the current room, retains distinct same-name Gifts and drops duplicate IDs', async () => {
  const createHandlers = require('../app/rpc/feed');
  const roomId = '7634219819388228373';
  const url = 'https://p16-webcast.tiktokcdn.com/new.webp';
  const handlers = createHandlers({selectPreferredImageUrl, state: {webcastBaseUrl: 'https://webcast.tiktokv.com'},
    ttFetchJson: async (endpoint) => {
      assert.equal(endpoint, `https://webcast.tiktokv.com/webcast/gift/list/?room_id=${roomId}`);
      return {status_code:0, data:{gifts:[{id:1,name:'Same',diamond_count:20},
        {id_str:'300000', name:'Same',diamond_count:2,image:{url_list:[url]}},
        {id:1,name:'Repeat'}, null]}};
    }});
  assert.deepEqual(await handlers['webcast.getGifts']({roomId}),[
    {id:'300000',name:'Same',coins:2,icon:url},{id:'1',name:'Same',coins:20,icon:''}]);
});

test('im.fetchAvatar decodes AVIF/WebP via offscreen Chromium canvas fallback and redacts failure warnings', async () => {
  const avifBuf = Buffer.from('\x00\x00\x00\x1cftypavif\x00\x00\x00\x00avifmif1', 'latin1');
  const expectedPngB64 = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).toString('base64');
  let winCreates = 0;
  let execCalls = 0;

  class MockBrowserWindow {
    constructor() {
      winCreates += 1;
      this.destroyed = false;
      this.loadedUrl = '';
      this.webContents = {
        setWindowOpenHandler() {},
        on() {},
        executeJavaScript: async (script) => {
          execCalls += 1;
          assert.ok(script.includes('image/avif'));
          return expectedPngB64;
        },
      };
    }
    isDestroyed() {
      return this.destroyed;
    }
    on() {}
    async loadURL(url) {
      this.loadedUrl = url;
    }
    destroy() {
      this.destroyed = true;
    }
  }

  const warnings = [];
  const state = {};
  const handlers = createFeedRpcHandlers({
    BrowserWindow: MockBrowserWindow,
    buildRoomChatPayload,
    detectAvatarImageMime,
    fetchRawHttpsBinary: async (url) => {
      if (url.includes('fail.avif')) {
        return { status: 403, bodyBuffer: Buffer.from('Forbidden') };
      }
      return { status: 200, bodyBuffer: avifBuf };
    },
    fetchRawCdnBinary: async () => ({ status: 403, bodyBuffer: Buffer.from('Forbidden') }),
    isSupportedRawAvatarBuffer,
    liveIm: { start: async () => ({ ok: true }), stop() {} },
    nativeImage: { createFromBuffer: () => ({ isEmpty: () => true }) },
    redactUrl,
    sendEvent: (evt, data) => warnings.push({ evt, data }),
    state,
    ttFetchJson: async () => ({ status_code: 0 }),
  });

  const okRes = await handlers['im.fetchAvatar']({
    url: 'http://p16-sign-sg.tiktokcdn.com/avt/viewer.avif?x-signature=secret123',
  });
  assert.equal(okRes.ok, true);
  assert.equal(okRes.pngBase64, expectedPngB64);
  assert.equal(winCreates, 1);
  assert.equal(execCalls, 1);

  // Second request for the same URL hits in-memory avatarCache without re-invoking Chromium
  const cachedRes = await handlers['im.fetchAvatar']({
    url: 'https://p16-sign-sg.tiktokcdn.com/avt/viewer.avif?x-signature=secret123',
  });
  assert.equal(cachedRes.ok, true);
  assert.equal(cachedRes.pngBase64, expectedPngB64);
  assert.equal(execCalls, 1);

  // Failed request emits redacted bridge.warn without leaking query string tokens
  const failRes = await handlers['im.fetchAvatar']({
    url: 'https://p16-sign-sg.tiktokcdn.com/avt/fail.avif?x-signature=topsecret',
  });
  assert.equal(failRes.ok, false);
  assert.equal(warnings.length, 1);
  assert.equal(warnings[0].evt, 'bridge.warn');
  assert.equal(warnings[0].data.url, 'https://p16-sign-sg.tiktokcdn.com/avt/fail.avif');
  assert.ok(!warnings[0].data.url.includes('topsecret'));
});

// The six normalisers, and the fallback that keeps the seventh from being lost.

import assert from 'node:assert/strict';
import test from 'node:test';

import { create, toBinary } from '@bufbuild/protobuf';
import { EVENT, METHOD, decodeEvent, decodeUser, label, safeCount } from '../dist/events.js';
import { UserSchema } from '../dist/gen/webcast/model/base/user_2_pb.js';
import { GiftSchema } from '../dist/gen/webcast/model/color_group_pb.js';
import {
  WebcastChatMessageSchema,
  WebcastGiftMessageSchema,
  WebcastRoomUserSeqMessageSchema,
} from '../dist/gen/webcast/model/message/messages_pb.js';

const USER_ID = 6810000000000000123n;

test('count conversion clamps overflow and normalizes negatives', () => {
  assert.equal(safeCount(9007199254740993n), Number.MAX_SAFE_INTEGER);
  assert.equal(safeCount(-1n), 0);
  assert.equal(safeCount(42n), 42);
});

test('a chat message carries its user and its text', () => {
  const event = decodeEvent(
    METHOD.chat,
    toBinary(WebcastChatMessageSchema, create(WebcastChatMessageSchema, {
      user: user('someone', 'Some One'),
      content: 'hola',
    })),
  );
  assert.equal(event.type, EVENT.chat);
  assert.equal(event.comment, 'hola');
  assert.equal(event.user.uniqueId, 'someone');
  assert.equal(event.user.nickname, 'Some One');
  assert.equal(event.user.userId, USER_ID.toString());
});

test('a gift reads its detail block when there is one', () => {
  const event = decodeEvent(
    METHOD.gift,
    toBinary(WebcastGiftMessageSchema, create(WebcastGiftMessageSchema, {
      giftId: 5655n,
      repeatCount: 3,
      user: user('someone'),
      repeatEnd: 1,
      gift: create(GiftSchema, { id: 5655n, diamondCount: 1, name: 'Rose' }),
    })),
  );
  if (event.type !== EVENT.gift) assert.fail(`expected gift, got ${event.type}`);
  assert.equal(event.giftId, '5655');
  assert.equal(event.giftName, 'Rose');
  assert.equal(event.diamondCount, 1);
  assert.equal(event.repeatCount, 3);
  assert.equal(event.repeatEnd, true);
});

// Every repeat of a streak omits the detail block, so a gift with no name is normal, not broken —
// the client fills it in from the room's gift table.
test('a gift without a detail block still decodes', () => {
  const event = decodeEvent(
    METHOD.gift,
    toBinary(WebcastGiftMessageSchema, create(WebcastGiftMessageSchema, {
      giftId: 5655n,
      user: user('someone'),
    })),
  );
  if (event.type !== EVENT.gift) assert.fail(`expected gift, got ${event.type}`);
  assert.equal(event.giftId, '5655');
  assert.equal(event.giftName, '');
  assert.equal(event.diamondCount, 0);
  assert.equal(event.repeatEnd, false);
});

test('viewer counts come off the room-user message', () => {
  const event = decodeEvent(
    METHOD.roomUser,
    toBinary(WebcastRoomUserSeqMessageSchema, create(WebcastRoomUserSeqMessageSchema, {
      total: 35075n,
      popularity: 41n,
    })),
  );
  assert.equal(event.type, EVENT.roomUser);
  assert.equal(event.viewers, 35075);
  assert.equal(event.popularity, 41);
});

// The room sends dozens of methods this package does not model — link-mic state, gift-panel
// updates. They must arrive whole rather than be dropped, so a caller can decode one without
// waiting for this file to grow.
test('an unmodelled method keeps its bytes', () => {
  const payload = Uint8Array.from([1, 2, 3]);
  const event = decodeEvent('WebcastLinkMicMethod', payload);
  assert.equal(event.type, EVENT.unknown);
  assert.equal(event.method, 'WebcastLinkMicMethod');
  assert.deepEqual([...event.payload], [1, 2, 3]);
});

test('a payload that cannot be read degrades instead of throwing', () => {
  const event = decodeEvent(METHOD.chat, Uint8Array.from([0x0a, 0xff]));
  assert.ok(event.type === EVENT.chat || event.type === EVENT.unknown);
});

test('a missing user is a blank user, not a crash', () => {
  const event = decodeEvent(
    METHOD.chat,
    toBinary(WebcastChatMessageSchema, create(WebcastChatMessageSchema, { content: 'orphan comment' })),
  );
  if (event.type !== EVENT.chat) assert.fail(`expected chat, got ${event.type}`);
  assert.equal(event.user.uniqueId, '');
  assert.equal(label(event.user), 'unknown');
  assert.deepEqual(decodeUser(), { userId: '0', nickname: '', uniqueId: '', secUid: '' });
});

function user(uniqueId: string, nickname = '') {
  return create(UserSchema, { id: USER_ID, nickname, displayId: uniqueId });
}


test('prototype property names are unknown methods and preserve their exact payload', () => {
  const payload = Uint8Array.from([8, 1]);
  for (const method of ['constructor', 'toString', '__proto__', 'hasOwnProperty']) {
    const event = decodeEvent(method, payload);
    assert.equal(event.type, 'unknown');
    if (event.type === 'unknown') { assert.equal(event.method, method); assert.equal(event.payload, payload); }
  }
});

import { validateJson } from '../dist/json-validation.js';
import { GiftEventSchema } from '../dist/gen/json/public/gift-event.js';

test('gift effects keep large IDs, bounded lists and valid resource URLs', () => {
  const gift = create(WebcastGiftMessageSchema, {
    giftId: 123n, colorId: 2n,
    gift: { primaryEffectId: 12n, colorInfos: [{ colorId: 2n, colorEffectId: USER_ID }] },
    trayDisplayText: { pieces: [{ stringValue: 'hello' }, { stringValue: '!' }] },
    trayInfo: { trayDynamicImg: { urlList: ['file:///tmp/test', 'https://example.org/tray'] } },
    asset: {
      resourceUrl: { urlList: ['https://u:p@example.org/path'] },
      md5: 'invalid', size: USER_ID,
      videoResourceList: Array.from({ length: 10 }, () => ({ videoTypeName: 'example' })),
    },
    assetBundle: { prefabBundle: { prefabEffectIds: Array(40).fill(USER_ID) } },
    giftEffect: {},
  });
  const event = decodeEvent(METHOD.gift, toBinary(WebcastGiftMessageSchema, gift));
  if (event.type !== EVENT.gift) assert.fail('gift decode failed');
  assert.equal(event.colorEffectId, String(USER_ID));
  assert.equal(event.trayDisplayText, 'hello!');
  assert.equal(event.tray?.trayDynamicImgUrl, 'https://example.org/tray');
  assert.equal(Object.hasOwn(event.giftAsset!, 'md5'), false);
  assert.equal(Object.hasOwn(event.giftAsset!, 'resourceUrl'), false);
  assert.equal(event.giftAsset?.size, String(USER_ID));
  assert.equal(event.giftAsset?.videoResources?.length, 8);
  assert.equal(event.assetBundle?.prefabEffectIds?.length, 32);
  assert.equal(event.assetBundle?.prefabEffectIdCount, 40);
  assert.equal(validateJson(event, GiftEventSchema, 'gift'), event);
});

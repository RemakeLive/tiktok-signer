import assert from 'node:assert/strict';
import test from 'node:test';
import { decodeWebcastEvent, webcastMethods, decodeEvent } from '../dist/index.js';

test('all registered room methods decode, including the Digg alias', () => {
  assert.equal(webcastMethods.length, 92);
  for (const method of webcastMethods) {
    const decoded = decodeWebcastEvent(method, new Uint8Array());
    assert.equal(decoded?.method, method);
    const name = method === 'WebcastDiggMessage' ? 'WebcastLikeMessage' : method;
    assert.equal(decoded?.message.$typeName.split('.').at(-1), name);
    assert.equal(decodeWebcastEvent(method, Uint8Array.of(0x80)), undefined);
  }
  assert.equal(decodeEvent('WebcastDiggMessage', new Uint8Array()).type, 'like');
});

test('the Studio decoder preserves typed fields and rejects non-events', () => {
  const tray = decodeWebcastEvent('WebcastCommentTrayMessage', Uint8Array.of(18, 2, 104, 105, 32, 42));
  assert.equal(tray?.message.content, 'hi');
  assert.equal(tray?.message.count, 42n);
  for (const method of ['constructor', '__proto__', 'WebcastPushFrame', 'WebcastImEnterRoomMessage', 'WebcastUnknown']) {
    assert.equal(decodeWebcastEvent(method, new Uint8Array()), undefined);
  }
  assert.equal(decodeWebcastEvent('WebcastChatMessage', new Uint8Array(1024 * 1024 + 1)), undefined);
});

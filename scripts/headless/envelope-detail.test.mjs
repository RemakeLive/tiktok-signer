import test from 'node:test';
import assert from 'node:assert/strict';
import { checkDetail } from './envelope-detail.mjs';

const input = { room: '123', envelope: '456', idc: 'test', cookie: 'ttwid=private' };

test('one fixed viewer detail request returns only known field names', async () => {
  let calls = 0;
  const result = await checkDetail(input, async (url, init) => {
    calls++;
    assert.equal(new URL(url).origin, 'https://webcast.tiktok.com');
    assert.equal(new URL(url).pathname, '/webcast/envelope/detail/');
    assert.equal(init.redirect, 'error');
    assert.equal(init.method, 'POST');
    assert.equal(init.body.toString(), 'envelope_id=456&envelope_idc=test&room_id=123');
    return Response.json({ status_code: 0, data: { quiz_info: { private: 'text' }, secret: 'secret' } });
  });
  assert.equal(calls, 1);
  assert.deepEqual(result, { outcome: 'detail-observed', fields: ['quiz_info'] });
});

test('invalid input stays offline and failures never leak data or retry', async () => {
  let calls = 0;
  for (const invalid of [{ cookie: 'other=value' }, { idc: undefined }, { envelope: '1&2' }]) {
    assert.equal((await checkDetail({ ...input, ...invalid }, () => { calls++; })).outcome, 'invalid-input');
  }
  assert.equal(calls, 0);
  for (const [response, outcome] of [
    [new Response('private', { status: 403 }), 'http-error'],
    [Response.json({ status_code: 1, message: 'private' }), 'refused'],
    [Response.json({ status_code: 0, data: { gift_infos: [] } }), 'inconclusive'],
    [new Response(''), 'empty'], [new Response('private'), 'unrecognized'],
    [new Response('x'.repeat(262145)), 'too-large'], [null, 'transport-error'],
  ]) {
    calls = 0;
    const result = await checkDetail(input, async () => {
      calls++;
      if (!response) throw Error('private');
      return response;
    });
    assert.equal(result.outcome, outcome);
    assert.equal(calls, 1);
    assert.ok(!JSON.stringify(result).includes('private'));
  }
});

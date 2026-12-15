// Manual, read-only check of one envelope already visible to the operator.
// The Studio form is a hypothesis for the web viewer. Never claim a reward.
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

const endpoint = 'https://webcast.tiktok.com/webcast/envelope/detail/?aid=1988&app_language=en&device_platform=web';
const limit = 256 * 1024;

export async function checkDetail({ room, envelope, idc, cookie }, request = fetch) {
  if (![room, envelope].every(id => typeof id === 'string' && /^[1-9]\d{0,19}$/.test(id))
      || typeof idc !== 'string' || !/^[a-z0-9_-]{1,32}$/i.test(idc)
      || typeof cookie !== 'string' || cookie.length > 16384 || /[\r\n]/.test(cookie)
      || !/(?:^|;\s*)ttwid=[^;\s]+/.test(cookie)) {
    return { outcome: 'invalid-input' };
  }
  try {
    const response = await request(endpoint, {
      method: 'POST', redirect: 'error', signal: AbortSignal.timeout(10000),
      headers: { cookie, origin: 'https://www.tiktok.com', referer: 'https://www.tiktok.com/' },
      body: new URLSearchParams({ envelope_id: envelope, envelope_idc: idc, room_id: room }),
    });
    if (!response.ok) {
      await response.body?.cancel();
      return { outcome: 'http-error', http: response.status };
    }
    if (!response.body) return { outcome: 'empty' };
    const chunks = [];
    let size = 0;
    for await (const chunk of response.body) {
      size += chunk.length;
      if (size > limit) return { outcome: 'too-large' };
      chunks.push(chunk);
    }
    if (!size) return { outcome: 'empty' };
    const payload = JSON.parse(Buffer.concat(chunks).toString('utf8'));
    if (!Number.isInteger(payload?.status_code)) return { outcome: 'unrecognized' };
    if (payload.status_code !== 0) return { outcome: 'refused' };
    const fields = ['envelope_info', 'reward_pool', 'gift_infos', 'quiz_info']
      .filter(key => payload.data?.[key] != null && typeof payload.data[key] === 'object'
        && Object.keys(payload.data[key]).length > 0);
    return { outcome: fields.length ? 'detail-observed' : 'inconclusive', fields };
  } catch (error) {
    return { outcome: error instanceof SyntaxError ? 'unrecognized' : 'transport-error' };
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { TTL_SESSION_FILE, TTL_ROOM_ID, TTL_ENVELOPE_ID, TTL_ENVELOPE_IDC } = process.env;
  if (process.argv.length !== 3 || process.argv[2] !== '--live' || !TTL_SESSION_FILE) {
    console.error('Requires --live and TTL_SESSION_FILE, TTL_ROOM_ID, TTL_ENVELOPE_ID, TTL_ENVELOPE_IDC');
    process.exitCode = 2;
  } else {
    const cookie = await readFile(TTL_SESSION_FILE, 'utf8').then(value => value.trim(), () => '');
    const result = await checkDetail({ room: TTL_ROOM_ID, envelope: TTL_ENVELOPE_ID, idc: TTL_ENVELOPE_IDC, cookie });
    console.log(JSON.stringify({ checked: new Date().toISOString(), ...result }));
    if (result.outcome !== 'detail-observed') process.exitCode = 1;
  }
}

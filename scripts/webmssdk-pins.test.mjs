import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { preparePins } from './webmssdk-pins.mjs';

test('all runtime pins match the reviewed identity', async () => {
  const { bundle } = JSON.parse(await readFile('fixtures/research/webmssdk-identity-1.0.0.388.json', 'utf8'));
  const pins = await preparePins(bundle.endpoint, bundle.sha256, '1.0.0.388');
  assert.equal(pins.length, 5);
  for (const pin of pins) assert.equal(pin.changed, false, pin.file);
});

test('rotation prepares all runtime pins without writing to the checkout', async () => {
  const digest = 'a'.repeat(64);
  const url = 'https://example.org/new.js';
  const pins = await preparePins(url, digest, '2.0.0.999');
  for (const pin of pins) {
    assert.ok(pin.changed && pin.updated.includes(digest));
    if (!pin.file.endsWith('.rs')) assert.ok(pin.updated.includes(url));
  }
  await assert.rejects(preparePins("https://example.org/'", digest, '2.0.0.999'), /HTTPS/);
});

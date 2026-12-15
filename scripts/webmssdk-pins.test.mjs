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

test('pinned downloads reject overrides and changed bytes before writing', async () => {
  const { spawnSync } = await import('node:child_process');
  const mock = 'globalThis.fetch = async () => new Response("changed bundle");';
  for (const [options, expected] of [
    [[], /requires only --output/],
    [['--output', 'ignored.js', '--write'], /cannot update a pin/],
    [['--output', 'ignored.js', '--url', 'https://example.org/'], /cannot update a pin/],
    [['--output', 'ignored.js'], /sha256 mismatch/],
  ]) {
    const child = spawnSync(process.execPath, [
      '--import', 'data:text/javascript,' + encodeURIComponent(mock),
      'scripts/update-webmssdk.mjs', '--download-pinned', ...options,
    ], { encoding: 'utf8' });
    assert.equal(child.status, 1);
    assert.match(child.stderr, expected);
  }
});

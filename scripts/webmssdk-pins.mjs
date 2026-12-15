// Prepare each runtime pin before updating any checked-in files.
import { readFile } from 'node:fs/promises';
import path from 'node:path';

const targets = [
  'packages/cloudflare-signer/src/signer.ts',
  'packages/tiktok-live/src/signer.ts',
  'crates/ttl-sign-core/src/lib.rs',
  'sdk/java/live-jvm-signer/src/main/java/io/github/nglmercer/tiktoklive/SigningBundleManager.java',
  'android/app/src/main/java/dev/nglmercer/tiktools/core/network/BundleFetch.kt',
];

const patterns = {
  '.ts': {
    digest: /(export const BUNDLE_SHA256 = ')[a-f0-9]{64}(?=';)/g,
    url: /(export const BUNDLE_URL =\s*')[^']+(?=';)/g,
  },
  '.rs': {
    digest: /(pub const PINNED_BUNDLE_SHA256: &str =\s*")[a-f0-9]{64}(?=";)/g,
  },
  '.java': {
    digest: /(public static final String SHA256 =\s*")[a-f0-9]{64}(?=";)/g,
    url: /(public static final URI SOURCE =\s*URI\.create\(\s*")[^"]+(?="\);)/g,
    version: /(public static final String VERSION = ")[0-9.]+(?=";)/g,
  },
  '.kt': {
    digest: /(const val BUNDLE_SHA256 = ")[a-f0-9]{64}(?=")/g,
    url: /(const val BUNDLE_URL =\s*")[^"]+(?=")/g,
    version: /(const val BUNDLE_VERSION = ")[0-9.]+(?=")/g,
    cache: /(const val CACHE_NAME = "webmssdk-)[0-9.]+(?=\.js")/g,
  },
};

export async function preparePins(url, digest, version, root = process.cwd()) {
  if (!/^[a-f0-9]{64}$/.test(digest)) throw new Error('invalid digest');
  if (!/^\d+(?:\.\d+){3}$/.test(version)) throw new Error('invalid version');
  if (!url.startsWith('https://') || /['"$\\\s]/.test(url)) throw new Error('expected an HTTPS bundle URL');
  const endpoint = new URL(url);
  if (endpoint.username || endpoint.password || endpoint.hash) throw new Error('invalid bundle URL');
  const values = { url, digest, version, cache: version };
  return Promise.all(targets.map(async name => {
    const file = path.resolve(root, name);
    const source = await readFile(file, 'utf8');
    let updated = source;
    for (const [key, pattern] of Object.entries(patterns[path.extname(file)])) {
      if (source.match(pattern)?.length !== 1) {
        throw new Error(`expected exactly one ${key} pin in ${name}`);
      }
      updated = updated.replace(pattern, (_, prefix) => prefix + values[key]);
    }
    return { file, updated, changed: updated !== source };
  }));
}

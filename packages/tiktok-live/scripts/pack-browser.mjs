// Run after the normal package build. Expose only portable event decoding.
import { execFileSync } from 'node:child_process';
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const output = resolve(process.argv[2] ?? 'artifacts');
const source = JSON.parse(await readFile(join(root, 'package.json'), 'utf8'));
const stage = await mkdtemp(join(tmpdir(), 'ttl-browser-'));
try {
  await mkdir(output, { recursive: true });
  const manifest = {
    name: '@remakelive/ttl-live-events',
    version: source.version,
    license: source.license,
    private: true,
    type: 'module',
    exports: {
      './events': './events.js',
      './types': './types.js',
      './gen/*': './gen/*',
    },
    dependencies: { '@bufbuild/protobuf': source.dependencies['@bufbuild/protobuf'] },
  };
  await writeFile(join(stage, 'package.json'), JSON.stringify(manifest, null, 2) + '\n');
  for (const entry of ['events.js', 'events.d.ts', 'types.js', 'types.d.ts', 'gen']) {
    await cp(join(root, 'dist', entry), join(stage, entry), { recursive: true });
  }
  const args = ['pack', '--ignore-scripts', '--pack-destination', output];
  execFileSync('npm', args, { cwd: stage, stdio: 'inherit' });
} finally {
  await rm(stage, { recursive: true, force: true });
}

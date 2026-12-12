import { ClassicLevel } from 'classic-level';
import fs from 'node:fs';
import path from 'node:path';

// Sets the OpenCode desktop theme id (and optional preload bg color) in
// Chromium localStorage (LevelDB) while the app is closed.
// Backs up the DB directory first (retaining the 2 newest backups).
// Usage: bun scripts/set-localstorage-theme.mjs [themeId]
const rawArg = process.argv[2] || 'opencode-custom-theme:ember';
const themeId = rawArg.includes(':') ? rawArg : rawArg;
const shortId = themeId.includes(':') ? themeId.split(':').pop() : themeId;

const dbPath = path.join(
  process.env.APPDATA || '',
  'ai.opencode.desktop',
  'Local Storage',
  'leveldb',
);
if (!fs.existsSync(dbPath)) {
  console.log('localstorage db not found: ' + dbPath);
  process.exit(2);
}

// Try to resolve the theme's dark background color for instant preload paint.
let bgDark = null;
const themeJsonPath = path.join(process.cwd(), 'themes', `${shortId}.json`);
if (fs.existsSync(themeJsonPath)) {
  try {
    const parsed = JSON.parse(fs.readFileSync(themeJsonPath, 'utf8'));
    if (parsed?.defs?.bg) bgDark = parsed.defs.bg;
  } catch (_) {}
}

// Create backup and keep only the 2 most recent backups.
const parentDir = path.dirname(dbPath);
const backup = dbPath + '.bak-' + Date.now();
fs.cpSync(dbPath, backup, { recursive: true });
console.log('backup: ' + backup);
try {
  const backups = fs
    .readdirSync(parentDir)
    .filter((name) => name.startsWith('leveldb.bak-'))
    .sort()
    .reverse();
  for (const stale of backups.slice(2)) {
    fs.rmSync(path.join(parentDir, stale), { recursive: true, force: true });
  }
} catch (_) {}

function makeLsKey(origin, key) {
  return Buffer.concat([
    Buffer.from(origin, 'latin1'),
    Buffer.from([0, 1]),
    Buffer.from(key, 'latin1'),
  ]);
}

const db = new ClassicLevel(dbPath, { keyEncoding: 'buffer', valueEncoding: 'buffer' });
await db.open();

let originPrefix = '_oc://renderer';
let valuePrefix = 0x01;
for await (const [k, v] of db.iterator()) {
  const s = k.toString('latin1');
  if (s.includes('opencode-theme-id')) {
    const sep = s.indexOf('\x00\x01');
    if (sep > 0) originPrefix = s.slice(0, sep);
    if (v.length > 0) valuePrefix = v[0];
  }
}

await db.put(
  makeLsKey(originPrefix, 'opencode-theme-id'),
  Buffer.concat([Buffer.from([valuePrefix]), Buffer.from(themeId, 'latin1')]),
);
if (bgDark) {
  await db.put(
    makeLsKey(originPrefix, 'opencode-theme-bg-dark'),
    Buffer.concat([Buffer.from([valuePrefix]), Buffer.from(bgDark, 'latin1')]),
  );
}
await db.close();
console.log('opencode-theme-id set to ' + themeId + (bgDark ? ` (bg-dark=${bgDark})` : ''));

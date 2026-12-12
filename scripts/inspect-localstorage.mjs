import { ClassicLevel } from 'classic-level';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

// Read-only inspection of the OpenCode desktop localStorage LevelDB.
// Copies the DB first (the live app holds its LOCK), then lists only
// keys mentioning "theme" so we can learn the exact key encoding.
const src =
  process.argv[2] ||
  path.join(process.env.APPDATA || '', 'ai.opencode.desktop', 'Local Storage', 'leveldb');
const dest = path.join(os.tmpdir(), 'opencode-ls-inspect-' + process.pid);
fs.cpSync(src, dest, { recursive: true });

const db = new ClassicLevel(dest, { keyEncoding: 'buffer', valueEncoding: 'buffer' });
await db.open();
let total = 0;
let shown = 0;
for await (const [k, v] of db.iterator()) {
  total++;
  const ks = k.toString('latin1');
  const ku16 = k.toString('utf16le');
  if (!(/theme/i.test(ks) || /theme/i.test(ku16)) || shown >= 30) continue;
  shown++;
  console.log('KEY latin1:', JSON.stringify(ks));
  console.log('  KEY u16:', JSON.stringify(ku16.slice(0, 160)));
  console.log('  VAL latin1:', JSON.stringify(v.toString('latin1').slice(0, 80)));
  console.log('  VAL u16:', JSON.stringify(v.toString('utf16le').slice(0, 80)));
}
console.log('total keys:', total, 'shown:', shown);
await db.close();
fs.rmSync(dest, { recursive: true, force: true });

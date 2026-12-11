import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
const root = resolve(import.meta.dirname, '../..');
const wav = await readFile(resolve(root, 'analysis/test-fixtures/buffered/largo.wav'));
const data = wav.subarray(wav.indexOf(Buffer.from('data')) + 8);
for (const threads of [1, 2]) {
  const child = spawn(resolve(root, 'app/src-tauri/resources/parakeet/vozbit-parakeet-worker.exe'), [
    resolve(root, 'app/src-tauri/resources/models/ultra-q8_0.gguf'),
    resolve(root, 'app/src-tauri/resources/models/silero-vad-f16.gguf'), String(threads),
  ], { env: { ...process.env, PARAKEET_DEVICE: 'cpu' }, stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  try {
    const ready = JSON.parse((await lines.next()).value); if (!ready.ready) throw Error('Not ready');
    for (const seconds of [6, 10, 12, 16]) {
      const pcm = data.subarray(0, seconds * 32000);
      const header = Buffer.alloc(4); header.writeUInt32LE(pcm.length / 2);
      const start = performance.now(); child.stdin.write(header); child.stdin.write(pcm);
      const result = JSON.parse((await lines.next()).value);
      if (result.error) throw Error(result.error);
      console.log(JSON.stringify({ threads, seconds, wall_ms: Math.round(performance.now() - start), engine_ms: result.engine_ms, text: result.text }));
    }
  } finally { child.stdin.end(); child.kill(); }
}

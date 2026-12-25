// Runs the finished module through its interface, as the client does: node tests/run_wasm.mjs module.wasm
import { readFileSync, readdirSync } from 'node:fs';
import assert from 'node:assert/strict';

const folder = new URL('data/', import.meta.url);
const module = new WebAssembly.Module(readFileSync(process.argv[2]));
assert.deepEqual(WebAssembly.Module.imports(module), [], 'a decoder may not import anything');
const wasm = new WebAssembly.Instance(module, {}).exports;
const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at >>> 0, length);

assert.equal(wasm.dp_abi(), 4);
const about = JSON.parse(new TextDecoder().decode(bytes(wasm.dp_output(), Number(wasm.dp_describe()))));
const announced = JSON.parse(readFileSync(new URL('../module.json', import.meta.url)));
assert.deepEqual(about, { readers: [], decoders: announced.decoders }, 'module.json says the same');

function put(data) {
  const at = wasm.dp_alloc(data.length);
  assert.ok(at && at % 16 === 0);
  bytes(at, data.length).set(data);
  return at;
}

function decode(name, bank, length) {
  const label = new TextEncoder().encode(name);
  const [a, b, c] = [put(label), put(bank), put(new Uint8Array(length).fill(1))];
  const result = Number(wasm.dp_decode(a, label.length, b, bank.length, c, length));
  const out = bytes(c, length).slice();
  wasm.dp_free(a, label.length);
  wasm.dp_free(b, bank.length);
  wasm.dp_free(c, length);
  return { result, out };
}

let count = 0;
for (const file of readdirSync(folder).filter(file => file.endsWith('.fsb'))) {
  const bank = readFileSync(new URL(file, folder));
  const pcm = readFileSync(new URL(file.replace('.fsb', '.pcm'), folder));
  const { result, out } = decode('fsb5', bank, pcm.length);
  assert.equal(result, pcm.length, file);
  const [ours, theirs] = [out.buffer, new Uint8Array(pcm).buffer].map(buffer => new Int16Array(buffer));
  const worst = ours.reduce((most, value, i) => Math.max(most, Math.abs(value - theirs[i])), 0);
  assert.ok(worst <= 64, `${file}: off by ${worst}`);
  const refused = decode('fsb5', bank, pcm.length - 2);
  assert.equal(refused.result, -5);
  assert.ok(refused.out.every(value => value === 0), 'zeros after a refusal');
  assert.equal(decode('other', bank, pcm.length).result, -2);
  count++;
}
const before = wasm.memory.buffer.byteLength;
const bank = readFileSync(new URL('vorbis-2-44100-10.fsb', folder));
for (let i = 0; i < 200; i++) decode('fsb5', bank, 44168);
assert.equal(wasm.memory.buffer.byteLength, before, 'all memory comes back');
console.log(`${count} banks decoded, memory ${before / 65536} pages`);

// Vigil's own d-scan analysis and link code (crates/share-wasm, compiled to WebAssembly), run
// here in the browser. Loaded only when somebody pastes something.

let ready;

async function load() {
  const r = await fetch("vigil.wasm");
  if (!r.ok) throw new Error("vigil.wasm is missing");
  return start(await r.arrayBuffer());
}

/** An `ask(request) → answer` from the WebAssembly file's bytes. */
export async function start(bytes) {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const { memory, take, give, ask } = instance.exports;
  return (request) => {
    const text = new TextEncoder().encode(JSON.stringify(request));
    const at = take(text.length);
    new Uint8Array(memory.buffer, at, text.length).set(text);
    const packed = BigInt.asUintN(64, ask(at, text.length));
    give(at, text.length);
    const [out, n] = [Number(packed >> 32n), Number(packed & 0xffffffffn)];
    const answer = JSON.parse(new TextDecoder().decode(new Uint8Array(memory.buffer, out, n)));
    give(out, n);
    if (answer.error) throw new Error(answer.error);
    return answer;
  };
}

export function engine() {
  ready ??= load().catch((e) => {
    ready = undefined;
    throw e;
  });
  return ready;
}

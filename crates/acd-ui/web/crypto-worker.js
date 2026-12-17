// Web Worker: runs sync encryption (acd-crypto-wasm) off the page's main thread.
import init, { crypto } from "./crypto.js";
const ready = init();
self.onmessage = async (e) => {
  const { id, op, text, pass } = e.data;
  await ready;
  self.postMessage({ id, out: crypto(op, text, pass) });
};

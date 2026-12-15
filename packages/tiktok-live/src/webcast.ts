// Full protobuf view, separate from the small stable listener JSON contracts.
import { fromBinary, type MessageShape } from '@bufbuild/protobuf';
import { webcastSchemas } from './gen/webcast/methods.js';

export type WebcastMethod = keyof typeof webcastSchemas;
export type WebcastEvent<K extends WebcastMethod = WebcastMethod> = {
  [M in K]: { method: M; message: MessageShape<(typeof webcastSchemas)[M]> }
}[K];
export const webcastMethods = Object.freeze(Object.keys(webcastSchemas) as WebcastMethod[]);

/** Decode a room payload by method, preserving bigint values and unknown fields.
 * Returns undefined for unknown names, transport records, invalid bytes and inputs over 1 MiB.
 * Keep the original payload for lossless replay.
 */
export function decodeWebcastEvent<K extends WebcastMethod>(method: K, payload: Uint8Array): WebcastEvent<K> | undefined;
export function decodeWebcastEvent(method: string, payload: Uint8Array): WebcastEvent | undefined;
export function decodeWebcastEvent(method: string, payload: Uint8Array): WebcastEvent | undefined {
  if (payload.byteLength > 1024 * 1024 || !Object.hasOwn(webcastSchemas, method)) return;
  try {
    const message = fromBinary(webcastSchemas[method as WebcastMethod], payload);
    return { method, message } as WebcastEvent;
  } catch {
    return;
  }
}

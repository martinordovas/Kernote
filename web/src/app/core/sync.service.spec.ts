import { ApiRequestError } from './api.client';
import type { OutboxEntry } from './kernote-db';
import {
  MAX_MUTATIONS_PER_PUSH,
  MAX_PUSH_BYTES,
  isRetryableSyncError,
  selectPushBatch,
} from './sync.service';

function entry(index: number, body: string): OutboxEntry {
  const id = `00000000-0000-4000-8000-${index.toString().padStart(12, '0')}`;
  return {
    key: `item:${id}`,
    token: `token-${index}`,
    entity: 'item',
    entityId: id,
    baseVersion: null,
    mutation: {
      op: 'upsert_item',
      id,
      base_version: null,
      item: { body },
    },
    queuedAt: index,
  };
}

describe('selectPushBatch', () => {
  it('caps a push at MAX_MUTATIONS_PER_PUSH entries', () => {
    const entries = Array.from({ length: MAX_MUTATIONS_PER_PUSH + 10 }, (_, index) =>
      entry(index, 'note'),
    );
    const batch = selectPushBatch(entries, 7);
    expect(batch).toHaveLength(MAX_MUTATIONS_PER_PUSH);
    expect(batch[0]).toBe(entries[0]);
    expect(selectPushBatch([], 7)).toEqual([]);
  });

  it('stops adding entries before the 1 MiB batch budget is exceeded', () => {
    const entries = Array.from({ length: 4 }, (_, index) => entry(index, 'x'.repeat(300_000)));
    expect(selectPushBatch(entries, 0)).toHaveLength(3);
  });

  it('accounts for UTF-8 encoded bytes instead of UTF-16 length', () => {
    const emojiBody = '😀'.repeat(150_000);
    expect(emojiBody.length * 2).toBeLessThan(MAX_PUSH_BYTES);
    const entries = [entry(0, emojiBody), entry(1, emojiBody)];
    expect(selectPushBatch(entries, 0)).toHaveLength(1);
  });

  it('still sends a single mutation larger than the soft byte budget', () => {
    const oversized = entry(0, 'x'.repeat(MAX_PUSH_BYTES + 100));
    const batch = selectPushBatch([oversized, entry(1, 'small')], 0);
    expect(batch).toEqual([oversized]);
  });
});

describe('isRetryableSyncError', () => {
  it('retries network, timeout, rate-limit, and server errors', () => {
    for (const status of [0, 408, 429, 500, 502, 503]) {
      expect(isRetryableSyncError(new ApiRequestError(status, 'code', 'message'))).toBe(true);
    }
  });

  it('does not automatically retry permanent client/API errors', () => {
    for (const status of [400, 401, 403, 404, 413, 415, 422]) {
      expect(isRetryableSyncError(new ApiRequestError(status, 'code', 'message'))).toBe(false);
    }
    expect(isRetryableSyncError(new Error('unexpected'))).toBe(false);
  });
});

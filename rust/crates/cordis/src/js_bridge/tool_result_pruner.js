// The native factory validates and resolves these budgets. Keep them on this
// activation's descriptor, never in the worker-wide service registry: a preset
// can mount a different policy from the root, or no pruner at all.
const nativePrunerViews = new WeakMap();
function makeToolResultPrunerProjection(descriptor) {
  const cached = nativePrunerViews.get(descriptor);
  if (cached !== undefined) return cached;
  const config = Object.freeze({ ...descriptor.config });
  const { thresholdChars, headChars, tailChars } = config;
  const marker = descriptor.marker;

  function measureContent(blocks) {
    let count = 0;
    for (const block of blocks) {
      if (block.type === 'text') for (const _point of block.text) count++;
    }
    return count;
  }

  function pruneContent(blocks) {
    const total = measureContent(blocks);
    if (total <= thresholdChars) return null;
    const end = total - tailChars;
    const result = [];
    let offset = 0;
    let marked = false;
    for (const block of blocks) {
      if (block.type !== 'text') {
        result.push(block);
        continue;
      }
      const points = Array.from(block.text);
      const next = offset + points.length;
      const insert = !marked && offset < end && next > headChars;
      const text = points.slice(0, Math.max(0, headChars - offset)).join('')
        + (insert ? marker : '') + points.slice(Math.max(0, end - offset)).join('');
      if (text.length > 0) result.push({ ...block, text });
      marked ||= insert;
      offset = next;
    }
    if (!marked) throw new Error('tool-result prune: failed to locate the removed text span');
    const after = measureContent(result);
    if (after > thresholdChars || after >= total) {
      throw new Error('tool-result prune: replacement must be smaller and within threshold');
    }
    return result;
  }

  function pruneSession(session) {
    const mirrored = mirroredSessions.has(session);
    const candidates = [];
    for (const seq of [...session.surface.nodes]) {
      const event = session.eventAt(seq);
      if (event?.type === 'tool/result') candidates.push({ seq, event });
    }
    const pruned = [];
    let charsRemoved = 0;
    for (const { seq, event } of candidates) {
      // The native tool/result derivation is the logged message. Non-mirrored
      // Session implementations own their derivation (e.g. replay adapters).
      const original = mirrored ? event.data.message : session.deriveEventMessage(event);
      const content = pruneContent(original.content);
      if (content === null) continue;
      const charsBefore = measureContent(original.content);
      const charsAfter = measureContent(content);
      const message = deepFreezeJson(structuredClone({ ...original, content }));
      session.append('compaction/prune', { shadowedRange: { start: seq, end: seq }, shadowedSeqs: [seq] });
      const replacement = session.append('tool/result', { ...event.data, message }, {
        surfaceOp: { op: 'replace', startSeq: seq, endSeq: seq }, sourceEventSeqs: [seq],
      });
      pruned.push({ originalSeq: seq, replacementSeq: replacement.seq,
        callId: event.data.message.source.callId, charsBefore, charsAfter });
      charsRemoved += charsBefore - charsAfter;
    }
    return { pruned, charsRemoved };
  }

  const service = {
    __bridgeProjection: 'toolResultPruner',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    config, measureContent, pruneContent, pruneSession,
  };
  nativePrunerViews.set(descriptor, service);
  return service;
}

// rc.4 dsh-session/{surface,known-event-types} and dsh-session-store/surface.
// The registry is shared by reference: removing a definition invalidates only
// sessions which have actually used that exact interpreter.
function registerSessionMessageProjection(projections, projection, ctx) {
  if (projections.some(item => item.type === projection.type)) {
    throw new Error(`session message projection "${projection.type}" is already registered`);
  }
  const retain = () => {
    projections.push(projection);
    return async () => {
      const index = projections.indexOf(projection);
      if (index !== -1) projections.splice(index, 1);
    };
  };
  return ctx?.effect ? ctx.effect(retain, 'sessions.registerMessageProjection()') : retain();
}

const sessionSurfaceTypes = new Set([
  'system/message', 'developer/message', 'user/message', 'assistant/message', 'tool/result',
]);
// Unknown ignorable events preserve opaque metadata; known log-only events
// must not use that escape hatch to carry a surface operation.
const sessionSurfaceKnownTypes = new Set([
  ...sessionSurfaceTypes,
  'action-cards/decision', 'agent-preset/selected', 'agent/inbox/spliced', 'approval/asked',
  'approval/decided', 'approval/policy', 'assistant/attempt', 'command/done', 'command/run',
  'compaction/end', 'compaction/prune', 'compaction/start', 'compaction/summary',
  'deliverables/presented', 'environment/change', 'feedback/message-delete', 'feedback/message-put', 'feedback/record',
  'goal/change', 'hook/invoked', 'hook/result', 'image/offload', 'job/registered', 'job/settled',
  'llm/retry', 'llm/retry-started', 'model/selection', 'permission/preset', 'plan/mode',
  'request/context', 'request/header', 'sandbox/mode', 'schedule/change',
  'session-log-deepseek/delivery-accepted', 'session/end-seed', 'session/title',
  'session/title-llm-request', 'step/end', 'step/start', 'subagent/catalog', 'subagent/descriptor',
  'subagent/model-selection-policy', 'team/member', 'team/message/delivered', 'team/message/queued',
  'team/mode', 'team/task', 'todo/write', 'tool-workflow/agent-end', 'tool-workflow/agent-start',
  'tool-workflow/run-end', 'tool-workflow/run-start', 'tool/call', 'tool/ptc-dispatch',
  'tool/ptc-dispatch-start', 'turn/end', 'turn/start', 'web/deepseek-search-llm-request',
  'working-directory/change', 'workspace-root/change', 'workspace/changes',
]);
const sessionSurfaceRecord = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const sessionSurfaceSeq = value => Number.isSafeInteger(value) && value >= 0 && !Object.is(value, -0);

function validateSessionSurfaceData({ type, data, seq }, read) {
  const subject = `session event "${type}" at seq ${seq}`;
  if (type === 'request/header') {
    if (!sessionSurfaceRecord(data)) throw new Error(`${subject} data must be an object`);
    const { header } = data;
    if (!sessionSurfaceRecord(header)) throw new Error(`${subject} header must be an object`);
    if (Object.hasOwn(header, 'system')) throw new Error(`${subject} must omit header.system; use system/message`);
    if (Array.isArray(header.tools) && !header.tools.length) throw new Error(`${subject} must omit empty tools`);
    if (sessionSurfaceRecord(header.adapterDefaults) && !Object.keys(header.adapterDefaults).length) {
      throw new Error(`${subject} must omit empty adapterDefaults`);
    }
  }
  if (!sessionSurfaceTypes.has(type)) return;
  if (type === 'tool/result') {
    if (!sessionSurfaceRecord(data)) throw new Error(`${subject} data must be an object`);
    if (data.error !== undefined && data.message?.isError !== true) {
      throw new Error(`${subject} error requires message.isError === true`);
    }
  }
  const message = type === 'user/message' ? data : data?.message;
  if (!sessionSurfaceRecord(message)) return;
  if ((type === 'developer/message') !== (message.role === 'developer')) {
    throw new Error(`${subject} developer/message and developer role must occur together`);
  }
  if (!Array.isArray(message.content)) return;
  const additions = [];
  for (const block of message.content) {
    if (block?.type !== 'tool-addition' && block?.type !== 'tool-removal') continue;
    if (message.role !== 'developer') throw new Error(`${subject} tool-change blocks require developer role`);
    if (typeof block.toolName !== 'string' || !block.toolName) throw new Error(`${subject} ${block.type} requires a nonempty toolName`);
    if (block.type === 'tool-addition') {
      if (Object.hasOwn(block, 'tool')) throw new Error(`${subject} tool-addition must omit inline tool definitions`);
      additions.push(block.toolName);
    }
  }
  if (type !== 'developer/message') return;
  const { headerSeq } = data;
  if (additions.length ? !sessionSurfaceSeq(headerSeq) : Object.hasOwn(data, 'headerSeq')) {
    throw new Error(`${subject} requires headerSeq exactly when tool additions are present`);
  }
  if (!additions.length) return;
  const header = read(headerSeq);
  if (headerSeq >= seq || header?.type !== 'request/header') {
    throw new Error('developer/message headerSeq must reference an earlier request/header');
  }
  for (const name of additions) {
    const definitions = header.data.header.tools?.filter(tool => tool.name === name) ?? [];
    if (definitions.length !== 1) throw new Error(`developer/message tool-addition "${name}" must name exactly one tool in headerSeq ${headerSeq}`);
    const [tool] = definitions;
    if (typeof tool.description !== 'string' || !sessionSurfaceRecord(tool.parameters)) {
      throw new Error(`developer/message tool-addition "${name}" requires a complete tool definition in headerSeq ${headerSeq}`);
    }
    if (Object.hasOwn(tool, 'deferLoading') && tool.deferLoading !== true) {
      throw new Error('developer/message referenced tool deferLoading must be true when present');
    }
  }
}

function sessionSurfaceOperation({ type, seq, ignorable, surfaceOp: op, sourceEventSeqs: sources }) {
  const subject = `session event "${type}"`;
  if (!sessionSurfaceTypes.has(type)) {
    if (ignorable === true && !sessionSurfaceKnownTypes.has(type)) return;
    if (op !== undefined) throw new Error(`${subject} is not surface-eligible and cannot carry surfaceOp`);
    if (sources !== undefined) throw new Error(`${subject} is not surface-eligible and cannot carry sourceEventSeqs`);
    return;
  }
  if (op === undefined) throw new Error(`${subject} is surface-eligible and requires a surfaceOp marker`);
  if (op !== 'append') {
    if (!sessionSurfaceRecord(op)) throw new Error(`${subject} carries an invalid surfaceOp`);
    if (Object.keys(op).length !== 3 || !['op', 'startSeq', 'endSeq'].every(field => Object.hasOwn(op, field))
        || op.op !== 'replace' || !sessionSurfaceSeq(op.startSeq) || !sessionSurfaceSeq(op.endSeq)) {
      throw new Error(`${subject} carries an invalid replace surfaceOp`);
    }
    if (op.startSeq >= seq || op.endSeq >= seq) throw new Error(`surface replace at seq ${seq}: startSeq and endSeq must reference earlier events`);
  }
  if (sources !== undefined) {
    if (type === 'assistant/message') throw new Error('assistant/message embeds its source stream and cannot carry sourceEventSeqs');
    if (!Array.isArray(sources)) throw new Error(`sourceEventSeqs on event at seq ${seq} must be an array when present`);
    if (!sources.length) throw new Error('sourceEventSeqs must not be empty');
    for (const source of sources) {
      if (!sessionSurfaceSeq(source)) throw new Error(`${subject} sourceEventSeqs must densely contain non-negative safe integers`);
    }
    if (new Set(sources).size !== sources.length) throw new Error('sourceEventSeqs must not contain duplicates');
    const invalid = sources.find(source => source >= seq);
    if (invalid !== undefined) throw new Error(`sourceEventSeqs must reference earlier events: ${invalid} >= current seq ${seq}`);
  }
  return op;
}

function replaceSessionSurfaceNodes(nodes, event, op, read) {
  const start = nodes.indexOf(op.startSeq);
  const end = nodes.indexOf(op.endSeq);
  if (start < 0) throw new Error(`surface replace: start seq ${op.startSeq} not found in surface`);
  if (end < 0) throw new Error(`surface replace: end seq ${op.endSeq} not found in surface`);
  if (start > end) throw new Error(`surface replace: start seq ${op.startSeq} (index ${start}) is after end seq ${op.endSeq} (index ${end})`);
  const sources = new Set(event.sourceEventSeqs);
  const missing = nodes.slice(start, end + 1).filter(seq => !sources.has(seq));
  if (missing.length) throw new Error(`surface replace: sourceEventSeqs must include every shadowed surface node; missing ${missing.join(', ')}`);
  const original = read(nodes[start]);
  if (event.type === 'tool/result') {
    if (start !== end) throw new Error('tool/result surface replacement must rewrite exactly one current node');
    if (original.type !== 'tool/result') throw new Error('tool/result surface replacement must target a current tool/result');
    const withoutContent = ({ data }) => ({ ...data, message: { ...data.message, content: null } });
    if (!sessionSurfaceEqual(withoutContent(original), withoutContent(event))) {
      throw new Error('tool/result surface replacement may change only content');
    }
  }
  if (start === 0 && original.type === 'system/message' && (event.type !== 'system/message' || end !== start)) {
    throw new Error('surface replace: node 0 holds the system prompt and may be rewritten only by a system/message over exactly that node');
  }
  nodes.splice(start, end - start + 1, event.seq);
}

function sessionSurfaceEqual(a, b) {
  if (a === b) return true;
  if (Array.isArray(a) || Array.isArray(b)) {
    return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => sessionSurfaceEqual(v, b[i]));
  }
  if (!sessionSurfaceRecord(a) || !sessionSurfaceRecord(b)) return false;
  return Object.keys(a).length === Object.keys(b).length
    && Object.keys(a).every(field => Object.hasOwn(b, field) && sessionSurfaceEqual(a[field], b[field]));
}

function makeSessionSurface(log, projections = []) {
  const state = { nodes: [], messages: new Map(), used: new Set(), replaceGeneration: 0, contentGeneration: 0 };
  function assertLive() {
    for (const projection of state.used) {
      if (!projections.includes(projection)) {
        throw new Error(`session message projection "${projection.type}" was removed or replaced; restore the session with its owning plugin`);
      }
    }
  }
  function fold(target, event, expected, read, events) {
    if (event.seq !== expected) throw new Error(`session event seq ${event.seq} is not contiguous; expected ${expected}`);
    validateSessionSurfaceData(event, read);
    const op = sessionSurfaceOperation(event);
    const projection = projections.find(item => item.type === event.type);
    if (projection) {
      const changes = projection.project(event, {
        nodes: target.nodes, baseSeq: 0, messages: target.messages,
        get events() { return events(); },
      });
      for (const [seq, message] of changes) target.messages.set(seq, message);
      target.used.add(projection);
      target.contentGeneration++;
    } else if (event.type === 'image/offload') {
      throw new Error(`session event "${event.type}" requires a message projection; load its owning plugin or supply its projection definition`);
    } else if (op === 'append') {
      target.nodes.push(event.seq);
    } else if (op) {
      replaceSessionSurfaceNodes(target.nodes, event, op, read);
      target.replaceGeneration++;
      target.contentGeneration++;
    }
  }

  // Interpreters see only the accepted prefix during restore, never a future
  // event. Build it once, not a copy of the entire log for every transition.
  const prefix = [];
  for (const event of log) {
    try {
      fold(state, event, prefix.length, seq => prefix[seq], () => prefix);
    } catch (error) {
      throw new Error(`invalid seed event at index ${prefix.length}: ${error instanceof Error ? error.message : 'invalid surface metadata'}`);
    }
    prefix.push(event);
  }

  function prepareBatch(events, isBatch = true) {
    assertLive();
    const offset = log.length;
    const read = seq => seq < offset ? log[seq] : events[seq - offset];
    // The common append-only case needs only the new positions. Replacements
    // and projections must instead see a fully folded, isolated candidate.
    const simple = events.every(event => (event.surfaceOp === undefined || event.surfaceOp === 'append')
      && !projections.some(item => item.type === event.type));
    const next = simple ? { nodes: [] } : {
      ...state, nodes: state.nodes.slice(), messages: new Map(state.messages), used: new Set(state.used),
    };
    let combined;
    // validateNext sees the accepted log; explicit batch validation also
    // supplies the candidates (including those later in the batch).
    const allEvents = () => isBatch ? (combined ??= log.concat(events)) : log;
    events.forEach((event, i) => fold(next, event, offset + i, read, allEvents));
    // Called only after storage accepted the whole batch. No plugin callback
    // may run here: a second projection failure could split log and surface.
    return () => {
      if (!simple) {
        // Keep the live nodes array stable for existing surface readers.
        state.nodes.length = 0;
        state.messages = next.messages;
        state.used = next.used;
        state.contentGeneration = next.contentGeneration;
        state.replaceGeneration = next.replaceGeneration;
      }
      for (const seq of next.nodes) state.nodes.push(seq);
    };
  }
  return {
    prepareBatch,
    get nodes() { assertLive(); return state.nodes; },
    get systemNodes() {
      assertLive();
      return state.nodes.filter(seq => log[seq].type === 'system/message')
        .map(seq => ({ seq, isEmpty: log[seq].data.message.content.length === 0 }));
    },
    get replaceGeneration() { assertLive(); return state.replaceGeneration; },
    get contentGeneration() { assertLive(); return state.contentGeneration; },
    deriveEventMessage(event) {
      assertLive();
      const projected = state.messages.get(event.seq);
      if (projected !== undefined) return projected;
      if (event.type === 'user/message') return event.data;
      if (event.type === 'tool/result') return event.data.message;
      if (!sessionSurfaceTypes.has(event.type)) return null;
      return event.data.message.content.length === 0 ? null : event.data.message;
    },
  };
}

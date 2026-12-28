// The original's projections of a chat whose packages run in the Host here, so
// that nothing registers them in the worker: rc.4's `ProjectionDefinition`s.
const hostProjections = (() => {
  const isRecord = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);
  const isCount = (value) => Number.isSafeInteger(value) && value >= 0;
  const keysOf = (value) => Object.keys(value).sort().join(',');
  const same = (left, right, ...keys) => keys.every((key) => left?.[key] === right?.[key]);

  // dsh-llm `assistantStreamFirstTokenTime`.
  function firstTokenTime(stream) {
    for (const record of stream) {
      if (record.type === 'chunk') {
        const { chunk } = record;
        if (chunk.type === 'tool-call-delta' ? chunk.argumentsDelta !== '' || chunk.name !== undefined
          : (chunk.type === 'text-delta' || chunk.type === 'reasoning-delta') && chunk.text !== '') return record.time;
        continue;
      }
      const call = record.type === 'tool-call-chunks';
      if (call && record.name !== undefined) return record.time0;
      let time = record.time0;
      for (const [index, fragment] of (call ? record.args : record.texts).entries()) {
        if (index > 0) time += record.dt[index - 1];
        if (fragment !== '') return time;
      }
    }
    return null;
  }

  // dsh-session-turn-outline `preview`.
  function preview(content, limit) {
    let text = '', unread = false;
    for (const block of content) {
      if (block.type !== 'text') continue;
      if (text.length >= limit * 2) { unread = true; break; }
      const clipped = block.text.length > limit * 2;
      const chunk = clipped ? block.text.slice(0, limit * 2) : block.text;
      text += text === '' ? chunk : ` ${chunk}`;
      if (clipped) { unread = true; break; }
    }
    const normalized = text.replace(/\s+/g, ' ').trim();
    if (normalized.length > limit - 1) return `${normalized.slice(0, limit - 1).trimEnd()}…`;
    return unread ? `${normalized}…` : normalized;
  }

  // dsh-goal `fold.ts`: a change that breaks its rules stops the fold and is named.
  const goalText = (value, field) => {
    if (typeof value !== 'string' || value.trim().length === 0 || value !== value.trim()) throw new Error(`goal change ${field} must be non-empty and normalized`);
    return value;
  };
  const goalNumber = (value, field, least) => {
    if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < least) throw new Error(`goal change ${field} must be a ${least ? 'positive' : 'non-negative'} safe integer`);
    return value;
  };
  const goalId = (value, message) => {
    if (typeof value !== 'string' || value.length === 0) throw new Error(message);
    return value;
  };
  function goalSnapshot(goal) {
    if (!isRecord(goal)) throw new Error('goal change goal must be a record');
    const id = goalId(goal.id, 'goal change goal.id must be a non-empty string');
    const objective = goalText(goal.objective, 'goal.objective');
    const { phase } = goal;
    if (!['active', 'paused', 'blocked', 'complete'].includes(phase)) throw new Error('goal change goal.phase is invalid');
    const expected = `${phase === 'blocked' ? 'blockedReason,' : ''}id,maxGoalRounds,objective,phase,revision`;
    if (keysOf(goal) !== expected) throw new Error(`goal change goal for phase ${phase} must have exactly ${expected} fields`);
    const revision = goalNumber(goal.revision, 'goal.revision', 1);
    const next = { id, revision, objective, phase, maxGoalRounds: goalNumber(goal.maxGoalRounds, 'goal.maxGoalRounds', 1) };
    if (phase !== 'blocked') return next;
    const reason = goal.blockedReason;
    if (!isRecord(reason) || keysOf(reason) !== 'code,message') throw new Error('goal change goal.blockedReason must have exactly code and message fields');
    if (typeof reason.code !== 'string' || !/^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/.test(reason.code)) throw new Error('goal change goal.blockedReason.code must be lower-kebab-case');
    return { ...next, blockedReason: { code: reason.code, message: goalText(reason.message, 'goal.blockedReason.message') } };
  }
  function nextGoal({ current, seenGoalIds }, { type, data, seq }) {
    const goal = current?.goal;
    if (type === 'user/message') {
      const { goalId: id, revision, round } = data.source;
      if (typeof id !== 'string' || id.length === 0 || ![revision, round].every((value) => Number.isSafeInteger(value) && value >= 1)) throw new Error('goal message source is invalid');
      if (goal?.phase !== 'active' || id !== goal.id || revision !== goal.revision || round !== current.roundsStarted + 1 || round > goal.maxGoalRounds) {
        throw new Error(`goal round at session event ${seq} is not the next admitted round of the active goal`);
      }
      return { current: { ...current, roundsStarted: round }, seenGoalIds };
    }
    if (!isRecord(data) || data.kind !== 'goal/change') throw new Error(`goal change at session event ${seq} has an invalid kind`);
    if (data.version !== 1) throw new Error(`unsupported goal change version ${String(data.version)}`);
    const { operation } = data;
    const follows = (ref) => {
      if (ref.id !== goal.id || ref.revision !== goal.revision + 1) throw new Error(`goal ${operation} must advance the current goal by one revision`);
    };
    if (operation === 'clear') {
      if (keysOf(data) !== 'cleared,clearedAt,kind,operation,version') throw new Error('goal clear change must have exactly cleared,clearedAt,kind,operation,version fields');
      const { cleared } = data;
      if (!isRecord(cleared) || keysOf(cleared) !== 'id,revision') throw new Error('goal clear tombstone must have exactly id and revision fields');
      goalId(cleared.id, 'goal clear tombstone id must be a non-empty string');
      goalNumber(cleared.revision, 'cleared.revision', 1);
      goalNumber(data.clearedAt, 'clearedAt', 0);
      if (goal === undefined) throw new Error('goal clear requires a current goal');
      follows(cleared);
      if (data.clearedAt < current.updatedAt) throw new Error('goal clear timestamp cannot precede the current goal update');
      return { current: null, seenGoalIds };
    }
    if (!['create', 'edit', 'pause', 'resume', 'complete', 'block'].includes(operation)) throw new Error('goal change operation is invalid');
    if (keysOf(data) !== 'createdAt,goal,kind,operation,roundsStarted,updatedAt,version') throw new Error('goal snapshot change must have exactly createdAt,goal,kind,operation,roundsStarted,updatedAt,version fields');
    const createdAt = goalNumber(data.createdAt, 'createdAt', 0), updatedAt = goalNumber(data.updatedAt, 'updatedAt', 0);
    if (updatedAt < createdAt) throw new Error('goal change updatedAt cannot precede createdAt');
    const next = goalSnapshot(data.goal);
    const roundsStarted = goalNumber(data.roundsStarted, 'roundsStarted', 0);
    if (operation === 'create') {
      if (next.revision !== 1 || next.phase !== 'active' || roundsStarted !== 0 || (goal !== undefined && goal.phase !== 'complete') || seenGoalIds.includes(next.id)) {
        throw new Error('goal create requires a fresh active revision-one goal with zero rounds');
      }
      return { current: { goal: next, roundsStarted, createdAt, updatedAt }, seenGoalIds: [...seenGoalIds, next.id] };
    }
    if (goal === undefined) throw new Error(`goal ${operation} requires a current goal`);
    follows(next);
    if (createdAt !== current.createdAt || updatedAt < current.updatedAt || roundsStarted !== current.roundsStarted) {
      throw new Error(`goal ${operation} does not preserve the current counters and timestamps`);
    }
    if (operation === 'edit') {
      if (next.phase !== goal.phase || JSON.stringify(next.blockedReason) !== JSON.stringify(goal.blockedReason)) throw new Error('goal edit cannot change phase or blocked reason');
    } else {
      if (!same(next, goal, 'objective', 'maxGoalRounds')) throw new Error(`goal ${operation} cannot change objective or maxGoalRounds`);
      const valid = {
        pause: goal.phase === 'active' && next.phase === 'paused',
        resume: goal.phase !== 'complete' && next.phase === 'active' && roundsStarted < next.maxGoalRounds,
        complete: goal.phase !== 'complete' && next.phase === 'complete',
        block: goal.phase === 'active' && next.phase === 'blocked',
      }[operation];
      if (!valid) throw new Error(`goal ${operation} has an invalid phase transition${operation === 'resume' ? ' or exhausted round budget' : ''}`);
    }
    return { current: { goal: next, roundsStarted, createdAt, updatedAt }, seenGoalIds };
  }

  // dsh-agent-team `projection.ts` and `task-graph.ts`.
  function checkTaskGraph(current, candidate) {
    const tasks = new Map(current.map((task) => [task.id, task]));
    tasks.set(candidate.id, candidate);
    for (const task of tasks.values()) {
      if (task.status === 'deleted') continue;
      const seen = new Set();
      for (const blocker of task.blockedBy) {
        if (blocker === task.id) throw new Error(`team task "${task.id}" cannot block itself`);
        if (seen.has(blocker)) throw new Error(`team task "${task.id}" repeats blocker "${blocker}"`);
        if ((tasks.get(blocker)?.status ?? 'deleted') === 'deleted') throw new Error(`blocker task "${blocker}" for "${task.id}" is missing or deleted`);
        seen.add(blocker);
      }
    }
    const visiting = new Set(), visited = new Set();
    const visit = (id) => {
      if (visiting.has(id)) throw new Error(`task dependency cycle includes "${id}"`);
      const task = tasks.get(id);
      if (visited.has(id) || task === undefined || task.status === 'deleted') return;
      visiting.add(id);
      task.blockedBy.forEach(visit);
      visiting.delete(id);
      visited.add(id);
    };
    for (const task of tasks.values()) visit(task.id);
  }
  function nextTeam(state, { type, data, seq }) {
    if (type === 'team/mode') {
      if (seq < state.inheritedEventCount) return state;
      if (typeof data?.enabled !== 'boolean') throw new Error('persisted Agent Teams team/mode payload is invalid');
      return { ...state, enabled: data.enabled };
    }
    if (state.failure !== undefined || type !== 'team/task') return state;
    if (!isRecord(data) || !isCount(data.version) || typeof data.teamId !== 'string') throw new Error('persisted Agent Teams team/task payload is invalid');
    if (data.teamId !== state.id) return state;
    if (data.version !== 2) throw new Error(`unsupported Agent Teams event version ${String(data.version)}`);
    const { task } = data;
    const number = /^task-(\d+)$/u.exec(task?.id)?.[1];
    if (!isRecord(task) || typeof task.id !== 'string' || !isCount(task.revision) || ![task.blockedBy, task.writeScopes].every(Array.isArray)
      || (number !== undefined && !Number.isSafeInteger(Number(number)))) throw new Error('persisted Agent Teams team/task payload is invalid');
    const index = state.tasks.findIndex((candidate) => candidate.id === task.id);
    const prior = state.tasks[index];
    if (prior === undefined && task.revision !== 1) throw new Error(`team task "${task.id}" must begin at revision 1`);
    if (prior !== undefined && task.revision !== prior.revision + 1) throw new Error(`team task "${task.id}" revision is not contiguous`);
    checkTaskGraph(state.tasks, task);
    const tasks = [...state.tasks];
    tasks[index < 0 ? tasks.length : index] = task;
    const nextTaskNumber = number === undefined ? state.nextTaskNumber
      : Math.max(state.nextTaskNumber, Math.min(Number(number) + 1, Number.MAX_SAFE_INTEGER));
    return { ...state, enabled: state.enabled ?? true, tasks, nextTaskNumber };
  }

  // dsh-agent-loop `foldInboxSplice`.
  function spliceInbox(state, { start, target, inserted, outcome, removedCount = 0 }) {
    const { length } = state.queues[target];
    if (!isCount(start) || start > length || !isCount(removedCount) || start + removedCount > length) throw new Error('invalid inbox splice');
    const queue = state.queues[target].slice();
    const removed = queue.splice(start, removedCount, ...inserted);
    const queues = { ...state.queues, [target]: queue };
    const ids = [...queues['next-turn'], ...queues['next-step']].map(({ id }) => id);
    const twice = ids.find((id, index) => ids.indexOf(id) !== index);
    if (twice !== undefined) throw new Error(`message "${twice}" is already pending`);
    if (removed.length === 0) return { ...state, queues };
    if (outcome !== 'canceled') return { queues, claim: { ...state.claim, pending: [...state.claim.pending, ...removed] } };
    const kept = new Set(inserted.map(({ id }) => id));
    const discarded = new Set(removed.map(({ id }) => id).filter((id) => !kept.has(id)));
    const keep = (message) => !discarded.has(message.id);
    return { queues, claim: { pending: state.claim.pending.filter(keep), interrupted: state.claim.interrupted.filter(keep) } };
  }

  // dsh-subagent `descriptorIdentity`: a damaged descriptor names nobody.
  function childIdentity({ data, seq }) {
    if (!isRecord(data) || data.version !== 3 || typeof data.provider !== 'string') return {};
    const { mode, label } = data;
    const known = ['version', 'mode', 'provider', 'label'];
    if (mode === 'continuable') known.push('agentProvider', 'agentModel', 'agentReasoningEffort', 'persona', 'toolFilter');
    else if (mode !== 'one-shot') return {};
    const texts = ['agentProvider', 'agentModel', 'agentReasoningEffort', 'persona', ...mode === 'one-shot' ? ['label'] : []];
    const lists = data.toolFilter;
    if (Object.keys(data).some((key) => !known.includes(key)) || texts.some((key) => Object.hasOwn(data, key) && typeof data[key] !== 'string')
      || (mode === 'continuable' && typeof label !== 'string')
      || (Object.hasOwn(data, 'toolFilter') && (!isRecord(lists) || !/^(allow|deny|allow,deny)$/.test(keysOf(lists))
        || !Object.values(lists).every((list) => Array.isArray(list) && list.every((item) => typeof item === 'string'))))) return {};
    return { identity: { mode, ...label === undefined ? {} : { label }, seq } };
  }

  // dsh-subagent `eventDataSchema`.
  function checkCatalogEntry(data) {
    const { version, mode, label, name } = data ?? {};
    const labelled = typeof label === 'string', unlabelled = !Object.hasOwn(data ?? {}, 'label');
    const named = typeof name === 'string' && /^[a-z][a-z0-9-]{0,31}$/u.test(name) && name !== 'lead';
    const shape = version === 3 ? named && (mode === 'continuable' ? labelled : mode === 'external' && (labelled || unlabelled))
      : version === 2 ? mode === 'external' && (labelled || unlabelled)
        : (version === 0 || version === 1) && (mode === 'continuable' ? labelled : (mode === 'one-shot' || (version === 1 && mode === 'unknown')) && (labelled || unlabelled));
    const known = ['version', 'childId', 'childCreatedAt', 'mode', 'label', ...version === 3 ? ['name'] : []];
    if (!shape || typeof data.childId !== 'string' || !isCount(data.childCreatedAt) || Object.keys(data).some((key) => !known.includes(key))) throw new Error('invalid subagent/catalog event');
    return data;
  }

  // dsh-message-feedback `itemSchema`.
  function checkFeedback(item) {
    const categories = ['task-result', 'instruction-following', 'product-interaction', 'service-stability', 'resource-cost', 'security-privacy-permission', 'other'];
    if (!isRecord(item) || typeof item.messageId !== 'string' || item.messageId === '' || !['positive', 'negative'].includes(item.rating)
      || (item.note !== undefined && (typeof item.note !== 'string' || item.note.trim() === ''))
      || (item.category !== undefined && !categories.includes(item.category))
      || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(item.version) || !isCount(item.createdAt) || !isCount(item.updatedAt) || item.updatedAt < item.createdAt) throw new Error('invalid feedback/message-put event');
    return item;
  }

  // dsh-agent-team `task-view.ts` and `teamProjectionView`: one view for as long
  // as the tasks and the mode stay the same.
  const overlaps = (left, right) => left === right || left.startsWith(`${right}/`) || right.startsWith(`${left}/`);
  function taskView({ tasks }, task) {
    const warnings = new Set();
    if (task.status === 'pending' || task.status === 'in_progress') {
      for (const other of tasks) {
        if (other.id === task.id || other.status !== 'in_progress') continue;
        if (task.writeScopes.some((left) => other.writeScopes.some((right) => overlaps(left, right)))) warnings.add(`write scopes overlap with ${other.id}`);
      }
    }
    const { id, revision, subject, description, status, blockedBy, writeScopes, ownerId, ownerName } = task;
    return {
      id, revision, subject, description, status, blockedBy, writeScopes,
      ...ownerId === undefined ? {} : { ownerId }, ...ownerName === undefined ? {} : { ownerName },
      ready: status === 'pending' && blockedBy.every((blocker) => tasks.find((candidate) => candidate.id === blocker)?.status === 'completed'),
      writeScopeWarnings: [...warnings],
    };
  }
  const teamViews = new WeakMap();
  function teamView(state) {
    const { tasks, failure } = state, enabled = state.enabled === true;
    const known = failure === undefined ? teamViews.get(tasks) : undefined;
    if (known?.enabled === enabled) return known;
    const view = {
      enabled, tasks: tasks.filter(({ status }) => status !== 'deleted').map((task) => taskView(state, task)),
      ...failure === undefined ? {} : { failure },
    };
    if (failure === undefined) teamViews.set(tasks, view);
    return view;
  }

  function catalogView({ head }) {
    const chunks = [];
    for (let chunk = head; chunk !== undefined; chunk = chunk.previous) chunks.unshift(chunk.values);
    return chunks.flat().map(({ version: _version, childId, childCreatedAt, ...rest }) => ({ id: childId, createdAt: childCreatedAt, ...rest }));
  }

  // A view made of more than the state, which only the Host has.
  const hostView = (key, ver) => (val) => hostRowsSync('sessionProjections/view', { key, row: { ver, seq: 0, val } }) ?? undefined;
  let limits;
  const itself = (state) => state;
  const UNLISTED = { summary: false };

  // Shared, since an unchanged state is the same object.
  const NOT_CONTINUABLE = { admitted: false, failedAttempt: false, ending: null };
  const TURN_STARTED = { directHuman: false, goalRounds: [] };
  const CONTINUABLE = ['RATE_LIMIT', 'SERVER', 'TIMEOUT', 'TRANSPORT', 'EMPTY_RESPONSE', 'STREAM_CLOSED', 'INVALID_TOOL_ARGUMENTS'];
  const sameSelection = (left, right) => left === right || (left !== null && right !== null && same(left, right, 'provider', 'model', 'reasoningEffort'));

  // key: [stateVersion, init(header, inheritedEventCount), apply(state, event), view(state)?, UNLISTED?]
  return {
    agentPreset: [1, (header) => header.agentPreset ?? null,
      (state, { type, data }) => type === 'agent-preset/selected' ? data.agentPreset : state, itself],
    agentPresetSelectable: [1, (header) => header.agentPreset === undefined ? 'unrecorded' : 'recorded', (state, { type }) => {
      if (state === 'started') return state;
      if (type === 'agent-preset/selected') return 'recorded';
      return type === 'turn/start' && state === 'recorded' ? 'started' : state;
    }, (state) => state !== 'started'],
    agentTeam: [7, (header, inheritedEventCount) => ({ inheritedEventCount: Number(inheritedEventCount ?? 0), id: header.id, tasks: [], nextTaskNumber: 1 }), (state, event) => {
      try {
        return nextTeam(state, event);
      } catch (error) {
        return { ...state, failure: state.failure ?? error.message };
      }
    }, teamView],
    approvalState: [1, () => ({ policy: null, turnOpen: false }), (state, { type, data }) => {
      if (type === 'approval/policy') return state.policy === data.policy ? state : { ...state, policy: data.policy };
      if (type !== 'turn/start' && type !== 'turn/end') return state;
      const turnOpen = type === 'turn/start';
      return state.turnOpen === turnOpen ? state : { ...state, turnOpen };
    }],
    compactionAnsweredRoute: [1, () => null, (state, { type, data }) => {
      if (type !== 'assistant/message') return state;
      const { provider, model } = data.message.source;
      return same(state, { provider, model }, 'provider', 'model') ? state : { provider, model };
    }],
    conversationContinuation: [4, () => NOT_CONTINUABLE, (state, { type, data, seq, surfaceOp }) => {
      switch (type) {
        case 'turn/start': return NOT_CONTINUABLE;
        case 'step/start':
        case 'assistant/message': return state.failedAttempt ? { ...state, failedAttempt: false } : state;
        case 'user/message': {
          const { source: { kind }, content: { length } } = data;
          return !state.admitted && surfaceOp === 'append' && ((kind === 'user' && length > 0) || (kind === 'retry' && length === 0))
            ? { ...state, admitted: true } : state;
        }
        case 'assistant/attempt': return state.failedAttempt ? state : { ...state, failedAttempt: true };
        case 'turn/end': return data.reason.kind === 'error' && CONTINUABLE.includes(data.reason.error.code) && state.admitted && state.failedAttempt
          ? { ...NOT_CONTINUABLE, ending: seq } : NOT_CONTINUABLE;
        default: return state;
      }
    }, ({ ending }) => ending],
    goal: [6, () => ({ current: null, seenGoalIds: [], failure: null }), (state, event) => {
      if (state.failure !== null || (event.type !== 'goal/change' && (event.type !== 'user/message' || event.data.source.kind !== 'goal'))) return state;
      try {
        return { ...nextGoal(state, event), failure: null };
      } catch (error) {
        return { ...state, failure: `goal replay failed at session event ${event.seq}: ${error.message}` };
      }
    }, ({ current }) => current],
    goalToolTurn: [1, () => null, (state, { type, data }) => {
      if (type === 'turn/start') return TURN_STARTED;
      if (type === 'turn/end') return null;
      if (type !== 'user/message' || state === null) return state;
      const { kind, goalId, revision, round } = data.source;
      if (kind === 'user') return state.directHuman ? state : { ...state, directHuman: true };
      if (kind !== 'goal' || typeof goalId !== 'string' || !Number.isFinite(revision) || !Number.isFinite(round)
        || state.goalRounds.some((seen) => same(seen, { goalId, revision, round }, 'goalId', 'revision', 'round'))) return state;
      return { ...state, goalRounds: [...state.goalRounds, { goalId, revision, round }] };
    }],
    imageLimits: [1, () => null, (state) => state, () => limits ??= hostView('imageLimits', 1)(null), UNLISTED],
    inbox: [3, () => ({ queues: { 'next-turn': [], 'next-step': [] }, claim: { pending: [], interrupted: [] } }), (state, { type, data, seq }) => {
      const { pending, interrupted } = state.claim;
      switch (type) {
        case 'agent/inbox/spliced':
          try {
            return spliceInbox(state, data);
          } catch (error) {
            throw new Error(`invalid persisted inbox splice at session seq ${seq}`, { cause: error });
          }
        case 'step/start': return pending.length === 0 ? state : { ...state, claim: { ...state.claim, pending: [] } };
        case 'turn/end': return pending.length === 0 && interrupted.length === 0 ? state
          : { ...state, claim: { pending: [], interrupted: data.reason.kind === 'interrupted' ? pending : [] } };
        case 'session/end-seed': return data.inherited !== true || (pending.length === 0 && interrupted.length === 0) ? state
          : { ...state, claim: { pending: [], interrupted: [] } };
        default: return state;
      }
    }, ({ queues }) => queues],
    messageFeedback: [1, (header) => ({ owner: header.id, items: [], targets: [] }), (state, { type, data, surfaceOp }) => {
      if (type === 'assistant/message') {
        const { id, content } = data.message;
        return surfaceOp !== 'append' || content.length === 0 || id === undefined || state.targets.includes(id) ? state
          : { ...state, targets: [...state.targets, id] };
      }
      if (type === 'feedback/message-put') {
        const item = checkFeedback(data.item);
        if (data.sessionId !== state.owner) return state;
        const items = state.items.slice(), index = items.findIndex((entry) => entry.messageId === item.messageId);
        items[index < 0 ? items.length : index] = item;
        return { ...state, items };
      }
      if (type !== 'feedback/message-delete' || data.sessionId !== state.owner) return state;
      const items = state.items.filter((entry) => entry.messageId !== data.messageId);
      return items.length === state.items.length ? state : { ...state, items };
    }],
    modelSelection: [3, () => ({ lastUsed: null, pending: null }), (state, { type, data }) => {
      if (type === 'model/selection') return sameSelection(state.pending, data) ? state : { ...state, pending: data };
      if (type !== 'request/header') return state;
      const { config: { provider, model, reasoningEffort }, adapterDefaults } = data.header;
      const lastUsed = { provider, model, ...adapterDefaults?.reasoningEffort === true || reasoningEffort === undefined ? {} : { reasoningEffort } };
      const pending = sameSelection(state.pending, lastUsed) ? null : state.pending;
      return sameSelection(state.lastUsed, lastUsed) && pending === state.pending ? state : { lastUsed, pending };
    }, ({ lastUsed, pending }) => ({ lastUsed, next: pending ?? lastUsed })],
    permissions: [2, () => ({ preset: null, sandbox: null, approval: null, seeded: false }), (state, { type, data }) => {
      switch (type) {
        case 'permission/preset': return { ...state, preset: data.preset };
        case 'sandbox/mode': return { ...state, sandbox: data.mode };
        case 'approval/policy': return { ...state, approval: data.policy };
        case 'session/end-seed': return { ...state, seeded: true };
        default: return state;
      }
    }, hostView('permissions', 2)],
    plan: [5, () => ({ active: false, wanted: null, running: null, entered: false }), (state, { type, data }) => {
      if (type === 'command/run' && data.name === 'plan') {
        return data.args === undefined ? state : { ...state, running: { commandId: data.commandId, wanted: data.args.trim() !== 'off' } };
      }
      if (type === 'command/done' && data.commandId === state.running?.commandId) {
        const { wanted } = state.running;
        return { ...state, wanted: data.kind === 'success' && wanted !== state.active ? wanted : null, running: null };
      }
      return type === 'plan/mode' ? { ...state, active: data.active, wanted: null, entered: state.entered || data.active } : state;
    }, ({ active, wanted, running }) => {
      const next = running?.wanted ?? wanted;
      return { active, pending: next !== null && next !== active };
    }],
    sandboxMode: [1, () => null, (state, { type, data }) => type === 'sandbox/mode' ? data.mode : state],
    sessionStats: [1, () => ({ turns: 0, steps: 0, llmMs: 0, toolMs: 0, ttftMs: 0, ttftSteps: 0, decodeMs: 0, decodeTokens: 0, lastTurn: null, openStep: null, pendingCalls: {} }), (state, { type, data, time }) => {
      const open = state.openStep;
      switch (type) {
        case 'step/start': return { ...state, openStep: { turn: data.turn, step: data.step, startTime: time, firstTokenTime: null } };
        case 'assistant/attempt': {
          if (open?.firstTokenTime !== null || !same(open, data, 'turn', 'step')) return state;
          const first = firstTokenTime(data.stream);
          return first === null ? state : { ...state, openStep: { ...open, firstTokenTime: first } };
        }
        case 'assistant/message': {
          if (open === null || !same(open, data, 'turn', 'step')) return state;
          const first = open.firstTokenTime ?? firstTokenTime(data.stream);
          const next = { ...state, llmMs: state.llmMs + Math.max(0, time - open.startTime), openStep: null };
          if (first === null) return next;
          next.ttftMs += Math.max(0, first - open.startTime);
          next.ttftSteps += 1;
          const tokens = data.usage?.outputTokens;
          if (Number.isFinite(tokens) && tokens >= 0) {
            next.decodeMs += Math.max(0, time - first);
            next.decodeTokens += tokens;
          }
          return next;
        }
        case 'tool/call': return { ...state, pendingCalls: { ...state.pendingCalls, [data.callId]: time } };
        case 'tool/result': {
          const { callId } = data.message.source;
          if (!Object.hasOwn(state.pendingCalls, callId)) return state;
          const { [callId]: called, ...pendingCalls } = state.pendingCalls;
          return { ...state, toolMs: state.toolMs + Math.max(0, time - called), pendingCalls };
        }
        case 'step/end': return { ...state, turns: state.turns + (state.lastTurn === data.turn ? 0 : 1), steps: state.steps + 1, lastTurn: data.turn, openStep: null };
        case 'turn/end': return Object.keys(state.pendingCalls).length === 0 ? state : { ...state, pendingCalls: {} };
        default: return state;
      }
    }, ({ turns, steps, llmMs, toolMs, ttftMs, ttftSteps, decodeMs, decodeTokens }) => (
      { turns, steps, llmMs, toolMs, ttftMs, ttftSteps, decodeMs, decodeTokens }), UNLISTED],
    subagent: [2, () => ({}), (state, event) => event.type === 'subagent/descriptor' ? childIdentity(event) : state, ({ identity }) => identity ?? null],
    subagentCatalog: [6, (_header, inheritedEventCount) => ({ inheritedEventCount: Number(inheritedEventCount ?? 0) }), (state, { type, data, seq }) => {
      if (type !== 'subagent/catalog' || seq < state.inheritedEventCount) return state;
      const { head } = state, value = checkCatalogEntry(data);
      // dsh-chunked-list: 64 to a chunk, the newest first.
      if (head === undefined || head.values.length === 64) return { ...state, head: { values: [value], ...head === undefined ? {} : { previous: head } } };
      return { ...state, head: { ...head, values: [...head.values, value] } };
    }, catalogView],
    subagentTiming: [3, () => ({ descriptorSeen: false, settledMs: 0 }), (state, { type, data, time }) => {
      if (type === 'turn/start') {
        const { lastTurnCompleted: _closed, lastTurnEndedAt: _ended, ...rest } = state;
        return state.descriptorSeen ? { ...rest, active: { since: time, through: time } } : { ...rest, pendingTurnStart: time };
      }
      if (type === 'subagent/descriptor') {
        const since = state.active?.since ?? state.pendingTurnStart;
        return { descriptorSeen: true, settledMs: 0, ...since === undefined ? {} : { active: { since, through: time } } };
      }
      const { active, pendingTurnStart, ...rest } = state;
      if (type === 'turn/end' && !state.descriptorSeen) return pendingTurnStart === undefined ? state : rest;
      if (active === undefined) return state;
      if (type !== 'turn/end') return { ...state, active: { ...active, through: time } };
      return { ...rest, settledMs: state.settledMs + Math.max(0, time - active.since), lastTurnCompleted: data.reason.kind === 'completed', lastTurnEndedAt: time };
    }, ({ descriptorSeen: _seen, pendingTurnStart: _start, ...timing }) => timing],
    systemSections: [4, () => ({ sections: [], complete: false, needsRebuild: false }), (state, { type, data }) => {
      if (type === 'compaction/summary') return state.needsRebuild ? state : { ...state, needsRebuild: true };
      if (type !== 'system/message') return state;
      const { source, content } = data.message;
      if (source.sections === undefined) return { sections: [], complete: false, needsRebuild: true };
      if (!source.reset && source.sections.length === 0) return state;
      const sections = new Map((source.reset ? [] : state.sections).map((section) => [section.name, section]));
      for (const { name, order, state: standing, contentIndex } of source.sections) {
        if (standing === 'retired') sections.delete(name);
        else sections.set(name, { name, order, text: content[contentIndex].text });
      }
      return { sections: [...sections.values()], complete: source.complete === true, needsRebuild: source.reset ? false : state.needsRebuild };
    }],
    todos: [2, () => null, (state, { type, data }) => type === 'todo/write' ? data.todos : type === 'turn/start' ? null : state, itself, UNLISTED],
    turnBoundary: [2, () => ({ openTurnStartSeq: null, lastStepStartSeq: null, lastStepBoundary: null, lastTurn: 0 }), (state, { type, data, seq }) => {
      switch (type) {
        case 'turn/start': return { ...state, openTurnStartSeq: seq, lastTurn: data.turn };
        case 'turn/end': return { ...state, openTurnStartSeq: null };
        case 'step/start': return { ...state, lastStepStartSeq: seq, lastStepBoundary: { kind: 'start', seq } };
        case 'step/end': return { ...state, lastStepBoundary: { kind: 'end', seq } };
        default: return state;
      }
    }],
    turnOutline: [2, () => ({ turns: [], draft: '' }), (state, { type, data, seq }) => {
      const { turns, draft } = state, last = turns.at(-1);
      switch (type) {
        case 'turn/start': return last !== undefined && data.turn <= last.turn ? state
          : { turns: [...turns, { turn: data.turn, seq, prompt: '', response: '' }], draft: '' };
        case 'user/message': {
          if (data.source.kind !== 'user' || last === undefined || last.prompt !== '') return state;
          const prompt = preview(data.content, 50);
          return prompt === '' ? state : { turns: [...turns.slice(0, -1), { ...last, prompt }], draft };
        }
        case 'assistant/message': {
          const next = preview(data.message.content, 120);
          return next === '' || next === draft ? state : { turns, draft: next };
        }
        case 'turn/end':
          if (draft === '') return state;
          return last === undefined || last.response === draft ? { turns, draft: '' } : { turns: [...turns.slice(0, -1), { ...last, response: draft }], draft: '' };
        default: return state;
      }
    }, ({ turns }) => turns, UNLISTED],
  };
})();

function registerHostProjections(registry) {
  for (const [key, [stateVersion, init, apply, view, options]] of Object.entries(hostProjections)) {
    const isObject = typeof init({}, 0) === 'object';
    // A stored row of another shape is not used; the fold starts over.
    const parse = (value) => {
      if (isObject && typeof value !== 'object') throw new TypeError(`${key} is not a state`);
      return value;
    };
    // As the original's schema does, a view leaves as a copy.
    const wire = view && { viewSchema: { parse: structuredClone }, view, ...options };
    registry.register({ key, stateVersion, stateSchema: { parse }, init, apply, wire });
  }
}

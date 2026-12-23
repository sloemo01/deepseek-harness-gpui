// Included in the Cordis worker. Session data and wire projections retain the
// same reducer generation; a read racing the event drive must not apply twice.
function makeSessionDataFields() {
  const entries = new Map();
  // Both axes have independent lifetimes. A snapshot must not share a cell
  // with the live mirror, even if the session id and log length coincide.
  const cells = new WeakMap();
  const viewOf = data => typeof data.readonlyView === 'function' ? data.readonlyView() : data;
  function cellsFor(view) {
    let byGeneration = cells.get(view);
    if (!byGeneration) {
      byGeneration = new WeakMap();
      cells.set(view, byGeneration);
    }
    return byGeneration;
  }

  function apply(entry, cell, event) {
    try {
      cell.value = entry.definition.apply(cell.value, event);
      cell.seq = event.seq;
    } catch (error) {
      // Even `throw undefined` stops a fold. Preserve the last accepted prefix.
      cell.failure = { error };
    }
  }

  function through(entry, view, end) {
    const byGeneration = cellsFor(view);
    let cell = byGeneration.get(entry);
    if (!cell) {
      cell = { value: entry.definition.init(view.header, view.inheritedEventCount), seq: -1 };
      byGeneration.set(entry, cell);
    }
    while (!cell.failure && cell.seq < end) {
      const seq = cell.seq + 1;
      const event = view.eventAt(seq);
      if (event?.seq !== seq) {
        throw new HarnessError(`session state ${JSON.stringify(entry.key)} cannot advance across missing seq ${seq}`, 'SESSION_STATE_LOG_GAP');
      }
      apply(entry, cell, event);
    }
    return cell;
  }

  function register(definition, ctx) {
    const { key, stateVersion, stateSchema } = definition;
    const invalid = message => {
      throw new HarnessError(`session state ${JSON.stringify(key)} ${message}`, 'SESSION_STATE_INVALID_PERSISTED_FORM');
    };
    if (stateVersion === undefined) {
      if (stateSchema !== undefined) invalid('stateSchema requires a stateVersion');
    } else {
      if (!Number.isSafeInteger(stateVersion) || stateVersion < 0) {
        invalid(`stateVersion must be a non-negative integer, got ${String(stateVersion)}`);
      }
      if (stateSchema === undefined) invalid('stateVersion requires a stateSchema');
    }

    let entry;
    const retain = () => {
      entry = entries.get(key);
      if (!entry || entry.refs === 0) {
        entry = { key, stateVersion, stateSchema, definition, refs: 0 };
        entries.set(key, entry);
      } else if (entry.stateVersion !== stateVersion) {
        throw new HarnessError(
          `session state key ${JSON.stringify(key)} is already registered at stateVersion ${String(entry.stateVersion)}; refusing to share it with stateVersion ${String(stateVersion)}`,
          'SESSION_STATE_VERSION_CONFLICT',
        );
      }
      entry.refs++;
      let released = false;
      return async () => {
        if (released) return;
        released = true;
        if (entry.refs > 0) entry.refs--;
      };
    };
    // Internal projections own their registrations themselves. Direct plugin
    // registrations are owned by the caller's effect, not the service fiber.
    const release = ctx ? ctx.effect(retain, 'sessionData.register()') : retain();
    const handle = {
      async dispose() { await release(); },
      stateOf(data) {
        const view = viewOf(data);
        const cell = through(entry, view, view.seq - 1);
        if (cell.failure) throw cell.failure.error;
        return cell.value;
      },
      readerFor(data) { return () => handle.stateOf(data); },
    };
    const ready = Promise.resolve().then(() => {
      ctx?.fiber?.assertActive();
      return handle;
    });
    // An activation can disappear before handoff, even when the caller uses
    // only the synchronous disposer and never observes the handle.
    void ready.catch(() => {});
    // `release` may be an async function, whose prototype has a read-only tag
    // that a plain assignment cannot cover.
    return Object.defineProperty(Object.assign(release, {
      then: ready.then.bind(ready),
      catch: ready.catch.bind(ready),
      finally: ready.finally.bind(ready),
    }), Symbol.toStringTag, { value: 'Promise', configurable: true });
  }

  function advance(data, event) {
    const view = viewOf(data);
    const failures = [];
    for (const entry of entries.values()) {
      if (!entry.refs || cells.get(view)?.get(entry)?.failure) continue;
      const cell = through(entry, view, event.seq - 1);
      if (!cell.failure && cell.seq < event.seq) apply(entry, cell, event);
      if (cell.failure) failures.push({ key: entry.key, seq: cell.seq, error: cell.failure.error });
    }
    return failures;
  }

  function read(entry, view) {
    const registered = entry.refs > 0;
    // Released readers may still advance their generation explicitly, but a
    // service read never creates or advances a released cell.
    const cell = registered ? through(entry, view, view.seq - 1) : cells.get(view)?.get(entry);
    if (!cell) return undefined;
    const meta = { seq: cell.seq, stateVersion: entry.stateVersion, registered, error: !!cell.failure };
    return { value: cell.value, meta, ...cell.failure };
  }

  function getState(data, key) {
    const entry = entries.get(key);
    return entry && read(entry, viewOf(data));
  }

  // Form ordinary own properties even when a plugin names a field __proto__.
  function snapshot(asOfSeq, rows) {
    const states = Object.fromEntries(rows.map(([key, row]) => [key, row.value]));
    const meta = Object.fromEntries(rows.map(([key, row]) => [key, row.meta]));
    const failed = rows.find(([, row]) => row.meta.error);
    return failed ? { asOfSeq, states, meta, error: failed[1].error } : { asOfSeq, states, meta };
  }

  function getStates(data, keys) {
    const view = viewOf(data);
    const selected = keys === undefined ? undefined : new Set(keys);
    const rows = [];
    for (const [key, entry] of entries) {
      if (selected && !selected.has(key)) continue;
      const row = read(entry, view);
      if (row) rows.push([key, row]);
    }
    return snapshot(view.seq - 1, rows);
  }

  function* decode(rows, keys) {
    const selected = keys === undefined ? undefined : new Set(keys);
    for (const [key, row] of Object.entries(rows)) {
      if (selected && !selected.has(key)) continue;
      const entry = entries.get(key);
      if (!entry?.refs || !entry.stateSchema || row?.ver !== entry.stateVersion) continue;
      if (!Number.isSafeInteger(row.seq) || row.seq < -1) continue;
      let value;
      try { value = entry.stateSchema.parse(row.val); } catch { continue; }
      yield { entry, value, seq: row.seq };
    }
  }

  function decodeCheckpoint(rows, keys) {
    const decoded = [];
    let end = Infinity;
    for (const { entry, value, seq } of decode(rows, keys)) {
      const meta = { seq, stateVersion: entry.stateVersion, registered: true, error: false };
      decoded.push([entry.key, { value, meta }]);
      end = Math.min(end, seq);
    }
    return decoded.length ? snapshot(end, decoded) : undefined;
  }

  function restoreFromCheckpoint(data, rows) {
    const view = viewOf(data);
    const end = view.seq - 1;
    const byGeneration = cellsFor(view);
    for (const { entry, value, seq } of decode(rows)) {
      if (seq > end || byGeneration.get(entry)?.seq > seq) continue;
      byGeneration.set(entry, { value, seq });
      // A valid persisted shape may still be incompatible with the suffix.
      // Discard that seed so the next read replays from init instead.
      if (through(entry, view, end).failure) byGeneration.delete(entry);
    }
  }

  return {
    register, advance, getState, getStates, decodeCheckpoint, restoreFromCheckpoint,
    invalidate(data) { cells.delete(viewOf(data)); },
    dispose() {
      // Bound data can outlive its service. Keep its last cells readable as
      // released generations even after teardown of all owning fibers.
      for (const entry of entries.values()) entry.refs = 0;
    },
  };
}

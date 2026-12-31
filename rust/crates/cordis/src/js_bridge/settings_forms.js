
import { createHash } from 'node:crypto';

// The settings forms of third-party plugins and of rc.4's MCP servers. rc.4's
// own `settings` service runs in this worker and stays their only owner: the
// Host shows the list it is sent here and passes edits back
// (`apps/web/src/plugin_settings_forms.rs`).

// Mirrors vendor/loader/src/config/diff.ts `equalExceptVolatile`.
function equalExceptVolatile(previous, next, schema, ancestors = new Set()) {
  if (schema?.meta?.volatile) return true;
  if (schema?.type !== 'object' || !schema.dict || ancestors.has(schema)) return isDeepStrictEqual(previous, next);
  const left = previous ?? schema.meta?.default;
  const right = next ?? schema.meta?.default;
  const record = (value) => value !== null && typeof value === 'object' && !Array.isArray(value) && !('__jsExpr' in value);
  if (!record(left) || !record(right)) return isDeepStrictEqual(left, right);
  ancestors.add(schema);
  try {
    return Object.keys({ ...left, ...right }).every((key) =>
      equalExceptVolatile(left[key], right[key], Object.hasOwn(schema.dict, key) ? schema.dict[key] : undefined, ancestors));
  } finally {
    ancestors.delete(schema);
  }
}

// A config without its live values: what only a new activation can change.
function ordinaryConfig(value, ancestors = new Set()) {
  if (value === null || typeof value !== 'object' || ancestors.has(value)) return value;
  if (volatileWrite in value) return volatileWrite;
  if (!Array.isArray(value) && Object.getPrototypeOf(value) !== Object.prototype && Object.getPrototypeOf(value) !== null) return value;
  ancestors.add(value);
  const plain = Array.isArray(value)
    ? value.map((item) => ordinaryConfig(item, ancestors))
    : Object.fromEntries(Object.entries(value).map(([key, item]) => [key, ordinaryConfig(item, ancestors)]));
  ancestors.delete(value);
  return plain;
}

// rc.4 `Entry.update` and `Entry._commitVolatile`: an edit of live fields only
// reaches the running plugin through the references it kept. Answers with the
// activation that took it, or null when the row has to start again.
workerFunctions.set('loader/commitConfig', ({ id, previous, config, resolved }) => {
  const entry = loaderEntries.get(id);
  const fiber = entry?.fiber;
  const schema = fiber?.runtime?.Config;
  if (!fiber || fiber.uid === null || fiber.state !== FIBER_STATE.ACTIVE || fiber.effectiveConfig === undefined
      || schema?.['~standard']?.vendor !== 'schemastery' || !equalExceptVolatile(previous, config, schema)) return null;
  const activation = [...activationLoaderEntries].find(([, row]) => row === entry)?.[0];
  if (activation === undefined) return null;
  let candidate;
  try {
    candidate = fiber.resolveConfig(resolved);
  } catch (error) {
    // As in rc.4, the plugin keeps the values it has.
    console.error(`settings for ${id} were not applied`, error);
  }
  if (candidate !== undefined && !isDeepStrictEqual(ordinaryConfig(fiber.effectiveConfig), ordinaryConfig(candidate))) return null;
  entry.options.config = config;
  fiber.config = resolved;
  fiber.rawConfig = resolved;
  if (candidate !== undefined) commitVolatileValues(id, fiber, candidate);
  queuePluginForms();
  return activation;
});

// rc.4 `ValidationError` (vendor/cordis/src/fiber.ts).
function configValidationError(issues) {
  const line = ({ message, path }) => {
    const keys = (path ?? []).map((segment) => String(typeof segment === 'object' ? segment.key : segment));
    return `  - ${message}${keys.length ? ` (at ${keys.join('.')})` : ''}`;
  };
  const error = new TypeError(`invalid config:\n${issues.map(line).join('\n')}`);
  error.name = 'ValidationError';
  error.issues = issues;
  return error;
}

const hasLiveField = (schema, seen = new Set()) => {
  if (schema === null || schema === undefined || seen.has(schema)) return false;
  seen.add(schema);
  return schema.meta?.volatile === true || Object.values(schema.dict ?? {}).some((field) => hasLiveField(field, seen));
};

// The Host has the forms of rc.4's own rows, except of these: they run here.
const FORMS_OWNED_HERE = new Set([
  '@deepseek-ai/dsh-mcp-manager',
  '@deepseek-ai/dsh-timeline',
  '@deepseek-ai/dsh-experimental-client-ui-cot-translation',
  '@deepseek-ai/dsh-experimental-inspector',
]);

function pluginFormRows() {
  const rows = new Set();
  for (const [id, { fiber, options }] of loaderEntries) {
    if (!FORMS_OWNED_HERE.has(options?.name) && String(options?.name).startsWith('@deepseek-ai/')) continue;
    if (fiber?.state === FIBER_STATE.ACTIVE && hasLiveField(fiber.runtime?.Config)) rows.add(id);
  }
  return rows;
}

// Every description numbers its schema nodes anew, so the numbers say nothing.
function schemaShape(schema) {
  const ids = Object.keys(schema?.refs ?? {}).sort((left, right) => left - right);
  const place = new Map(ids.map((id, index) => [Number(id), index]));
  const links = (key, value) => (typeof value === 'number' ? place.get(value) : value);
  return createHash('sha256').update(JSON.stringify(ids.map((id) => {
    const { meta, value, ...node } = schema.refs[id];
    return [meta, value, JSON.stringify(node, links)];
  }))).digest('base64');
}

// The settings of rc.4's own rows, which run in the Host. rc.4 has one service
// for all rows, so plugins look there for the language, for example.
let hostForms = null;
const describeOwnRows = Symbol('dsh.settings.describeOwnRows');

function hostSettingsForms() {
  if (hostForms === null) {
    // A Host that is not up yet has none, and tells when it has.
    const forms = hostRowsSync('settings/hostForms', {});
    if (!Array.isArray(forms)) return [];
    hostForms = forms;
  }
  return hostForms.filter(({ ns }) => loaderEntries.get(ns)?.fiber?.runtime?.Config === undefined);
}

function connectSettingsForms(plugin) {
  const service = plugin?.prototype;
  if (typeof service?.describe !== 'function' || describeOwnRows in service) return;
  const own = service[describeOwnRows] = service.describe;
  service.describe = function describe(options) {
    const forms = own.call(this, options);
    const known = new Set(forms.map(({ ns }) => ns));
    for (const form of hostSettingsForms()) {
      if (known.has(form.ns)) continue;
      const { secrets, ...open } = structuredClone(form);
      forms.push(options?.redactSecrets ? { ...open, secrets } : open);
    }
    const place = new Map([...loaderEntries.keys()].map((id, index) => [id, index]));
    const at = ({ ns }) => place.get(ns) ?? place.size;
    return forms.sort((left, right) => at(left) - at(right));
  };
  for (const method of ['update', 'replace', 'mutate']) {
    const write = service[method];
    service[method] = async function writeForm(ns, input, expected) {
      if (!hostSettingsForms().some((form) => form.ns === ns)) return write.call(this, ns, input, expected);
      const answer = await hostServiceCall('settings/writeHostForm', { method, ns, input, expected });
      hostForms = null;
      if (answer?.error === undefined) return undefined;
      const error = new Error(answer.error);
      if (answer.actual !== undefined) {
        Object.assign(error, { name: 'SettingsConflictError', code: 'SETTINGS_CONFLICT', expected: answer.expected, actual: answer.actual });
      }
      throw error;
    };
  }
}

// The Host has its forms now. rc.4 announces a form when it is first read.
function announceHostForms() {
  hostForms = null;
  for (const { ns, revision } of hostSettingsForms()) {
    void workerEvents.parallel(null, 'settings/document-updated', ns, revision);
  }
}

const formsRun = globalThis.crypto.randomUUID();
let formsSequence = 0;
let formsSent = '[]';
let formsQueued = false;
// Forms sent to the Host. The service has told this worker's plugins of their
// changes, so the Host's word of them is not repeated here.
const formsTold = new Set();

function pluginForms() {
  const rows = pluginFormRows();
  // A profile without such a plugin asks the service nothing.
  const service = rows.size === 0 ? undefined : serviceRegistry.settings;
  const describe = service?.[describeOwnRows] ?? service?.describe;
  const forms = (describe?.call(service, { redactSecrets: true }) ?? [])
    .filter((form) => rows.has(form.ns))
    .map((form) => ({ ...form, shape: schemaShape(form.schema) }));
  for (const { ns } of forms) formsTold.add(ns);
  return { run: formsRun, sequence: ++formsSequence, forms };
}

const formsKey = ({ forms }) => JSON.stringify(forms.map(({ schema, ...form }) => form));

// Tell the Host after the current turn, once for any number of changes.
function queuePluginForms() {
  if (formsQueued) return;
  formsQueued = true;
  setImmediate(() => {
    formsQueued = false;
    // Rows that are still starting are sent together once all have.
    if (currentLoaderRows === null || workerShutdownPromise !== undefined || mirrorHydrationDeferred) return;
    let update;
    try { update = pluginForms(); }
    catch (error) { console.error('the settings forms of plugins could not be read', error); return; }
    const key = formsKey(update);
    if (key === formsSent) return;
    formsSent = key;
    // A Host that is not up yet asks when it is (`followPluginForms`).
    hostServiceCall('settings/pluginForms', update).catch((error) => {
      if (formsSent === key) formsSent = '';
      if (!String(error?.message).startsWith('unknown worker service call')) console.error('the settings forms of plugins were not taken', error);
    });
  });
}

function followPluginForms() {
  formsSent = '';
  queuePluginForms();
}

workerFunctions.set('settings/pluginForms', () => {
  const update = pluginForms();
  formsSent = formsKey(update);
  return update;
});

workerFunctions.set('settings/writePluginForm', async ({ run, method, ns, input, expected }) => {
  // Revisions count from 0 in every worker: the Host first takes this one's.
  if (run !== formsRun) return { ...workerFunctions.get('settings/pluginForms')(), again: true };
  const service = serviceRegistry.settings;
  if (!['update', 'replace', 'mutate'].includes(method) || !service || !pluginFormRows().has(ns)) {
    return { error: `No configurable plugin entry "${ns}"` };
  }
  try {
    await service[method](ns, input, expected ?? undefined);
  } catch (error) {
    const answer = { error: error?.message ?? String(error) };
    if (error?.code === 'SETTINGS_CONFLICT') Object.assign(answer, { expected: error.expected, actual: error.actual });
    return answer;
  }
  return workerFunctions.get('settings/pluginForms')();
});

registerEventListener('settings/document-updated', queuePluginForms, undefined, null);
registerEventListener('app-boot/config-reload', queuePluginForms, undefined, null);

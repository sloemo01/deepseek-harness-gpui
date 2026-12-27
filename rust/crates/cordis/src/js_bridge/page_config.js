// The settings a plugin's page part starts with: its live top-level fields,
// secrets removed. The original's client modules read them from the running
// plugin. Here the Host serves the page, so this process hands them over
// (`clientModules/config`), and waits: a page that loads right after a plugin
// started has them, and it hears of a change before the plugin's own listeners
// can send what depends on it.

// Mirrors packages/client/modules/src/config-projection.ts.
const isPlainValue = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);

function withoutSecrets(node, value) {
  if (value === undefined || node.meta.role === 'secret') return undefined;
  const collect = (fields) => Object.fromEntries(fields
    .map(([key, child, entry]) => [key, withoutSecrets(child, entry)])
    .filter(([, entry]) => entry !== undefined));
  switch (node.type) {
    case 'object': {
      if (!isPlainValue(value)) return value;
      // Union and intersection members keep each other's fields.
      const undeclared = Object.entries(value).filter(([key]) => !(key in node.dict));
      return { ...Object.fromEntries(undeclared), ...collect(Object.entries(node.dict).map(([key, child]) => [key, child, value[key]])) };
    }
    case 'dict':
      return isPlainValue(value) ? collect(Object.entries(value).map(([key, entry]) => [key, node.inner, entry])) : value;
    case 'array':
      return Array.isArray(value) ? value.map((entry) => withoutSecrets(node.inner, entry)).filter((entry) => entry !== undefined) : value;
    case 'union':
    case 'intersect':
      return node.list.reduce((current, child) => withoutSecrets(child, current), value);
    case 'transform':
      return withoutSecrets(node.inner, value);
    default:
      return value;
  }
}

function livePageFields(node) {
  if (node.type === 'intersect') return node.list.flatMap(livePageFields);
  return node.type === 'object' ? Object.entries(node.dict).filter(([, field]) => field.meta.volatile === true) : [];
}

function pageConfigValues(fields, effective, name) {
  const source = isPlainValue(effective) ? effective : {};
  const values = {};
  for (const [key, node] of fields) {
    const raw = source[key];
    const value = withoutSecrets(node, isPlainValue(raw) && typeof raw.get === 'function' ? raw.get() : raw);
    if (value === undefined) continue;
    const json = JSON.parse(JSON.stringify(value) ?? 'null');
    if (!isDeepStrictEqual(json, value)) {
      throw new TypeError(`client-modules: ${name} Config field ${key} is not lossless JSON and cannot be synced to the browser`);
    }
    values[key] = json;
  }
  return values;
}

// Names whose settings the Host holds.
const pageConfigShared = new Set();
// Rows whose settings the Host could not take yet.
const pageConfigWaiting = new Set();

/** Hand over a row's settings: those it runs with, and those of an empty config for pages of other people. */
function sharePageConfig(entry) {
  const name = entry.options?.name;
  const { fiber } = entry;
  const schema = fiber?.runtime?.Config;
  let update;
  try {
    const fields = schema !== undefined && schema !== null && 'toJSON' in schema ? livePageFields(schema) : [];
    if (fields.length === 0) {
      if (!pageConfigShared.has(name)) return;
      update = { name, config: null, defaults: null };
    } else {
      // The rows of a preset have no page part.
      if (![...loaderEntries.values()].includes(entry) || fiber.effectiveConfig === undefined) return;
      let defaults = null;
      // A required field without a default refuses an empty config.
      try { defaults = pageConfigValues(fields, fiber.resolveConfig({}), name); } catch { defaults = null; }
      update = { name, config: pageConfigValues(fields, fiber.effectiveConfig, name), defaults };
    }
  } catch (error) {
    // One plugin's value that cannot be sent leaves the last ones in place.
    console.error(`the settings of ${name} were not given to its page`, error);
    return;
  }
  try {
    hostServiceCallSync('clientModules/config', update);
    pageConfigShared.add(name);
    pageConfigWaiting.delete(entry);
  } catch {
    // A Host without pages, or one whose page service starts later.
    pageConfigWaiting.add(entry);
  }
}

function shareWaitingPageConfig() {
  const waiting = [...pageConfigWaiting];
  pageConfigWaiting.clear();
  waiting.forEach(sharePageConfig);
}

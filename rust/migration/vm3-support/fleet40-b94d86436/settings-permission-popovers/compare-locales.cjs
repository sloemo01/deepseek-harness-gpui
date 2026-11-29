const fs = require('fs');
const vm = require('vm');
const oraclePath = '/Users/devin/repos/deepseek-harness/packages/client/ui-permission-presets/src/client/locales.ts';
const rustPath = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/settings-permission-popovers/central-src/permission-copy.rs';
const oracleSource = fs.readFileSync(oraclePath, 'utf8');
const rustSource = fs.readFileSync(rustPath, 'utf8');

function extractObject(source, name) {
  const startToken = `export const ${name} =`;
  const pos = source.indexOf(startToken);
  if (pos < 0) throw new Error(`missing oracle object ${name}`);
  const start = source.indexOf('{', pos);
  let depth = 0, quote = null, escaped = false;
  for (let i = start; i < source.length; i++) {
    const c = source[i];
    if (quote) {
      if (escaped) escaped = false;
      else if (c === '\\') escaped = true;
      else if (c === quote) quote = null;
      continue;
    }
    if (c === "'" || c === '"' || c === '`') { quote = c; continue; }
    if (c === '{') depth++;
    if (c === '}') {
      depth--;
      if (depth === 0) return vm.runInNewContext('(' + source.slice(start, i + 1) + ')');
    }
  }
  throw new Error(`unterminated oracle object ${name}`);
}

function extractRustStringArray(source, fnName, key) {
  const fnPos = source.indexOf(`pub fn ${fnName}`);
  if (fnPos < 0) throw new Error(`missing rust fn ${fnName}`);
  const keyPos = source.indexOf(`"${key}" => [`, fnPos);
  if (keyPos < 0) return null;
  const start = source.indexOf('[', keyPos);
  let depth = 0, inString = false, escaped = false;
  let end = -1;
  for (let i = start; i < source.length; i++) {
    const c = source[i];
    if (inString) {
      if (escaped) escaped = false;
      else if (c === '\\') escaped = true;
      else if (c === '"') inString = false;
      continue;
    }
    if (c === '"') { inString = true; continue; }
    if (c === '[') depth++;
    if (c === ']') {
      depth--;
      if (depth === 0) { end = i; break; }
    }
  }
  if (end < 0) throw new Error(`unterminated rust array ${fnName}/${key}`);
  const body = source.slice(start + 1, end);
  const values = [];
  for (const match of body.matchAll(/"(?:\\.|[^"\\])*"/gs)) values.push(JSON.parse(match[0]));
  return values;
}

const locales = ['en','zh','ja','es','fr','de','ru','pt'];
const comparisons = [];
function compareNamespace(kind, oracleBase, rustFn) {
  const oracleNames = Object.fromEntries(locales.map(l => [l, oracleBase + l[0].toUpperCase() + l.slice(1)]));
  if (oracleBase === '') {
    for (const locale of locales) oracleNames[locale] = locale;
  }
  const keySet = new Set();
  const oracle = {};
  for (const locale of locales) {
    oracle[locale] = extractObject(oracleSource, oracleNames[locale]);
    Object.keys(oracle[locale]).forEach(k => keySet.add(k));
  }
  for (const key of [...keySet].sort()) {
    const rust = extractRustStringArray(rustSource, rustFn, key);
    for (const [i, locale] of locales.entries()) {
      const expected = oracle[locale][key];
      const actual = rust?.[i];
      comparisons.push({namespace: kind, key, locale, expected, actual, status: expected === actual ? 'pass' : 'fail'});
    }
  }
}
compareNamespace('settings.permission', '', 'settings');
compareNamespace('permission.access', 'access', 'access');
const failed = comparisons.filter(x => x.status === 'fail');
const output = {oraclePath, rustPath, localeOrder: locales, comparisons, failed, passCount: comparisons.length - failed.length, failCount: failed.length};
fs.writeFileSync('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/settings-permission-popovers/locale-comparison.json', JSON.stringify(output, null, 2));
console.log(JSON.stringify({passCount: output.passCount, failCount: output.failCount, compared: comparisons.length}, null, 2));
if (failed.length) console.log(JSON.stringify(failed.slice(0,20), null, 2));

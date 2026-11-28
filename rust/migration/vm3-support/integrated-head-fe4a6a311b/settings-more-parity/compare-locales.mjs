#!/usr/bin/env node
// Read-only audit helper: compare simple TS locale object literals with generated Rust locale literals.
import fs from 'node:fs'
import { createRequire } from 'node:module'
const requireTs = createRequire('/Users/devin/repos/deepseek-harness/package.json')
const ts = requireTs('typescript')

function decodeRustString(raw) {
  try { return JSON.parse(`"${raw}"`) } catch { return raw.replace(/\\n/g, '\n').replace(/\\"/g, '"').replace(/\\\\/g, '\\') }
}
function unwrapExpression(expression) {
  let current = expression
  while (ts.isSatisfiesExpression(current) || ts.isAsExpression(current) || ts.isParenthesizedExpression(current)) current = current.expression
  return current
}
function tsDictionaries(file) {
  const source = fs.readFileSync(file, 'utf8')
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS)
  const out = {}
  for (const st of sf.statements) {
    if (!ts.isVariableStatement(st)) continue
    for (const decl of st.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || !decl.initializer) continue
      const initializer = unwrapExpression(decl.initializer)
      if (!ts.isObjectLiteralExpression(initializer)) continue
      const dict = {}
      for (const prop of initializer.properties) {
        if (!ts.isPropertyAssignment(prop) || (!ts.isStringLiteral(prop.name) && !ts.isIdentifier(prop.name))) continue
        if (ts.isStringLiteral(prop.initializer) || ts.isNoSubstitutionTemplateLiteral(prop.initializer)) dict[prop.name.text] = prop.initializer.text
      }
      out[decl.name.text] = dict
    }
  }
  return out
}
function mergeDicts(files) {
  const out = {}
  for (const file of files) for (const [locale, dict] of Object.entries(tsDictionaries(file))) out[locale] = { ...(out[locale] ?? {}), ...dict }
  return out
}
function rustMatchDictionaries(file) {
  const source = fs.readFileSync(file, 'utf8')
  const out = {}
  for (const locale of ['En','Zh','Ja','Es','Fr','De','Ru','Pt']) {
    const m = source.match(new RegExp(`Locale::${locale} => match key \\{([\\s\\S]*?)\\n\\s*_ => return None,`))
    if (!m) continue
    const dict = {}
    const re = /"([^"]+)"\s*=>\s*(?:\{\s*)?"((?:\\.|[^"\\])*)"/g
    for (const arm of m[1].matchAll(re)) dict[arm[1]] = decodeRustString(arm[2])
    out[locale.toLowerCase()] = dict
  }
  return out
}
function rustArrayDictionaries(file) {
  const source = fs.readFileSync(file, 'utf8')
  const out = {}
  for (const locale of ['EN','ZH','JA','ES','FR','DE','RU','PT']) {
    const m = source.match(new RegExp(`pub const ${locale}:[\\s\\S]*?= &\\[([\\s\\S]*?)\\n\\];`))
    if (!m) continue
    const dict = {}
    const re = /\(\s*"([^"]+)"\s*,\s*"((?:\\.|[^"\\])*)"/g
    for (const arm of m[1].matchAll(re)) dict[arm[1]] = decodeRustString(arm[2])
    out[locale.toLowerCase()] = dict
  }
  return out
}

function accountOracle(baseFile, onboardingFile) {
  const base = tsDictionaries(baseFile)
  const onboarding = tsDictionaries(onboardingFile)
  const out = {}
  for (const locale of ['zh','en','ja','es','fr','de','ru','pt']) {
    const cap = locale === 'zh' ? 'Zh' : locale[0].toUpperCase() + locale.slice(1)
    out[locale] = { ...(onboarding[`onboarding${cap}`] ?? {}), ...(base[locale] ?? {}) }
  }
  return out
}

function compare(name, oracle, rust) {
  const locales = ['zh','en','ja','es','fr','de','ru','pt']
  const result = { name, locales: {}, totals: { missingKeys: 0, extraKeys: 0, valueMismatches: 0 } }
  for (const locale of locales) {
    const o = oracle[locale] ?? {}
    const r = rust[locale] ?? {}
    const missing = Object.keys(o).filter(k => !(k in r)).sort()
    const extra = Object.keys(r).filter(k => !(k in o)).sort()
    const mismatches = Object.keys(o).filter(k => k in r && o[k] !== r[k]).sort().map(key => ({ key, oracle: o[key], rust: r[key] }))
    result.locales[locale] = { oracleCount: Object.keys(o).length, rustCount: Object.keys(r).length, missing, extra, mismatches }
    result.totals.missingKeys += missing.length
    result.totals.extraKeys += extra.length
    result.totals.valueMismatches += mismatches.length
  }
  return result
}
const O = '/Users/devin/repos/deepseek-harness'
const R = '/Users/devin/dsh-integrated-audit-fe4a6a311b'
const report = [
  compare('settings', tsDictionaries(`${O}/packages/client/ui-settings-general/src/client/locales.ts`), rustMatchDictionaries(`${R}/rust/crates/client/ui-settings-general/src/units/u158a/locales.rs`)),
  compare('sidebar', tsDictionaries(`${O}/packages/client/ui-sidebar/src/client/locales.ts`), rustMatchDictionaries(`${R}/rust/crates/client/ui-sidebar/src/units/u168a/locales.rs`)),
  compare('theme', tsDictionaries(`${O}/packages/client/ui-theme/src/client/locales.ts`), rustArrayDictionaries(`${R}/rust/crates/client/ui-theme/src/units/u138a/locales.rs`)),
  compare('account', accountOracle(`${O}/packages/client/ui-settings-account/src/client/locales.ts`, `${O}/packages/client/ui-settings-account/src/client/locales/onboarding.ts`), rustArrayDictionaries(`${R}/rust/crates/client/ui-settings-account/src/units/u152c/locales.rs`)),
]
fs.writeFileSync(process.argv[2], JSON.stringify({ generatedBy: 'compare-locales.mjs', report }, null, 2))
for (const row of report) console.log(row.name, JSON.stringify(row.totals))

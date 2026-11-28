/** Oracle adapter for validate_fixtures.py, backed by the vendored TypeScript implementation. */
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { isAbsolute } from 'node:path'
import { pathToFileURL } from 'node:url'
import { Context } from 'file:///Users/devin/repos/deepseek-harness/vendor/cordis/src/index.ts'
import Loader from 'file:///Users/devin/repos/deepseek-harness/vendor/loader/src/index.ts'
import { Group } from 'file:///Users/devin/repos/deepseek-harness/vendor/loader/src/config/group.ts'
import { evaluate, interpolate, validateOptions } from 'file:///Users/devin/repos/deepseek-harness/vendor/loader/src/config/utils.ts'
import { parseEntryYaml, entryYamlErrorPosition, applyEntryPatches } from 'file:///Users/devin/repos/deepseek-harness/vendor/include/src/index.ts'
import { auditStartupEntries, loadOptionalPatches, loadOverlayPatches } from 'file:///Users/devin/repos/deepseek-harness/packages/boot/app-boot/src/index.ts'

const UNDEFINED = { $type: 'undefined' }

function decode(value: any): any {
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    if (value.$type === 'undefined' && Object.keys(value).length === 1) return undefined
    if (value.$type === 'number') {
      if (value.value === 'NaN') return NaN
      if (value.value === 'Infinity') return Infinity
      if (value.value === '-Infinity') return -Infinity
      if (value.value === '-0') return -0
    }
    const out: any = {}
    for (const [key, item] of Object.entries(value)) out[key] = decode(item)
    return out
  }
  if (Array.isArray(value)) return value.map(decode)
  return value
}

function encode(value: any): any {
  if (value === undefined) return UNDEFINED
  if (typeof value === 'number') {
    if (Number.isNaN(value)) return { $type: 'number', value: 'NaN' }
    if (value === Infinity) return { $type: 'number', value: 'Infinity' }
    if (value === -Infinity) return { $type: 'number', value: '-Infinity' }
    if (Object.is(value, -0)) return { $type: 'number', value: '-0' }
    return value
  }
  if (value === null || typeof value === 'boolean' || typeof value === 'string') return value
  if (Array.isArray(value)) return value.map(encode)
  if (typeof value === 'object') {
    const out: any = {}
    for (const key of Object.keys(value)) out[key] = encode(value[key])
    return out
  }
  if (typeof value === 'function') return { $type: 'function', name: value.name || '(anonymous)' }
  return String(value)
}

function encodedString(value: any): string {
  return JSON.stringify(encode(value))
}

function encodeError(error: any, kind = 'error') {
  return {
    kind,
    name: error?.name,
    code: error?.code,
    message: error?.message ?? String(error),
    location: entryYamlErrorPosition(error),
    specifier: error?.specifier,
  }
}

function makeCtx(scope: any = {}) {
  const services = decode(scope.services ?? {})
  const serviceNames = new Set(scope.serviceNames ?? Object.keys(services))
  const ctx: any = {}
  for (const [key, value] of Object.entries(services)) ctx[key] = value
  ctx.get = (name: string) => {
    if (Object.prototype.hasOwnProperty.call(services, name)) return services[name]
    if (serviceNames.has(name)) return {}
    return undefined
  }
  ctx.ctx = ctx
  return ctx
}

async function withEnv(scope: any, run: () => any) {
  const env = scope?.env ?? {}
  const previous = new Map<string, string | undefined>()
  for (const [key, value] of Object.entries(env)) {
    previous.set(key, process.env[key])
    process.env[key] = String(value)
  }
  try {
    return await run()
  } finally {
    for (const [key, value] of previous) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  }
}

function parseErrorKind(error: any): string {
  if (error?.code === 'ERR_MODULE_NOT_FOUND' && error?.name === 'ModuleNotFoundError') return 'module_not_found'
  return 'import'
}

function resolveFixtureUrl(specifier: string, baseUrl: string): string | undefined {
  try {
    if (specifier.startsWith('file:')) return specifier
    if (specifier.startsWith('./') || specifier.startsWith('../')) return new URL(specifier, baseUrl).href
    if (isAbsolute(specifier)) return pathToFileURL(specifier).href
    if (/^[A-Za-z][A-Za-z0-9+.-]*:/.test(specifier)) return specifier
    const require = createRequire(new URL('fixture-anchor.mjs', baseUrl))
    return pathToFileURL(require.resolve(specifier)).href
  } catch {
    return undefined
  }
}

async function newLoader(baseUrl?: string) {
  const ctx = new Context()
  if (baseUrl) ctx.baseUrl = baseUrl
  await ctx.plugin(Loader)
  ctx.loader.builtins.group = Group
  ctx.loader.builtins.include = class FixtureInclude {}
  ctx.loader.builtins.noop = { name: 'fixture-noop', apply() {} }
  return ctx
}

async function handle(case_: any) {
  const input = case_.input
  switch (case_.operation) {
    case 'parse-entry-yaml': {
      try {
        return { status: 'ok', result: encode(parseEntryYaml(input.text)) }
      } catch (error) {
        return { status: 'error', error: encodeError(error, 'parse') }
      }
    }
    case 'validate-entry-options': {
      return { status: 'ok', result: { issues: validateOptions(decode(input.options), ':', !!input.deep) } }
    }
    case 'interpolate-config': {
      const value = decode(input.value)
      if (input.carrier) return { status: 'ok', result: encode(value) }
      try {
        return await withEnv(input.scope, () => ({ status: 'ok', result: encode(interpolate(makeCtx(input.scope), value)) }))
      } catch (error) {
        return { status: 'error', error: encodeError(error, 'evaluation') }
      }
    }
    case 'resolve-disabled': {
      try {
        return await withEnv(input.scope, () => {
          const disabled = decode(input.disabled)
          const result = disabled && typeof disabled === 'object' && typeof disabled.__jsExpr === 'string'
            ? Boolean(evaluate(makeCtx(input.scope), disabled.__jsExpr))
            : Boolean(disabled)
          return { status: 'ok', result }
        })
      } catch (error) {
        return { status: 'error', error: encodeError(error, 'evaluation') }
      }
    }
    case 'apply-entry-patches': {
      const data = decode(input.data)
      const patches = decode(input.patches)
      const beforeData = encodedString(data)
      const beforePatches = encodedString(patches)
      const warnings: any[] = []
      const result = applyEntryPatches(data, patches, (format: string, ...args: any[]) => warnings.push({ format, args: encode(args) }))
      const output: any = {
        data: encode(result.data),
        warnings,
        dataInputUnchanged: encodedString(data) === beforeData,
        patchesInputUnchanged: encodedString(patches) === beforePatches,
      }
      // Always expose this for adapters; the comparator ignores extra keys only
      // where subset matching is configured, so remove it unless expected.
      output.patchesAfter = encode(patches)
      return { status: 'ok', result: output }
    }
    case 'inspect-plugin': {
      if (input.specifier.startsWith('cordis:')) {
        return { status: 'ok', result: { builtin: input.specifier.slice(7) } }
      }
      const ctx = await newLoader(input.baseUrl)
      try {
        const ns = await ctx.loader.import(input.specifier)
        const plugin = ctx.loader.unwrapExports(ns)
        const resolvedUrl = resolveFixtureUrl(input.specifier, input.baseUrl)
        const declared = plugin?.inject ?? ns?.inject
        const result: any = {
          resolvedUrl,
          kind: typeof resolvedUrl === 'string' && resolvedUrl.endsWith('.cjs') ? 'commonjs' : 'module',
          resolvedName: (typeof plugin?.name === 'string' && plugin.name) || (typeof ns?.name === 'string' && ns.name) || input.specifier,
          declaredInject: Array.isArray(declared) ? declared.filter((x: any) => typeof x === 'string') : declared && typeof declared === 'object' ? Object.keys(declared) : [],
          hasDefaultExport: !!ns && Object.prototype.hasOwnProperty.call(ns, 'default'),
          exportShape: typeof plugin,
        }
        return { status: 'ok', result }
      } catch (error) {
        return { status: 'error', error: { ...encodeError(error, parseErrorKind(error)), specifier: (error as any)?.specifier ?? input.specifier } }
      } finally {
        await ctx.fiber.dispose()
      }
    }
    case 'load-overlay-file': {
      try {
        const patches = input.required
          ? loadOverlayPatches('fixture', input.file)
          : loadOptionalPatches('fixture', input.file)
        return { status: 'ok', result: { patches: encode(patches) } }
      } catch (error: any) {
        const message = error?.message ?? String(error)
        const kind = message.includes('failed to read') ? 'read' : message.includes('failed to parse') ? 'parse' : 'validate'
        return { status: 'error', error: encodeError(error, kind) }
      }
    }
    case 'mount-entry-tree': {
      const ctx = await newLoader()
      try {
        for (const row of decode(input.rows)) await ctx.loader.create(row)
        await ctx.loader.await()
        const entries: any = {}
        for (const entry of ctx.loader.entries()) {
          let disabled: any
          try { disabled = entry.disabled } catch (error) { disabled = 'throws' }
          entries[entry.options.id] = { disabled, hasFiber: entry.fiber !== undefined }
        }
        return { status: 'ok', result: { entries } }
      } finally {
        await ctx.fiber.dispose()
      }
    }
    case 'audit-startup': {
      const ctx = await newLoader(input.baseUrl)
      try {
        for (const row of decode(input.rows)) {
          try { await ctx.loader.create(row) } catch {}
        }
        try { await ctx.loader.await() } catch {}
        const warnings: string[] = []
        const failures: any[] = []
        const active: string[] = []
        for (const entry of ctx.loader.entries()) {
          let disabled: boolean
          try {
            disabled = entry.disabled
          } catch (error) {
            failures.push({ id: entry.options.id, phase: 'disabled expression failed', message: (error as any)?.message ?? String(error) })
            continue
          }
          if (disabled) continue
          const fiber = entry.fiber
          if (fiber === undefined || fiber.state === 4) {
            let error: any = 'failed to import'
            try { await (entry.parent as any).tree.import(entry.options.name) } catch (caught) { error = caught }
            failures.push({ id: entry.options.id, phase: 'failed to import', message: (error as any)?.message ?? String(error) })
          } else if (fiber.state === 2) {
            active.push(entry.options.id)
          } else if (fiber.state === 0) {
            failures.push({ id: entry.options.id, phase: 'pending', message: 'pending' })
          } else {
            failures.push({ id: entry.options.id, phase: `fiber state ${String(fiber.state)}`, message: `fiber state ${String(fiber.state)}` })
          }
        }
        try {
          await auditStartupEntries(ctx, 'fixture', line => warnings.push(line))
          return { status: 'ok', result: { startup: failures.length ? 'warning' : 'ok', failures, active, warnings } }
        } catch (error: any) {
          const first = error?.entries?.find((entry: any) => entry?.outcome?.kind === 'failed')
          return {
            status: 'error',
            error: {
              ...encodeError(error, 'startup'),
              failure: first ? {
                id: first.id,
                phase: first.outcome.phase,
                message: first.outcome.error?.message ?? String(first.outcome.error),
              } : undefined,
            },
          }
        }
      } finally {
        await ctx.fiber.dispose()
      }
    }
    default:
      return { status: 'unsupported', reason: `${case_.operation} is not implemented by the oracle adapter` }
  }
}

const payload = JSON.parse(readFileSync(0, 'utf8'))
const results: any[] = []
for (const case_ of payload.cases) {
  try {
    results.push({ id: case_.id, ...(await handle(case_)) })
  } catch (error) {
    results.push({ id: case_.id, status: 'error', error: encodeError(error) })
  }
}
process.stdout.write(JSON.stringify({ formatVersion: payload.formatVersion, results }))

// Takes the Claude account login out of the pi-ai package that plugins can load.
//
// Anthropic does not permit another app to offer Claude.ai login or to use its
// tokens. The package keeps working with an Anthropic API key.
//
//   node drop-claude-login.mjs <node_modules>
//
// Fails when a replaced text is missing or a trace of the login is left, so that
// a new version of the package cannot bring it back unnoticed.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join, relative } from 'node:path'

const modules = process.argv[2]
if (!modules) throw new Error('usage: node drop-claude-login.mjs <node_modules>')
const pi = join(modules, '@earendil-works/pi-ai')
const REFUSED = 'Claude account sign-in is not available here; use an Anthropic API key'
const TRACE = /claude\.ai\/oauth|platform\.claude\.com\/(?:v1\/)?oauth|You are Claude Code|claude-cli\/|Stealth mode/

/**
 * Rewrite one file.
 * @param path - the file
 * @param changes - pairs of a pattern that occurs exactly once and its replacement
 */
function rewrite(path, changes) {
  let text = readFileSync(path, 'utf8')
  for (const [pattern, replacement] of changes) {
    const found = text.match(new RegExp(pattern, 'g'))?.length ?? 0
    if (found !== 1) throw new Error(`${path}: ${pattern} occurs ${found} times, expected 1`)
    text = text.replace(pattern, () => replacement)
  }
  writeFileSync(path, text)
}

writeFileSync(join(pi, 'dist/auth/oauth/anthropic.js'), `const refuse = async () => {
    throw new Error(${JSON.stringify(REFUSED)});
};
export const anthropicOAuth = { name: "Anthropic", login: refuse, refresh: refuse, toAuth: refuse };
`)
rewrite(join(pi, 'dist/api/anthropic-messages.js'), [
  [/const claudeCodeVersion = "[^"]*";\n/, ''],
  [/\/\/ Stealth mode: [\s\S]*?\nconst toClaudeCodeName = [^\n]*\n/, 'const toClaudeCodeName = (name) => name;\n'],
  [
    /    \/\/ OAuth: Bearer auth, Claude Code identity[^\n]*\n    if \(apiKey && isOAuthToken\(apiKey\)\) \{\n[\s\S]*?\n    \}\n/,
    `    if (apiKey && isOAuthToken(apiKey)) {\n        throw new Error(${JSON.stringify(REFUSED)});\n    }\n`,
  ],
  [
    /    \/\/ For OAuth tokens, we MUST include Claude Code identity\n    if \(isOAuthToken\) \{\n[\s\S]*?\n    \}\n    else if \(initialSystemText\) \{/,
    '    if (initialSystemText) {',
  ],
])
rewrite(join(modules, '@deepseek-ai/dsh-llm-pi-ai/lib/index.js'), [
  [/const UNSERVED_OAUTH = new Set\(\["openai"\]\);/, 'const UNSERVED_OAUTH = new Set(["openai", "anthropic"]);'],
])

for (const entry of readdirSync(pi, { recursive: true, withFileTypes: true })) {
  if (!entry.isFile() || !/\.(?:[cm]?js|map)$/.test(entry.name)) continue
  const path = join(entry.parentPath, entry.name)
  if (TRACE.test(readFileSync(path, 'utf8'))) throw new Error(`${relative(modules, path)} still has the Claude account login`)
}

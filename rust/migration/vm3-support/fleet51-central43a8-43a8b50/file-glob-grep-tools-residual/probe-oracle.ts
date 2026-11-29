import { buildGlobCommand, sampleAcrossTopLevel, parseGrepMatches, parseGlobArgs, parseGrepArgs, formatGrepOutput, formatGlobOutput } from '/Users/devin/repos/deepseek-harness/packages/fs/tool-fs-search/src/index.ts'
import { retainGrepMatches } from '/Users/devin/repos/deepseek-harness/packages/fs/tool-fs-search/src/search-core.ts'

function capture<T>(fn: () => T): { ok: true; value: T } | { ok: false; error: string } {
  try { return { ok: true, value: fn() } } catch (error) { return { ok: false, error: error instanceof Error ? error.message : String(error) } }
}
const out = {
  sample_skewed_oracle: sampleAcrossTopLevel(['a/1','a/2','a/3','b/1'], 3, '.'),
  glob_unicode_command_oracle: buildGlobCommand({ pattern: 'é/*.ts' }),
  glob_ascii_command_oracle: buildGlobCommand({ pattern: 'src/**/*.ts' }),
  grep_scalar_record_oracle: capture(() => parseGrepMatches('42\n')),
  grep_fractional_line_oracle: capture(() => parseGrepMatches(JSON.stringify({type:'match',data:{path:{text:'a'},line_number:1.5,lines:{text:'x\n'}}})+'\n')),
  grep_negative_line_oracle: capture(() => parseGrepMatches(JSON.stringify({type:'match',data:{path:{text:'a'},line_number:-2,lines:{text:'x\n'}}})+'\n')),
  parse_glob_blank: capture(() => parseGlobArgs({ pattern: '   ' })),
  parse_grep_whitespace_pattern: capture(() => parseGrepArgs({ pattern: '   ' })),
  parse_grep_include_empty: capture(() => parseGrepArgs({ pattern: 'x', include: '' })),
  parse_grep_include_blank: capture(() => parseGrepArgs({ pattern: 'x', include: '   ' })),
}
console.log(JSON.stringify(out, null, 2))

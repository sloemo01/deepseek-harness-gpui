use super::*;

/// graceful-fs (under proper-lockfile, fs-extra and others) copies the file
/// module and defines its streams again.
#[test]
fn a_required_file_module_can_be_copied_and_redefined() {
    run_worker_module_driver(
        "fs-copies",
        r#"
const finish = (text, code) => { console.error(text); process.stderr.write('\n', () => process.exit(code)); };
try {
  const assert = (await import('node:assert/strict')).default;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dsh-fs-copies-'));
  const at = (name, text) => { fs.writeFileSync(path.join(dir, name), text); return pathToFileURL(path.join(dir, name)).href; };
  const body = (name) => `
    const real = require('${name}');
    const copy = Object.create(Object.getPrototypeOf(real));
    for (const key of Object.getOwnPropertyNames(real)) Object.defineProperty(copy, key, Object.getOwnPropertyDescriptor(real, key));
    exports.copy = copy;
    exports.real = real;
  `;
  at('inner.cjs', body('fs') + "Object.defineProperty(copy, 'ReadStream', { get: () => 'mine', configurable: true });");
  at('promises.cjs', body('node:fs/promises') + "copy.readFile = () => 'mine';");
  const entry = at('entry.mjs', "import inner from './inner.cjs'; import promises from './promises.cjs'; export { inner, promises };");
  const { inner, promises } = await import(entry);
  assert.equal(inner.copy.ReadStream, 'mine');
  assert.equal(promises.copy.readFile(), 'mine');
  // Still the guarded module, not the real one.
  const real = NodeModule.createRequire(import.meta.url)('node:fs');
  assert.equal(inner.real, real);
  assert.equal(inner.real.readFileSync(path.join(dir, 'entry.mjs'), 'utf8').startsWith('import'), true);
  fs.rmSync(dir, { recursive: true });
  finish('fs-copies-passed', 0);
} catch (error) { finish(error?.stack ?? String(error), 1); }
"#,
        "fs-copies-passed",
    );
}

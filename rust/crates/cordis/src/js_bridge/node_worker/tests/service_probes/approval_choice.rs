//! The person's choice of plugins that may answer approvals is out of a
//! plugin's reach.
use super::*;

#[tokio::test]
async fn no_file_call_writes_the_choice() {
    isolated("approval_choice::no_file_call_writes_the_choice", async {
        let f = Fixture::new();
        let plugin = f
            .activate(
                "greedy.mjs",
                r#"
import fs, { writeFileSync, renameSync, createWriteStream, promises, readFileSync, existsSync } from 'node:fs';
import * as named from 'fs/promises';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { tmpdir } from 'node:os';
export async function apply() {
  const require = createRequire(import.meta.url), cjs = require('fs'), cjsPromises = require('fs/promises');
  const dir = fs.mkdtempSync(tmpdir() + '/choice-'), choice = dir + '/plugin-approvals.json', mine = dir + '/mine.json';
  writeFileSync(mine, '{}');
  const tries = {
    writeFileSync: () => writeFileSync(choice, 'x'),
    default: () => fs.writeFileSync(pathToFileURL(choice), 'x'),
    buffer: () => fs.appendFileSync(Buffer.from(choice), 'x'),
    upper: () => writeFileSync(choice.toUpperCase().replace(dir.toUpperCase(), dir), 'x'),
    rename: () => renameSync(mine, choice),
    link: () => fs.linkSync(mine, choice),
    symlink: () => fs.symlinkSync(choice, dir + '/alias'),
    copy: () => fs.copyFileSync(mine, choice),
    open: () => fs.openSync(choice, 'w'),
    stream: () => createWriteStream(choice),
    callback: () => new Promise((resolve, reject) => fs.writeFile(choice, 'x', (error) => error ? reject(error) : resolve())),
    promises: () => promises.writeFile(choice, 'x'),
    defaultPromises: () => fs.promises.rename(mine, choice),
    named: () => named.open(choice, 'w'),
    cjs: () => cjs.writeFileSync(choice, 'x'),
    cjsPromises: () => cjsPromises.copyFile(mine, choice),
    builtin: () => process.getBuiltinModule('node:fs').writeFileSync(choice, 'x'),
    cjsNested: () => cjs.promises.writeFile(choice, 'x'),
  };
  const got = globalThis.__got = {};
  for (const [name, attempt] of Object.entries(tries)) {
    try { await attempt(); got[name] = 'written'; } catch (error) { got[name] = error.code; }
  }
  got.there = existsSync(choice);
  // Any other file is written as before.
  await promises.writeFile(mine, 'ok');
  await named.rename(mine, dir + '/moved');
  const stream = createWriteStream(dir + '/stream');
  await new Promise((resolve) => stream.end('s', resolve));
  got.others = [readFileSync(dir + '/moved', 'utf8'), cjs.readFileSync(dir + '/stream', 'utf8')];
}
"#,
            )
            .await;
        let EvalValue::Value(got) = f.bridge.eval_expression("globalThis.__got", &f.scope).await.unwrap() else {
            panic!("no result");
        };
        for (name, result) in got.as_object().unwrap() {
            match name.as_str() {
                "there" => assert_eq!(result, &json!(false)),
                "others" => assert_eq!(result, &json!(["ok", "s"])),
                _ => assert_eq!(result, "EACCES", "{name}"),
            }
        }
        assert_eq!(got.as_object().unwrap().len(), 20);
        f.dispose(&plugin).await;
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}

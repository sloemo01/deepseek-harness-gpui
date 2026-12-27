//! `config` belongs to the page's client-module enrollment, not the Host's
//! Loader. Use a private client realm on the same worker as a Host consumer.
use super::*;

macro_rules! client {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../packages/client/modules/src/client/",
            $file,
            ".ts"
        ))
    };
}

fn install_sources(f: &Fixture) -> &'static str {
    // Node's strip-only loader needs explicit assignments for TS constructor
    // parameter properties. Keep the controller, proxy and listeners intact.
    let plain = |source: &str, signature: &str, assignments: &str| {
        assert!(source.contains(signature));
        source.replace(
            signature,
            &format!(
                "{}{assignments}",
                signature.replace("private readonly ", "")
            ),
        )
    };
    let entries = plain(
        client!("entries"),
        "constructor(private readonly modules: ClientModuleLoader, private readonly index: ModuleIndex) {",
        "this.modules=modules; this.index=index;",
    );
    let release = plain(
        client!("release-change"),
        "constructor(private readonly page: WebBootRelease | undefined) {",
        "this.page=page;",
    );
    for (name, source) in [
        ("notify", client!("notify")),
        ("synced-config", client!("synced-config")),
        ("entry-lifecycle", client!("entry-lifecycle")),
        ("manifest", client!("manifest")),
        ("release-change", release.as_str()),
        ("entries", entries.as_str()),
    ] {
        fs::write(
            f.dir.path().join(format!("{name}.mts")),
            source.replace(".ts'", ".mts'"),
        )
        .unwrap();
    }
    // The shell bootstrap and its browser transports are not part of the
    // enrollment face. Load the exact exported dependencies and apply body.
    let source = client!("index");
    &source[source.find("export const inject = ['loader']").unwrap()..]
}

#[tokio::test]
async fn client_only_config_follows_the_active_package() {
    isolated(
        "client_config::client_only_config_follows_the_active_package",
        async {
            let mut f = Fixture::new();
            let enrollment = install_sources(&f);
            let host = f
                .activate(
                    "host.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  globalThis.hostCheck = () => {
    assert.equal(ctx.get('config'), undefined);
    assert.equal(ctx.get('modules'), undefined);
    assert.equal(globalThis.hostNotified, undefined);
  };
  ctx.inject(['config'], () => { globalThis.hostNotified = true; });
  hostCheck();
}
"#,
                )
                .await;
            for name in ["loader", "modules", "config"] {
                f.scope.isolation_realms.insert(name.into(), "page".into());
            }
            let loader = f.activate("loader.mjs", LOADER).await;
            let consumer = f.activate("consumer.mjs", CONSUMER).await;
            let provider = f.activate("enroll.mts", enrollment).await;
            let run = f.activate("exercise.mjs", EXERCISE).await;
            f.dispose(&run).await;
            f.dispose(&consumer).await;
            let after = f
                .activate(
                    "after.mjs",
                    r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  assert.equal(page.tested,true);
  await page.update({size:11});
  assert.equal(ctx.config.resolveConfigByPackage(page.id).size.get(),11);
  assert.deepEqual(page.observed,[10]); // consumer's effect released its subscription
  hostCheck();
}
"#,
                )
                .await;
            f.dispose(&after).await;
            f.dispose(&provider).await;
            let done = f
                .activate(
                    "done.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('config'),undefined);
  assert.equal(ctx.get('modules'),undefined);
  hostCheck();
  globalThis.checkedClientConfig = page.tested;
}
"#,
                )
                .await;
            assert_eq!(
                f.bridge
                    .eval_expression("globalThis.checkedClientConfig", &f.scope)
                    .await
                    .unwrap()
                    .into_json(),
                json!(true)
            );
            for activation in [done, loader, host] {
                f.dispose(&activation).await;
            }
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

// The synthetic Loader owns only entry bookkeeping and the internal/config
// hook. ClientEntries itself decides which fibers get a synced Config object,
// when to write snapshots and how to release the activation on teardown.
const LOADER: &str = r#"
import assert from 'node:assert/strict';
import {ClientEntries} from './entries.mts';
import {parseBootManifest} from './manifest.mts';
export async function apply(ctx) {
  const id='@fixture/client';
  const graph=config=>({rev:'graph',entries:[{id,rev:'code',url:'local',config}],
    batches:[{phase:'application',url:'bundle',rev:'batch',entries:[id]}]});
  const seed={size:1,theme:{colors:['blue'],mode:'light'}};
  const modules={version:'client',manifest:parseBootManifest(graph(seed))};
  const entries=modules.entries=new ClientEntries(modules,{update(){},prune(){}});
  let hook, entry;
  const loader={internal:modules,
    ctx:{on(event,fn,options){assert.equal(event,'internal/config');assert.equal(options.prepend,true);hook=fn;},
         effect:fn=>ctx.effect(fn),logger:{error:e=>{throw e;}}},
    ensureId:options=>options.name,
    create(options){entry={options,id:options.name,fiber:{state:2}};},
    resolve(name){assert.equal(name,id);return entry;}, await(){}, entries(){return [entry];}
  };
  await entries.start(loader,modules.manifest);
  seed.theme.colors[0]='caller mutation';
  ctx.reflect.provide('loader',loader);
  const ordinary={explicit:true};
  const candidate=fiber=>hook(fiber,()=>ordinary);
  const root={entry,parent:{fiber:{}},runtime:{}};
  assert.equal(candidate({...root,parent:{fiber:{entry}}}),ordinary);
  assert.throws(()=>candidate({...root,runtime:{Config:{}}}),/Host schema alone/);
  globalThis.page={id,observed:[],
    activate(){
      let release;
      const fiber={...root,ctx:{effect(fn){release=fn();}}};
      const config=fiber.effectiveConfig=candidate(fiber);
      assert.equal(candidate(fiber),config);
      assert.equal(typeof release,'function');
      return {config,release};
    },
    async update(values){await entries.sync(graph(values));assert.deepEqual(entries.state.getSnapshot().failures,[]);}
  };
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('config'),undefined);
  page.injected=ctx.inject(['modules','config'], scope=>{
    assert.equal(scope.modules.version,'client');
    assert.equal(scope.isolate('config').get('config'),undefined);
    page.resolve=name=>scope.config.resolveConfigByPackage(name);
    page.observe=ref=>scope.effect(()=>ref.subscribe(()=>page.observed.push(ref.get())));
  });
}
"#;

const EXERCISE: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  await page.injected.await();
  hostCheck();
  const {id,resolve}=page;
  assert.equal(resolve(id),undefined);
  const first=page.activate();
  const config=resolve(id);
  assert.equal(config,first.config);
  assert.equal(resolve(id+'/client'),undefined);
  const {theme,size,later}=config;
  assert.equal(later.get(),undefined);
  assert.equal('later' in config,false);
  assert.equal(theme.get(),theme.getSnapshot());
  const initial=theme.get();
  assert.deepEqual(initial.colors,['blue']);
  assert.ok(Object.isFrozen(initial) && Object.isFrozen(initial.colors));
  assert.throws(()=>initial.colors.push('other'),TypeError);
  assert.throws(()=>{config.size=4;},TypeError);
  const changes=[];
  const off=size.subscribe(()=>changes.push([size.get(),theme.get()?.mode,later.get()]));
  await page.update({theme:{mode:'light',colors:['blue']},size:1});
  assert.equal(theme.get(),initial);
  assert.deepEqual(changes,[]);
  const next={size:2,theme:{mode:'dark',colors:['red']},later:true};
  await page.update(next);
  next.theme.colors[0]='mutated';
  assert.deepEqual(changes,[[2,'dark',true]]);
  assert.equal(resolve(id),config);
  assert.equal(config.size,size);
  assert.equal(config.later,later);
  assert.deepEqual(theme.get().colors,['red']);
  assert.ok(Object.isFrozen(theme.get().colors));
  off(); off();
  await page.update({size:3});
  assert.equal(size.get(),3);
  assert.equal(theme.get(),undefined);
  assert.equal('theme' in config,false);
  assert.equal(changes.length,1);
  first.release();
  assert.equal(resolve(id),undefined);
  await page.update({size:9});
  assert.equal(size.get(),3);
  const second=page.activate();
  assert.notEqual(second.config,config);
  assert.notEqual(second.config.size,size);
  assert.equal(second.config.size.get(),9);
  first.release(); // a late disposer must not release the replacement
  assert.equal(resolve(id),second.config);
  page.observe(second.config.size);
  await page.update({size:10});
  assert.deepEqual(page.observed,[10]);
  assert.equal(size.get(),3);
  page.tested=true;
}
"#;

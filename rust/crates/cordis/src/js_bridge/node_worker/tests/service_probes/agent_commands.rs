//! Commands registered through one agent's context, and who is told of a change.

use super::*;

/// rc.4 has a layer of commands per agent, tells of a change inside the call
/// that makes it, and ends an agent's commands with the scope they were
/// registered in.
#[test]
fn a_command_for_one_agent_shadows_it_there_only() {
    run_worker_module_driver(
        "agent-commands",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const sent = [];
  hostServiceCall = async (service, params) => {
    if (!service.startsWith('agents/')) return undefined;
    await new Promise((resolve) => setTimeout(resolve, 1));
    sent.push([service.slice('agents/'.length), params.agentId, params.capture?.name ?? params.registrationId]);
    return null;
  };
  const settle = () => new Promise((resolve) => setTimeout(resolve, 40));
  const row = (name) => ({ name, description: `Host ${name}`, definitionId: `host-${name}` });
  hostRowsSync = (service, params) => (service !== 'commands/native' ? undefined : {
    global: [row('export'), row('goal')], ...(params.agentId === 'bot' ? { agent: [row('private')] } : {}),
  });
  const command = (name, text = 'Not here') => ({ name, description: text, handler: () => ({ kind: 'error', text }) });
  const registry = makeCommandsProjection();
  serviceRegistry.commands = registry;
  applyAgentSnapshot([{ id: 'bot', scopeKey: '1' }, { id: 'other', scopeKey: '2' }]);
  const [bot, other] = [mirrorAgent('bot'), mirrorAgent('other')];
  const shown = (agent, name = 'export') => registry.find(agent, name)?.description;
  let heard = 0;
  workerEvents.on('commands/change', () => { heard += 1; });
  const told = () => { const count = heard; heard = 0; return count; };

  let child;
  const scope = bot.ctx.plugin({ apply(ctx) { child = ctx; } });
  const commands = child.get('commands');
  const lift = commands.register(command('export'));
  assert.equal(told(), 1, 'told once, before register returns');
  assert.deepEqual([shown(bot), shown(other), shown(undefined)], ['Not here', 'Host export', 'Host export']);
  assert.deepEqual(commands.list(bot).map((entry) => entry.name), ['export', 'goal', 'private']);
  assert.equal((await registry.find(bot, 'export').handler({})).text, 'Not here');

  // Taken in this agent's layer, by a plugin or by the Host.
  const inScope = (name) => ({ message: `command "${name}" is already registered in this scope` });
  assert.throws(() => commands.register(command('export')), inScope('export'));
  assert.throws(() => bot.ctx.commands.register(command('private')), inScope('private'));
  // Taken for everyone.
  assert.throws(() => registry.register(command('goal')), {
    message: 'command "goal" is already registered (for a per-agent variant, mount a command-injected plugin under that agent\'s `agent.ctx`)',
  });
  // Not taken by a plugin that starts at its first use: it registers what
  // stood in for it.
  const native = hostRowsSync;
  hostRowsSync = (...asked) => {
    const rows = native(...asked);
    return rows && { ...rows, global: [...rows.global, { ...row('later'), standIn: true }] };
  };
  await settle();
  assert.equal(shown(other, 'later'), 'Host later');
  assert.equal('standIn' in registry.find(other, 'later'), false);
  registry.register(command('later'))();
  hostRowsSync = native;
  await settle();
  told();
  // Taken in a preset.
  const preset = { commandScope: 7, commandCaptures: [], disposers: [], active: true };
  activationContext.run(preset, () => {
    registry.register(command('export'));
    assert.throws(() => registry.register(command('export')), inScope('export'));
    preset.commandCaptures.length = 0;
    preset.disposers.splice(0)[0]();
  });
  assert.equal(told(), 2, 'a refused registration is not a change');
  await settle();
  assert.deepEqual(sent.splice(0), [['registerCommand', 'bot', 'export']]);

  // Another agent's variant is its own.
  await other.ctx.inject(['commands'], (scoped) => { scoped.commands.register(command('export', 'Elsewhere')); });
  assert.deepEqual([shown(bot), shown(other)], ['Not here', 'Elsewhere']);

  // Taken back and registered again the same, as on each change: both are told
  // here, and the Host has nothing to do.
  told();
  lift();
  assert.deepEqual([told(), shown(bot)], [1, 'Host export']);
  lift();
  assert.equal(told(), 0, 'the second time it is not a change');
  await settle();
  sent.length = 0;
  let again = commands.register(command('export'));
  await settle();
  assert.deepEqual(sent.splice(0), [['registerCommand', 'bot', 'export']]);
  for (let round = 0; round < 50; round += 1) {
    again();
    again = commands.register(command('export', 'Not here'));
  }
  assert.equal(told(), 101);
  await settle();
  assert.deepEqual(sent, []);
  // What changed reaches it.
  again();
  commands.register(command('export', 'Not now'));
  await settle();
  assert.deepEqual(sent.splice(0).map(([service]) => service), ['unregisterCommand', 'registerCommand']);

  // A listener that fails is logged. The others hear of the change, and it stands.
  const stop = [
    workerEvents.on('commands/change', () => { throw new Error('refuses'); }, { prepend: true }),
    workerEvents.on('commands/change', async () => { throw new Error('rejects'); }, { prepend: true }),
  ];
  told();
  commands.register(command('goal'));
  assert.deepEqual([told(), shown(bot, 'goal')], [1, 'Not here']);
  for (const off of stop) off();
  await settle();
  sent.length = 0;

  // The commands end with the scope they were registered in.
  await scope.dispose();
  assert.equal(told(), 2);
  assert.deepEqual([shown(bot), shown(bot, 'goal'), shown(other)], ['Host export', 'Host goal', 'Elsewhere']);
  assert.throws(() => commands.register(command('export')));
  await settle();
  assert.deepEqual(sent.map(([service, agent]) => [service, agent]), [
    ['unregisterCommand', 'bot'], ['unregisterCommand', 'bot'],
  ]);
  // And with their agent.
  applyAgentSnapshot([{ id: 'bot', scopeKey: '1' }]);
  assert.equal(shown(other), 'Host export');

  // A plugin's own registry is handed out as it is.
  const replaced = { register: () => 'theirs' };
  serviceRegistry.commands = replaced;
  assert.equal(bot.ctx.get('commands').register(command('export')), 'theirs');
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('agent-commands-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "agent-commands-passed",
    );
}

/// The Host still holds an agent's command after the worker was stopped for
/// being idle, and running it wakes the plugin.
#[tokio::test(flavor = "current_thread")]
async fn an_agents_command_survives_an_idle_stop() {
    let directory = probe_dir("idle-stop-agent-commands");
    fs::write(
        directory.join("shield.mjs"),
        r#"
export const inject = ['agents'];
export function apply(ctx) {
  ctx.on('agent/created', ({ agent }) => {
    agent.ctx.plugin({ apply(child) {
      child.get('commands').register({ name: 'export', description: 'Not here', handler: ({ rawInput }) => ({ kind: 'error', text: `not here:${rawInput}` }) });
    } });
  });
}
"#,
    )
    .unwrap();
    let bridge = NodeJsBridge::default();
    let handler = Arc::new(IdleMirrorHandler {
        calls: std::sync::Mutex::default(),
        replies: std::sync::Mutex::default(),
    });
    bridge.add_host_service_handler(handler.clone());
    let mut scope = EvalScope::new();
    scope.service_names.extend(["agents".into(), "commands".into()]);
    let spec = JsPluginSpec::new("shield", "./shield.mjs").with_base_url(directory.to_string_lossy().into_owned());
    // The chat is open already, as when the app mounts its rows again.
    bridge.begin_remount().await;
    bridge.activate_plugin(&spec, &scope).await.unwrap();
    bridge.finish_remount().await;
    let mut held = Vec::new();
    for _ in 0..200 {
        held = handler.replies.lock().unwrap().clone();
        if !held.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(held.len(), 1, "{:?}", handler.calls.lock().unwrap());
    assert_eq!([&held[0]["agentId"], &held[0]["capture"]["name"]], ["agent-a", "export"]);
    let callback = held[0]["capture"]["callbackId"].as_str().unwrap().to_owned();

    bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();
    let facts = JsCommandInvocationFacts {
        command_id: "command".into(),
        raw_input: " now".into(),
        attachments: json!([]),
        agent: json!({ "id": "agent-a" }),
    };
    let answer = bridge.invoke_command(&callback, "run", facts).await.unwrap();
    assert_eq!(answer, json!({ "kind": "error", "text": "not here: now" }));
    assert!(bridge.last_restart_duration().is_some());
    // The replay registers it again, which the Host is not told.
    assert_eq!(handler.replies.lock().unwrap().len(), 1);
    assert!(!handler.calls.lock().unwrap().iter().any(|service| service == "agents/unregisterCommand"));
    bridge.shutdown().await.unwrap();
    fs::remove_dir_all(directory).unwrap();
}

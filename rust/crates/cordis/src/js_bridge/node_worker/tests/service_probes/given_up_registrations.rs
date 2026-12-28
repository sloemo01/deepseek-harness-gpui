use super::*;

/// A plugin may register, take it back and register again while it starts. The
/// Host is told of what is left, or it would refuse the second as a duplicate.
#[test]
fn what_a_plugin_gives_up_while_it_starts_is_not_reported() {
    run_worker_module_driver(
        "given-up-registrations",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const sent = [];
  hostServiceCall = async (service, params) => { sent.push([service, params.capture?.name ?? params.callbackId]); };
  const activation = {
    commandScope: undefined, committed: false, active: true, disposers: [], captureOrder: [], nextCaptureSeq: 1,
    toolCaptures: [], commandCaptures: [], promptSectionCaptures: [], webRouteCaptures: [], webUpgradeCaptures: [],
    webIndexTapCaptures: [], guardViolations: [],
  };
  const tools = makeToolsProjection();
  const commands = makeCommandsProjection();
  const prompt = makeSystemPromptProjection();
  const kinds = {
    toolCaptures: () => tools.register({ name: 'import_chat', description: 'x', parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => 'x' }),
    commandCaptures: () => commands.register({ name: 'import', description: 'x', handler: () => ({ kind: 'success' }) }),
    promptSectionCaptures: () => prompt.section({ name: 'import', order: 5, text: 'x' }),
    webRouteCaptures: () => captureWebRoute('exact', '/import', { handler() {} }),
    webUpgradeCaptures: () => captureWebUpgrade('/import/live', () => {}, 'required'),
    webIndexTapCaptures: () => captureWebIndexTap((html) => html),
  };
  await activationContext.run(activation, async () => {
    for (const [captures, register] of Object.entries(kinds)) {
      const first = register();
      const given = activation[captures][0].callbackId;
      first();
      assert.deepEqual(activation[captures], [], captures);
      register();
      first();
      assert.equal(activation[captures].length, 1, `${captures}: giving up twice leaves the second`);
      assert.notEqual(activation[captures][0].callbackId, given, captures);
    }
  });
  // One entry each, so that a recorded start replays what is left.
  assert.deepEqual(activation.captureOrder.map((entry) => entry.kind),
    ['tool', 'command', 'promptSection', 'webRoute', 'webUpgrade', 'webIndexTap']);

  // After the report, the Host is told of the removal instead.
  activation.committed = true;
  followRegistrations(activation);
  const reported = activation.toolCaptures[0].callbackId;
  for (const dispose of activation.disposers.splice(0)) dispose();
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.ok(sent.some(([service, id]) => service === 'registrations/remove' && id === reported));
  assert.equal(activation.toolCaptures.length, 1);
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('given-up-registrations-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "given-up-registrations-passed",
    );
}

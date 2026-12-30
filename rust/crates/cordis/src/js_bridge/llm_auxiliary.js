// The model the person chose in Settings for a task whose plugin runs here.
// These plugins are older than the choice, so their model calls get it here.

// Null changes nothing. Any other failure stops the task: another model can be
// another account.
async function auxiliaryChoice(task, { provider, model }) {
  try {
    return await hostServiceCall('auxiliaryModel/select', { task, provider, model });
  } catch (error) {
    // A Host without these settings.
    if (String(error?.message).startsWith('unknown worker service call')) return null;
    throw error;
  }
}

function routeAuxiliaryModels(runtime) {
  const { prepareCall, stream } = runtime;
  // The Timeline prepares a report call with the chat's model and names no
  // purpose there, so its package says which task it is.
  runtime.prepareCall = async function (config, signal, configure) {
    const dir = activationContext.getStore()?.packageDir;
    const timeline = typeof dir === 'string' && /(?:^|[\\/])dsh-timeline[\\/]lib$/.test(dir);
    const choice = timeline ? await auxiliaryChoice('timeline-report', config) : null;
    if (!choice) return prepareCall.call(this, config, signal, configure);
    const { provider, model, reasoningEffort } = choice;
    const effort = reasoningEffort === undefined ? configure
      : (controls, info) => ({ ...(configure === undefined ? controls : configure(controls, info)), reasoningEffort });
    return prepareCall.call(this, { ...config, provider, model }, signal, effort);
  };
  runtime.stream = function (options) {
    if (options?.purpose !== 'auto-review') return stream.call(this, options);
    const send = (next) => stream.call(this, next);
    return (async function* () {
      const choice = await auxiliaryChoice('auto-review', options);
      yield* send(choice ? { ...options, ...choice } : options);
    })();
  };
}

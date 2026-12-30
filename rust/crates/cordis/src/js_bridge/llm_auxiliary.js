// The model the person chose in Settings for a task whose plugin runs here.
// A plugin of 0.4.0 asks `ctx.auxiliaryModel` for it. The calls of an older one
// get the choice on their way to the provider.
const askedAuxiliaryTasks = new Map();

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
    const choice = timeline && !askedAuxiliaryTasks.has('timeline-report')
      ? await auxiliaryChoice('timeline-report', config) : null;
    if (!choice) return prepareCall.call(this, config, signal, configure);
    const { provider, model, reasoningEffort } = choice;
    const effort = reasoningEffort === undefined ? configure
      : (controls, info) => ({ ...(configure === undefined ? controls : configure(controls, info)), reasoningEffort });
    return prepareCall.call(this, { ...config, provider, model }, signal, effort);
  };
  runtime.stream = function (options) {
    if (options?.purpose !== 'auto-review' || askedAuxiliaryTasks.has('auto-review')) return stream.call(this, options);
    const send = (next) => stream.call(this, next);
    return (async function* () {
      const choice = await auxiliaryChoice('auto-review', options);
      yield* send(choice ? { ...options, ...choice } : options);
    })();
  };
}

// Without a choice a task keeps the model that its plugin names.
function makeAuxiliaryModelProjection() {
  const failed = (message, code) => Object.assign(new Error(message), { name: 'AuxiliaryModelError', code });
  const preferences = new Map();
  const checkDeclaration = (task) => {
    const first = askedAuxiliaryTasks.get(task.id)?.[0];
    if (first && !isDeepStrictEqual({ ...first, rowId: undefined }, { ...task, rowId: undefined })) {
      throw failed(`Conflicting declarations for auxiliary task "${task.id}"`, 'AUXILIARY_TASK_CONFLICT');
    }
  };
  return {
    __bridgeProjection: 'auxiliaryModel',
    tasks: askedAuxiliaryTasks,
    preferences,
    checkDeclaration,
    list: () => [...askedAuxiliaryTasks.values()].map(([first]) => first),
    previewAutomatic: () => 'primary',
    register(task) {
      checkDeclaration(task);
      const owners = askedAuxiliaryTasks.get(task.id) ?? [];
      owners.push(task);
      askedAuxiliaryTasks.set(task.id, owners);
      // The Host keeps the choice of every task it knows.
      preferences.set(task.id, () => undefined);
      return () => {
        owners.splice(owners.indexOf(task), 1);
        if (owners.length > 0) return;
        askedAuxiliaryTasks.delete(task.id);
        preferences.delete(task.id);
      };
    },
    async select(task, _warn, primary, signal) {
      signal?.throwIfAborted();
      let named;
      let unnamed = failed('Select a primary model or set an auxiliary model.', 'AUXILIARY_MODEL_UNAVAILABLE');
      try {
        named = typeof primary === 'function' ? await primary() : primary;
      } catch (error) {
        unnamed = error;
      }
      const { provider = '', model = '' } = named ?? {};
      const chosen = await auxiliaryChoice(task.id, { provider, model }) ?? { provider, model };
      signal?.throwIfAborted();
      if (!chosen.provider || !chosen.model) throw unnamed;
      const { reasoningEffort } = chosen;
      return {
        route: { provider: chosen.provider, model: chosen.model },
        ...(reasoningEffort === undefined ? {} : { requestedEffort: reasoningEffort }),
        configure(controls, info) {
          const effort = reasoningEffort ?? (task.defaultEffort === 'lowest' ? info.reasoning?.efforts?.[0]?.id : undefined);
          return effort === undefined ? controls : { ...controls, reasoningEffort: effort };
        },
      };
    },
  };
}

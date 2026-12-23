// Reads of services whose work is the Host's.

// Oracle `PluginPackages`: the Host knows which directory of the profile owns a
// package. Its table is replaced only by the Host, so `resolution`, `replace`
// and `refresh` are left out.
function makePluginPackagesProjection() {
  const packages = new Map();
  return {
    __bridgeProjection: 'pluginPackages',
    packageOf(specifier, parentURL) {
      const found = hostServiceCallSync('pluginPackages/packageOf', { specifier, parentURL: String(parentURL) }) ?? undefined;
      if (found === undefined) return undefined;
      const { version, ...rest } = found;
      const read = { ...rest, version: version ?? undefined };
      const key = JSON.stringify([read.dir, read.name]);
      if (!isDeepStrictEqual(packages.get(key), read)) packages.set(key, read);
      return packages.get(key);
    },
    metaOf(specifier, parentURL) {
      return hostServiceCallSync('pluginPackages/metaOf', { specifier, parentURL: String(parentURL) }) ?? undefined;
    },
  };
}

// Oracle `ComputerUseRegistry`: the Host's own provider holds its one place.
function makeComputerUseProjection() {
  return {
    __bridgeProjection: 'computerUse',
    get providerName() {
      return hostServiceCallSync('computerUse/providerName', {}) ?? undefined;
    },
    register(name) {
      const active = this.providerName;
      throw new Error(active === undefined
        ? `service "computerUse" is native-only in this build; member "register" is not bridged (provider ${JSON.stringify(name)})`
        : `computer use provider "${active}" is already registered`);
    },
  };
}

function remoteErrorOf(code, message, details, cause) {
  return Object.assign(new Error(message, { cause }), { name: 'RemoteError', isDSHRemoteError: true, code, details });
}

// Oracle `SubagentService.selectModelByUser`: only a model its provider lists,
// and only the failures the caller can act on keep their reason.
async function selectSubagentModelByUser(subagents, request, signal) {
  const { childSessionId, provider, model, reasoningEffort } = request ?? {};
  if ([childSessionId, provider, model].some((id) => typeof id !== 'string' || id.length === 0)) {
    throw remoteErrorOf('gateway/bad-request', 'invalid payload for subagent.selectModel', {});
  }
  const refuse = (code, message, cause) => remoteErrorOf(code, message, { childSessionId }, cause);
  try {
    installBridgeProjections({ serviceNames: ['llm'] });
    if (!await serviceRegistry.llm.isModelInCatalog(provider, model)) {
      throw Object.assign(new Error(`provider "${provider}" does not list model "${model}"`), { code: 'MODEL_UNAVAILABLE' });
    }
    const selection = { provider, model, ...(reasoningEffort === undefined ? {} : { reasoningEffort }) };
    return { selected: await subagents.selectModel(childSessionId, selection, { kind: 'user' }, signal) };
  } catch (error) {
    if (signal?.aborted) throw remoteErrorOf('gateway/cancelled', 'subagent model selection was cancelled', {}, error);
    if (error?.name === 'LlmError') throw refuse('subagent/model-unavailable', error.message, error);
    switch (error?.code) {
      case 'MODEL_UNAVAILABLE':
        throw refuse('subagent/model-unavailable', 'the selected subagent model is unavailable; choose another model or retry', error);
      case 'NOT_RESUMABLE':
        throw refuse('subagent/not-resumable', 'subagent does not support model selection', error);
      case 'CONTINUATION_UNAVAILABLE':
        throw refuse('subagent/model-selection-unavailable', 'subagent model selection is temporarily unavailable', error);
      default:
        throw remoteErrorOf('gateway/internal', 'subagent model selection failed', {}, error);
    }
  }
}

// The forge package in the app takes a provider with flat members. A provider
// in the 0.4.0 form hands them over in groups, so `register` flattens it.
function flatForgeProvider(provider) {
  const flat = {};
  const take = (group, member, name = member) => {
    if (typeof group?.[member] === 'function') flat[name] = group[member].bind(group);
  };
  const { status, actions, code, review, discussion, viewer } = provider;
  for (const name of ['forge', 'hosts', 'label', 'changeRequestNoun']) flat[name] = provider[name];
  for (const name of ['repositoryFromRemote', 'changeRequestFromUrl', 'changeRequestUrl', 'readiness']) take(provider, name);
  for (const name of ['fetch', 'fetchChecks']) take(status, name);
  take(status.briefs, 'fetchBriefs');
  flat.snapshotBatchSize = status.snapshotBatchSize;
  flat.briefBatchSize = status.briefs?.briefBatchSize;
  for (const name of ['markReady', 'merge', 'changeState', 'setAutoMerge', 'updateBranch', 'rerunChecks']) take(actions, name);
  for (const name of ['requestReviews', 'reviewerCandidates']) take(actions.reviewers, name);
  for (const name of ['diff', 'fileText', 'fileUrl', 'mergeBase']) take(code, name);
  for (const name of ['commits', 'compare']) take(code.history, name);
  take(review, 'read', 'readReview');
  take(review, 'write', 'writeReview');
  take(review, 'submit', 'submitReview');
  for (const name of ['viewedFiles', 'setViewed']) take(review?.viewed, name);
  for (const name of ['readDescription', 'readActivity', 'addComment']) take(discussion, name);
  if (viewer !== undefined) {
    flat.viewer = viewer;
    take(viewer, 'list', 'listForViewer');
    take(viewer, 'count', 'countForViewer');
  }
  // The package in the app expects a lookup that fails to throw.
  flat.findByHead = async (...args) => {
    const found = await provider.findByHead(...args);
    if (Array.isArray(found) || found?.code === undefined) return found;
    throw Object.assign(new Error(found.message ?? found.code), { code: found.code });
  };
  return flat;
}

const isGroupedForgeProvider = (provider) =>
  typeof provider?.status?.fetch === 'function' && typeof provider.actions === 'object' && typeof provider.code === 'object';

const groupedForgeServices = new WeakSet();

function takeGroupedForgeProviders(service) {
  const register = service.prototype.register;
  if (typeof register !== 'function' || groupedForgeServices.has(service)) return;
  groupedForgeServices.add(service);
  service.prototype.register = function (provider) {
    if (!isGroupedForgeProvider(provider)) return register.call(this, provider);
    const held = flatForgeProvider(provider);
    const dispose = register.call(this, held);
    const { forge } = held;
    // The 0.4.0 handle also swaps the provider, without a moment in which the family has none.
    dispose.replace = (next) => {
      if (this.providers.get(forge)?.provider !== held) {
        throw new Error(`forge: the withdrawn registration of "${forge}" cannot replace its provider`);
      }
      if (next.forge !== forge) throw new Error(`forge: the registration of "${forge}" cannot serve "${next.forge}"`);
      const hosts = new Set(next.hosts.map((host) => host.toLowerCase()));
      for (const { provider: other } of this.providers.values()) {
        const taken = other !== held && other.hosts.find((host) => hosts.has(host.toLowerCase()));
        if (taken) throw new Error(`forge: host "${taken}" is already served by the "${other.forge}" provider`);
      }
      const flat = flatForgeProvider(next);
      for (const name of Object.keys(held)) delete held[name];
      Object.assign(held, flat);
      for (const watch of [...(this.watches?.values() ?? [])]) {
        if (watch.ref.repository.forge === forge) this.refresh(watch.ref);
      }
      this.providersChanged?.(forge);
    };
    return dispose;
  };
}

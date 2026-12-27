// Only the desktop Host's successful route registration supplies this event.
// Never infer import from the package name, an EvalScope snapshot or a JS RPC.
let importLimitsGeneration = 0n;
let importLimitsService;
function applyImportLimitsSeat(marker, disposed = false) {
  const generation = dataGenerationNumber(marker?.generation);
  if (!generation || generation < importLimitsGeneration
      || (generation === importLimitsGeneration && !disposed)) return;
  if (!disposed && (marker.maxUploadBytes !== 33554432 || marker.maxSessions !== 1000
      || marker.account !== false || marker.disposed === true)) return;
  importLimitsGeneration = generation;
  const name = 'deepseekChatImport';
  const old = importLimitsService;
  importLimitsService = undefined;
  if (old && serviceRegistry[name] === old) {
    delete serviceRegistry[name];
    serviceOwners.delete(name);
  }
  // The original profile can own this service. Do not overwrite or remove it.
  if (disposed || serviceOwners.has(name) || serviceRegistry[name] !== undefined) return;
  const { maxUploadBytes, maxSessions, account } = marker;
  const service = {
    __bridgeProjection: name,
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    limits(signal) {
      signal.throwIfAborted();
      // Ordinary plugin calls have no Typert invocation. An undeclared
      // accessor throws on a Cordis proxy; test presence before reading it.
      const ctx = this?.ctx;
      const invocation = ctx && 'invocation' in ctx ? ctx.invocation : undefined;
      if (invocation != null && invocation.peer?.principal?.kind !== 'owner') {
        throw Object.assign(new Error('only the owner may import DeepSeek chat exports'),
          { code: 'deepseekChatImport/owner-only', details: {} });
      }
      if (service !== importLimitsService || serviceRegistry[name] !== service) {
        throw new Error('deepseekChatImport: service is no longer connected');
      }
      return { maxUploadBytes, maxSessions, account };
    },
  };
  importLimitsService = service;
  serviceRegistry[name] = service;
  serviceOwners.set(name, 'bridge-projection');
  firePendingInjects();
}

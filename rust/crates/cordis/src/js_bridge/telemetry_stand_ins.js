// The original's telemetry services, for plugins that look for them or call
// them. DSH sends no usage data, so events are accepted and dropped here, and
// nothing in this file reaches the Host or the network.

function telemetryOff() {
  if (telemetryOff.told) return;
  telemetryOff.told = true;
  process.stderr.write('dsh: a plugin reported a telemetry event; this app sends none\n');
}

// Oracle `ProductTelemetry`.
function makeProductTelemetryStandIn() {
  return { __bridgeProjection: 'productTelemetry', emit(record) { void record; telemetryOff(); } };
}

// Oracle `ProductAnalytics` where the policy is off.
function makeProductAnalyticsStandIn() {
  return {
    __bridgeProjection: 'productAnalytics',
    enabled: () => false,
    async *watchPolicy(signal) {
      if (signal.aborted) return;
      yield false;
      if (!signal.aborted) await new Promise((resolve) => { signal.addEventListener('abort', resolve, { once: true }); });
    },
    async report(event) { void event; telemetryOff(); },
  };
}

// Oracle `RemoteConfig` before its first successful request.
function makeRemoteConfigStandIn() {
  const defaults = Object.freeze({
    source: 'default', configuration: undefined,
    features: Object.freeze({ auto_enable_experimental_plugins: false }), lastSuccessAt: undefined,
  });
  return {
    __bridgeProjection: 'remoteConfig',
    get: () => defaults,
    subscribe(listener) {
      const failed = () => { process.stderr.write('remoteConfig: a subscriber failed\n'); };
      try { void Promise.resolve(listener(defaults)).catch(failed); } catch { failed(); }
      return () => {};
    },
  };
}

// Oracle `OTel`: its two reporters are what would open a connection.
function makeOtelStandIn() {
  return {
    __bridgeProjection: 'otel',
    createEventReporter(options) {
      void options;
      return { emit(record) { void record; telemetryOff(); }, async shutdown(signal) { void signal; } };
    },
    createSessionLogReporter(options) {
      void options;
      return {
        reportSessionLogBatch(batch) { void batch; telemetryOff(); },
        stopPending() {},
        async shutdown() {},
      };
    },
    // Facts that are not settled stay out, as in the original.
    snapshotExecutionEnvironment(session) { void session; return {}; },
    async settleExecutionEnvironment(session, signal) { void session; void signal; return {}; },
  };
}

const TELEMETRY_STAND_INS = {
  productTelemetry: makeProductTelemetryStandIn,
  productAnalytics: makeProductAnalyticsStandIn,
  remoteConfig: makeRemoteConfigStandIn,
  otel: makeOtelStandIn,
};

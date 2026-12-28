(names) => {
  // Look only at declarations. `ctx.get` can return a truthy native-only
  // proxy; arbitrary property reads can throw or fabricate a callable.
  function shape(value, service) {
    const methods = [], properties = [], seen = new Set();
    for (let target = value; target && target !== Object.prototype && target !== Function.prototype;
         target = Object.getPrototypeOf(target)) {
      for (const name of Object.getOwnPropertyNames(target)) {
        if (name === 'constructor' || name === '__bridgeProjection' || seen.has(name)) continue;
        seen.add(name); // A field/getter can shadow a prototype method.
        const descriptor = Object.getOwnPropertyDescriptor(target, name);
        if (!descriptor || (!('value' in descriptor) && !descriptor.get)) continue;
        if (typeof descriptor.value === 'function') {
          // Explicit throwing shims (e.g. remoteAccess.registerPolicy) have
          // callable descriptors too. Do not invoke them or any getters.
          if (Function.prototype.toString.call(descriptor.value).includes('native-only in this build')) continue;
          methods.push(name);
        } else if (service === 'sessionLogDeepSeek' && name === 'registerExclusion' &&
                   target === value && descriptor.get && Object.isFrozen(value) &&
                   Object.getOwnPropertyDescriptor(value, '__bridgeProjection')?.value === service &&
                   /^get\s+registerExclusion\s*\(\s*\)\s*\{\s*return\s+registerExclusion\s*;?\s*\}$/.test(
                     Function.prototype.toString.call(descriptor.get))) {
          // session_log_exclusions.js exposes its closed-over method through
          // this exact frozen accessor so the caller proxy can bind it. Its
          // behavior is tested in log_exclusions.rs; never execute a getter.
          methods.push(name);
        }
        // A TypeScript property signature can be function-valued. It does
        // not follow that a property can satisfy a method signature.
        properties.push(name);
      }
    }
    return { methods, properties };
  }
  const fallback = new Proxy({}, { get: () => () => {} });
  const shadow = Object.create({ method() {} }, { method: { get() { throw Error('getter invoked'); } } });
  if (shape(fallback).properties.length || shape(shadow).methods.length ||
      !shape(shadow).properties.includes('method')) throw Error('invalid worker shape detector');
  const wrongGetter = Object.freeze({
    __bridgeProjection: 'sessionLogDeepSeek',
    get registerExclusion() { throw Error('getter invoked'); },
  });
  if (shape(wrongGetter, 'sessionLogDeepSeek').methods.length) throw Error('unexpected getter accepted');
  const rows = [];
  for (const name of names) {
    const value = ctx.get(name);
    if (!value || !['object', 'function'].includes(typeof value)) continue;
    const { methods, properties } = shape(value, name);
    // Transport metadata alone must never grant a service, even when a
    // synthetic generation marker has the same name as an original field.
    if (!methods.length && typeof value !== 'function') continue;
    rows.push(`runtime/service/${name}`);
    for (const method of methods) rows.push(`runtime/member/${name}/${method}`);
    for (const field of properties) rows.push(`runtime/property/${name}/${field}`);
  }
  return rows;
}

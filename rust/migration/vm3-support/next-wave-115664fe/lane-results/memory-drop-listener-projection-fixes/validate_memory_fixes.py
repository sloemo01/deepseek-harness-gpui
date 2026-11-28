#!/usr/bin/env python3
"""Static lane validation for the three assigned memory-boundedness fixes."""
import json
from pathlib import Path

ROOT = Path('/Users/devin/dsh7-lane-memory-drop-listener-projection-fixes')
CENTRAL = Path('/Users/devin/dsh-main-115664')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
OUT = Path(__file__).parent / 'static-validation.json'

def text(root, relative):
    return (root / relative).read_text()

def line_of(source, needle, start=1):
    for number, line in enumerate(source.splitlines(), 1):
        if number >= start and needle in line:
            return number
    return None

paths = {
    'control': 'rust/crates/api/session-controller/src/units/u002/control.rs',
    'listeners': 'rust/crates/api/session-controller/src/units/u002/listeners.rs',
    'projections': 'rust/crates/api/session-controller/src/units/u003/projections.rs',
    'manager': 'rust/crates/api/session-controller/src/units/u003/manager.rs',
}
oracle_paths = {
    'control': 'packages/api/session-controller/src/control.ts',
    'listener': 'packages/api/session-controller/src/history/listener.ts',
    'manager': 'packages/api/session-controller/src/client/sessions/manager.ts',
    'projection_store': 'packages/api/session-controller/src/client/sessions/projection-store.ts',
}

fixed = {name: text(ROOT, path) for name, path in paths.items()}
central = {name: text(CENTRAL, path) for name, path in paths.items()}
oracle = {name: text(ORACLE, path) for name, path in oracle_paths.items()}

checks = []

def check(defect, name, passed, evidence, rust_path=None, rust_line=None, oracle_path=None, oracle_line=None):
    checks.append({
        'defect': defect,
        'check': name,
        'passed': bool(passed),
        'evidence': evidence,
        'rust_path': rust_path,
        'rust_line': rust_line,
        'oracle_path': oracle_path,
        'oracle_line': oracle_line,
    })

check(
    'MEM-CONTROL-STREAM-DROP',
    'central defect shape: raw receiver had no owner Drop unregistration',
    'pub fn control(&self) -> UnboundedReceiver<SessionControlFrame>' in central['control']
        and 'impl Drop for SessionControlStream' not in central['control'],
    'central returned a raw UnboundedReceiver and only retained failed senders during broadcast',
    paths['control'],
    line_of(central['control'], 'pub fn control(&self) -> UnboundedReceiver'),
    oracle_paths['control'],
    line_of(oracle['control'], 'this.streams.delete(queue)'),
)
check(
    'MEM-CONTROL-STREAM-DROP',
    'fixed stream Drop removes exactly its registration',
    all(needle in fixed['control'] for needle in [
        'pub struct SessionControlStream',
        'impl Drop for SessionControlStream',
        '.retain(|(id, _)| *id != self.id)',
        'dropping_control_stream_unregisters_without_waiting_for_broadcast',
    ]),
    'worktree wraps the receiver, implements Stream, and unregisters by generation id in Drop',
    paths['control'],
    line_of(fixed['control'], 'impl Drop for SessionControlStream'),
    oracle_paths['control'],
    line_of(oracle['control'], '} finally {'),
)
check(
    'MEM-LISTENER-BUFFER-DROP',
    'central defect shape: ListenerBuffer had disposal but no Drop implementation',
    'impl<T> Drop for ListenerBuffer<T>' not in central['listeners']
        and 'pub fn dispose(&self)' in central['listeners'],
    'central required explicit dispose; dropping the owner abandoned owned cleanup/subscriptions',
    paths['listeners'],
    line_of(central['listeners'], 'pub fn dispose(&self)'),
    oracle_paths['listener'],
    line_of(oracle['listener'], '[Symbol.dispose](): void', 176),
)
check(
    'MEM-LISTENER-BUFFER-DROP',
    'fixed ListenerBuffer Drop disposes exactly once',
    all(needle in fixed['listeners'] for needle in [
        'impl<T> Drop for ListenerBuffer<T>',
        'self.dispose();',
        'dropping_listener_buffer_runs_owned_cleanup_even_when_input_survives',
        'explicit_dispose_then_drop_runs_cleanup_exactly_once',
    ]),
    'worktree implements Drop by delegating to idempotent dispose and tests surviving inputs',
    paths['listeners'],
    line_of(fixed['listeners'], 'impl<T> Drop for ListenerBuffer<T>'),
    oracle_paths['listener'],
    line_of(oracle['listener'], '} finally {', 254),
)
check(
    'MEM-PROJECTION-LISTENER-CYCLE',
    'central defect shape: manager listener strongly captured its owner store',
    'let projections = store.clone();' in central['manager']
        and 'state.projection_subscriptions.remove(session_id);' in central['manager'],
    'central formed store → listener → store Arc cycle and dropped unsubscribe closures without calling them',
    paths['manager'],
    line_of(central['manager'], 'let projections = store.clone();'),
    oracle_paths['manager'],
    line_of(oracle['manager'], 'store.subscribeAny(() => {'),
)
check(
    'MEM-PROJECTION-LISTENER-CYCLE',
    'fixed manager listener uses weak store and removal/disposal invoke unsubscribe',
    all(needle in fixed['manager'] for needle in [
        'let projections = store.downgrade();',
        'remove_projection_subscription(&mut state, session_id);',
        'unsubscribe();',
        '.projection_subscriptions',
        '.drain()',
        'removing_projection_subscription_unsubscribes_and_releases_weakly_captured_store',
    ]) and all(needle in fixed['projections'] for needle in [
        'pub struct ProjectionValueStoreWeak',
        'pub fn downgrade(&self) -> ProjectionValueStoreWeak',
        'weak_listener_capture_does_not_keep_projection_store_alive',
    ]),
    'worktree breaks the Arc cycle with a weak projection capture and invokes unsubscribe on removal/dispose',
    paths['manager'],
    line_of(fixed['manager'], 'let projections = store.downgrade();'),
    oracle_paths['manager'],
    line_of(oracle['manager'], 'this.projectionStores.delete(sessionId)'),
)

result = {
    'status': 'pass' if all(item['passed'] for item in checks) else 'fail',
    'root': str(ROOT),
    'central': str(CENTRAL),
    'oracle': str(ORACLE),
    'checks': checks,
}
OUT.write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
raise SystemExit(0 if result['status'] == 'pass' else 1)

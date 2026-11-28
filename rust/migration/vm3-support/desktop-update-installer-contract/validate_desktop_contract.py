#!/usr/bin/env python3
"""Static sentinel validation for the desktop update/installer contract lane.

Read-only validation against an oracle checkout and a Rust/GPUI checkout. It does not compile,
package, install, mutate files, or prove runtime behavior. Exit code is 0 when the oracle
sentinels exist and the known Rust gap sentinels are still accurate; otherwise 1.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ORACLE_DEFAULT = Path('/Users/devin/repos/deepseek-harness')
RUST_DEFAULT = Path('/Users/devin/repos/deepseek-harness-gpui')

ORACLE_SENTINELS = {
    'coordinator.quitAndInstall': ('apps/desktop/src/update-coordinator.ts', 'this.updater.quitAndInstall(true, true)'),
    'coordinator.noAutoDownload': ('apps/desktop/src/update-coordinator.ts', 'this.updater.autoDownload = false'),
    'schedule.tenMinuteDefault': ('apps/desktop/src/update-schedule.ts', "'DSH_DESKTOP_UPDATE_CHECK_INTERVAL_MS', 600_000"),
    'http.idleTimeoutDefault': ('apps/desktop/src/update-coordinator.ts', 'DSH_DESKTOP_UPDATE_HTTP_IDLE_TIMEOUT_MS ?? 60_000'),
    'host.admission503': ('apps/desktop-host/src/update-tasks.ts', 'response.writeHead(503)'),
    'host.cleanStopRequired': ('apps/desktop/src/host-process.ts', 'did not complete graceful task teardown'),
    'macos.fullscreenTimeout': ('apps/desktop/src/update-window.ts', 'FULLSCREEN_EXIT_TIMEOUT_MS = 5000'),
    'policy.failClosed': ('apps/desktop/src/mandatory-update-policy.ts', 'failures never erase a known mandatory decision'),
    'settings.channelEnum': ('apps/desktop/src/settings-file.ts', "channel: z.enum(['nightly', 'stable'])"),
    'installer.perUserOnly': ('apps/desktop/scripts/installer.nsh', 'setInstallModePerUser'),
    'installer.runningWait': ('apps/desktop/scripts/installer.nsh', '$R1 >= 40'),
    'installer.retryErrors': ('apps/desktop/scripts/installer-directories.nsh', '${RESULT} != 33'),
    'uninstall.protectedRoot': ('apps/desktop/installer/uninstall-data.h', 'overlapping the protected root'),
    'packaging.linuxUnsupportedDoc': ('apps/desktop/packaging/README.md', 'Linux is not a supported Desktop release target'),
}

RUST_SENTINELS = {
    'desktop.placeholder': ('rust/apps/desktop/src/units/u012a/mod.rs', 'Replace this placeholder with the Rust implementation owned by this unit.'),
    'desktopHost.placeholder': ('rust/apps/desktop-host/src/units/u019a/mod.rs', 'Replace this placeholder with the Rust implementation owned by this unit.'),
    'publisher.placeholder': ('rust/apps/desktop-publisher/src/units/u017a/mod.rs', 'Replace this placeholder with the Rust implementation owned by this unit.'),
    'desktopHost.unixType': ('rust/apps/dsh/src/desktop.rs', 'net::unix::{OwnedReadHalf, OwnedWriteHalf}'),
    'desktopHost.noTaskRegistry': ('rust/apps/dsh/src/desktop.rs', 'No native task registry exists yet'),
    'gpui.hardcodedAppId': ('rust/crates/ui-prelude/src/window.rs', 'ai.deepseek.harness'),
}

UPDATE_TERMS = ('UpdateCoordinator', 'update_coordinator', 'quitAndInstall', 'mandatory-update', 'MandatoryUpdatePolicy')


def read(root: Path, rel: str) -> str:
    return (root / rel).read_text(encoding='utf-8', errors='replace')


def main() -> int:
    oracle = Path(sys.argv[1]) if len(sys.argv) > 1 else ORACLE_DEFAULT
    rust = Path(sys.argv[2]) if len(sys.argv) > 2 else RUST_DEFAULT
    checks: list[dict[str, object]] = []

    def sentinel(group: str, root: Path, rel: str, needle: str, expect: bool, name: str) -> None:
        try:
            content = read(root, rel)
            present = needle in content
            ok = present is expect
            detail = 'present' if present else 'missing'
        except OSError as error:
            ok = False
            detail = f'read error: {error}'
        checks.append({'id': name, 'group': group, 'path': rel, 'expected_present': expect, 'ok': ok, 'detail': detail})

    for name, (rel, needle) in ORACLE_SENTINELS.items():
        sentinel('oracle-required', oracle, rel, needle, True, name)
    for name, (rel, needle) in RUST_SENTINELS.items():
        sentinel('rust-current-gap-evidence', rust, rel, needle, True, name)

    try:
        gpui = read(rust, 'rust/apps/dsh-gpui/src/main.rs')
        found = [term for term in UPDATE_TERMS if term in gpui]
        checks.append({
            'id': 'gpui.noUpdaterSentinels', 'group': 'rust-current-gap-evidence',
            'path': 'rust/apps/dsh-gpui/src/main.rs', 'expected_present': False,
            'ok': not found, 'detail': 'no updater sentinels' if not found else f'found {found!r}',
        })
    except OSError as error:
        checks.append({'id': 'gpui.noUpdaterSentinels', 'group': 'rust-current-gap-evidence', 'path': 'rust/apps/dsh-gpui/src/main.rs', 'expected_present': False, 'ok': False, 'detail': f'read error: {error}'})

    failed = [check for check in checks if not check['ok']]
    report = {
        'schemaVersion': 1,
        'lane': 'desktop-update-installer-contract',
        'meaning': 'static sentinel validation only; not runtime, compile, package, installer, signing or service qualification',
        'oracle_root': str(oracle),
        'rust_root': str(rust),
        'ok': not failed,
        'check_count': len(checks),
        'failed_count': len(failed),
        'checks': checks,
    }
    print(json.dumps(report, indent=2))
    return 0 if not failed else 1


if __name__ == '__main__':
    raise SystemExit(main())

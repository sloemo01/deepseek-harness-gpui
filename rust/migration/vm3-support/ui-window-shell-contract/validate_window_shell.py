#!/usr/bin/env python3
"""Static evidence scan for the ui-window-shell-contract lane.

This is deliberately not a compile or runtime gate. It records whether exact
source markers exist in the TypeScript oracle and the Rust/GPUI target and
emits machine-readable evidence with file paths and line numbers. Absence
results mean only "this exact marker was absent from the scanned source scope";
they are not proof about OS or toolkit defaults.
"""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable

ORACLE_DEFAULT = Path("/Users/devin/repos/deepseek-harness")
TARGET_DEFAULT = Path("/Users/devin/repos/deepseek-harness-gpui")

SCAN_SCOPES = {
    "oracle": [
        "apps/desktop/src",
        "packages/client/web/src",
        "packages/client/ui-layout/src",
        "packages/client/ui-sidebar/src",
        "packages/client/ui-conversation/src",
        "packages/client/ui-theme/src",
    ],
    "target": [
        "rust/apps/dsh-gpui/src",
        "rust/crates/ui-prelude/src",
        "rust/crates/client",
        "rust/crates/host/src",
    ],
}

CHECKS = [
    {
        "id": "oracle.main.geometry",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["width: 1280", "height: 820", "minWidth: 520", "minHeight: 600"],
        "meaning": "main product window default and minimum geometry",
    },
    {
        "id": "oracle.main.darwin_chrome",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": [
            "titleBarStyle: 'hiddenInset'",
            "trafficLightPosition: { x: 16, y: 18 }",
            "vibrancy: 'sidebar'",
            "visualEffectState: 'active'",
            "backgroundColor: '#00000000'",
        ],
        "meaning": "macOS hiddenInset traffic lights, sidebar vibrancy, transparent page base",
    },
    {
        "id": "oracle.main.windows_chrome",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["titleBarStyle: 'hidden'", "titleBarOverlay: { height: WINDOWS_TITLEBAR_HEIGHT"],
        "meaning": "Windows hidden titlebar with a 40px native caption overlay",
    },
    {
        "id": "oracle.main.fullscreen_relay",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["window.on('enter-full-screen'", "window.on('leave-full-screen'", "window.webContents.on('did-finish-load', sendFullscreen)"],
        "meaning": "macOS/Windows fullscreen state is pushed to the document after transitions and reloads",
    },
    {
        "id": "oracle.main.vibrancy_reattach_workaround",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["window.setVibrancy(null)", "window.setVibrancy('sidebar')", "window.on('minimize', applyBackdrop)", "window.on('hide', applyBackdrop)"],
        "meaning": "macOS opaque fallback while minimized or hidden, then material reattachment",
    },
    {
        "id": "oracle.main.close_hides",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["window.on('close', (event) =>", "event.preventDefault()", "hideMainWindow(window)"],
        "meaning": "closing the primary window hides it rather than stopping the workspace",
    },
    {
        "id": "oracle.main.fullscreen_hide",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["if (process.platform === 'darwin' && window.isFullScreen())", "window.setFullScreen(false)"],
        "meaning": "macOS fullscreen is exited before hiding",
    },
    {
        "id": "oracle.main.onboarding_min_width",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["window.setMinimumSize(active ? 960 : 520, 600)", "if (width < 960) window.setSize(960, height)"],
        "meaning": "product onboarding temporarily raises the main-window minimum width to 960px",
    },
    {
        "id": "oracle.shell.window_menu",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["{ role: 'windowMenu' }", "{ role: 'hide'", "{ role: 'quit'"],
        "meaning": "macOS application shell keeps standard window and application roles in a custom menu",
    },
    {
        "id": "oracle.shell.tray",
        "side": "oracle",
        "file": "apps/desktop/src/tray.ts",
        "tokens": ["new Tray(nativeImage.createFromPath(options.iconPath))", "tray.on('click'", "setContextMenu"],
        "meaning": "Windows tray click/menu reopen path and explicit quit entry",
    },
    {
        "id": "oracle.shell.single_instance",
        "side": "oracle",
        "file": "apps/desktop/src/single-instance.ts",
        "tokens": ["requestSingleInstanceLock", "application.on('second-instance', focusOwner)"],
        "meaning": "single-instance ownership forwards later launches to the primary window",
    },
    {
        "id": "oracle.shell.deep_link_reopen",
        "side": "oracle",
        "file": "apps/desktop/src/main.ts",
        "tokens": ["app.setAsDefaultProtocolClient('dsh')", "app.on('open-url'", "app.on('activate'"],
        "meaning": "dsh://open and platform activation focus or recreate the primary window",
    },
    {
        "id": "oracle.windows.caption_menu",
        "side": "oracle",
        "file": "apps/desktop/src/preload-menu.ts",
        "tokens": ["installWindowsMenu", "role', 'menubar'", "DESKTOP_IPC.windowsMenu", "restoreEditor"],
        "meaning": "Windows caption Application/Edit popup menus preserve editor focus",
    },
    {
        "id": "oracle.windows.caption_palette_sync",
        "side": "oracle",
        "file": "apps/desktop/src/preload-windows.ts",
        "tokens": ["syncWindowsAppearance", "--dsh-windows-titlebar-height", "DESKTOP_IPC.windowsAppearance"],
        "meaning": "renderer palette and language synchronize the native Windows caption",
    },
    {
        "id": "oracle.welcome.fixed_window",
        "side": "oracle",
        "file": "apps/desktop/src/welcome-window.ts",
        "tokens": ["width: 600", "height: 700", "useContentSize: true", "center: true", "resizable: false", "maximizable: false", "fullscreenable: false"],
        "meaning": "separate fixed-size centered welcome window",
    },
    {
        "id": "oracle.welcome.materials",
        "side": "oracle",
        "file": "apps/desktop/src/welcome-window.ts",
        "tokens": ["trafficLightPosition: { x: 21, y: 21 }", "vibrancy: 'menu'", "backgroundMaterial: 'acrylic'", "titleBarOverlay: { color: '#00000000'"],
        "meaning": "welcome-window platform materials and caption positions",
    },
    {
        "id": "oracle.drag.contract",
        "side": "oracle",
        "file": "packages/client/web/src/base.css",
        "tokens": ["html[data-platform='darwin'] [data-window-drag]", "-webkit-app-region: drag", "[data-window-drag-recall]", "-webkit-app-region: no-drag"],
        "meaning": "DOM-order app-region drag/no-drag composition plus recollection pulse",
    },
    {
        "id": "oracle.drag.rows",
        "side": "oracle",
        "file": "packages/client/ui-sidebar/src/client/SidebarRoot.tsx",
        "tokens": ["data-window-drag>{toggle}</div>", "<div className={css.logoRow} data-window-drag>"],
        "meaning": "sidebar top strip and logo row own draggable geometry",
    },
    {
        "id": "oracle.font_zoom_shortcuts",
        "side": "oracle",
        "file": "packages/client/ui-theme/src/client/index.ts",
        "tokens": ["installFontSizeShortcuts", "['increase', 'Equal', 1]", "['decrease', 'Minus', -1]", "adjust(matched.delta)"],
        "meaning": "desktop Cmd/Ctrl plus/minus step all font-size roles instead of Chromium window zoom",
    },
    {
        "id": "oracle.layout.transient",
        "side": "oracle",
        "file": "packages/client/ui-layout/src/client/stores.ts",
        "tokens": ["Transient layout preferences", "closing it forgets its drag width", "right panel initializes at 45%"],
        "meaning": "shell panel layout is transient per window, while right-panel width survives close only in memory",
    },
    {
        "id": "target.main.geometry",
        "side": "target",
        "file": "rust/crates/ui-prelude/src/window.rs",
        "tokens": ["Bounds::centered", "DEFAULT_SIZE.0", "window_min_size", "MIN_SIZE.0"],
        "meaning": "GPUI main window explicit centered bounds and minimum size constants",
    },
    {
        "id": "target.main.chrome_options",
        "side": "target",
        "file": "rust/crates/ui-prelude/src/window.rs",
        "tokens": ["appears_transparent", "traffic_light_position", "WindowBackgroundAppearance::Blurred", "WindowBackgroundAppearance::Opaque"],
        "meaning": "GPUI titlebar transparency, traffic-light position, and native background mode",
    },
    {
        "id": "target.main.vibrancy_material",
        "side": "target",
        "file": "rust/apps/dsh-gpui/src/main.rs",
        "tokens": ["NSVisualEffectMaterial::Sidebar", "apply_sidebar_vibrancy_material();"],
        "meaning": "post-open macOS material override to sidebar vibrancy",
    },
    {
        "id": "target.windows.caption_controls",
        "side": "target",
        "file": "rust/crates/ui-prelude/src/window.rs",
        "tokens": ["windows_caption_controls", "WindowControlArea::Min", "WindowControlArea::Max", "WindowControlArea::Close", "WINDOWS_CAPTION_BUTTON_WIDTH"],
        "meaning": "Windows custom caption hit targets for minimize/maximize/close",
    },
    {
        "id": "target.drag.contract",
        "side": "target",
        "file": "rust/crates/ui-prelude/src/components.rs",
        "tokens": ["WindowControlArea::Drag", "window.titlebar_double_click()", "window.start_window_move()"],
        "meaning": "custom titlebar drag regions, movement, and double-click zoom/maximize behavior",
    },
    {
        "id": "target.main.fullscreen_layout",
        "side": "target",
        "file": "rust/apps/dsh-gpui/src/main.rs",
        "tokens": ["window.is_fullscreen()", "leading_chrome_clearance(platform, window.is_fullscreen())"],
        "meaning": "GPUI layout reads native fullscreen state for traffic-light clearance",
    },
    {
        "id": "target.main.responsive_resize",
        "side": "target",
        "file": "rust/apps/dsh-gpui/src/main.rs",
        "tokens": ["window.viewport_size().width", "should_auto_collapse", "compute_columns"],
        "meaning": "window-resize viewport drives sidebar collapse and column layout",
    },
    {
        "id": "target.shell.single_instance",
        "side": "target",
        "file": "rust/crates/host/src/instance.rs",
        "tokens": ["pub enum Activation", "deep_link", "Claim::Forwarded", "Claim::Primary"],
        "meaning": "Rust single-instance ownership and activation forwarding on Unix",
    },
    {
        "id": "target.shell.reopen_quit",
        "side": "target",
        "file": "rust/apps/dsh-gpui/src/main.rs",
        "tokens": ["application.on_open_urls", "application.on_reopen", "focus_primary_window", "KeyBinding::new(\"cmd-q\", Quit, None)"],
        "meaning": "open-url/reopen focus paths and Cmd-Q host shutdown path",
    },
    {
        "id": "target.onboarding.overlay",
        "side": "target",
        "file": "rust/crates/client/ui-settings-account/src/units/u152b/onboarding.rs",
        "tokens": ["render_shell_overlay", "account-onboarding-overlay", "window_control_area(WindowControlArea::Drag)"],
        "meaning": "implementation unit has onboarding as an in-window overlay with macOS drag coverage",
    },
    {
        "id": "target.typography.zoom_foundation",
        "side": "target",
        "file": "rust/crates/ui-prelude/src/theme.rs",
        "tokens": ["content_font_size", "code_font_size", "set_content_font_size", "clamp(10.0, 22.0)"],
        "meaning": "typography foundation has content/code font sizes but not the complete oracle zoom shortcut contract",
    },
]

ABSENCE_MARKERS = [
    {
        "id": "target.no_close_hide_interception",
        "side": "target",
        "tokens": ["window.on('close'", "event.preventDefault()", "close_window", "hideMainWindow"],
        "meaning": "no exact close-hide shell markers in scanned Rust scope",
    },
    {
        "id": "target.no_tray_implementation",
        "side": "target",
        "tokens": ["Tray", "system_tray", "background-close-confirmed"],
        "meaning": "no exact Windows tray/background-close markers in scanned Rust scope",
    },
    {
        "id": "target.no_windows_caption_menu",
        "side": "target",
        "tokens": ["windowsMenu", "menubar", "installWindowsMenu"],
        "meaning": "no exact Windows caption menu markers in scanned Rust scope",
    },
    {
        "id": "target.no_font_zoom_shortcuts",
        "side": "target",
        "tokens": ["fontSize.increase", "fontSize.decrease", "adjustFontSizes", "KeyBinding::new(\"primary-=", "KeyBinding::new(\"primary--"],
        "meaning": "no exact desktop font-size zoom shortcut markers in scanned Rust scope",
    },
    {
        "id": "target.no_vibrancy_reattach_workaround",
        "side": "target",
        "tokens": ["setVibrancy", "isMinimized", "is_minimized", "on_minimize", "visualEffectState", "visual_effect_state"],
        "meaning": "no exact minimized/hidden vibrancy reattach markers in scanned Rust scope",
    },
    {
        "id": "target.no_integrated_panel_resize",
        "side": "target",
        "file": "rust/apps/dsh-gpui/src/main.rs",
        "tokens": ["DragHandle", "resize_sidebar(", "col-resize", "onPointerMove", "on_mouse_move"],
        "meaning": "no exact sidebar/right-panel resize-handle integration markers in the current GPUI shell entrypoint",
    },
    {
        "id": "target.no_fullscreen_control",
        "side": "target",
        "tokens": ["set_fullscreen", "setFullScreen", "toggle_fullscreen", "fullscreen-timeout"],
        "meaning": "no exact shell-driven fullscreen transition/control markers in scanned Rust scope",
    },
    {
        "id": "target.no_update_overlay",
        "side": "target",
        "tokens": ["mandatory-update", "update-overlay", "prepareDesktopUpdateWindow", "fullscreen-timeout", "DesktopUpdateOverlay"],
        "meaning": "no exact update overlay/mandatory-update shell markers in scanned Rust scope",
    },
    {
        "id": "target.no_window_geometry_persistence",
        "side": "target",
        "tokens": ["window-state", "windowState", "restoreBounds", "saveBounds", "set_bounds", "get_bounds"],
        "meaning": "no exact durable window-geometry markers in scanned Rust scope",
    },
    {
        "id": "oracle.no_window_geometry_persistence",
        "side": "oracle",
        "tokens": ["window-state", "windowState", "restoreBounds", "saveBounds"],
        "meaning": "no exact durable main-window geometry store markers in scanned oracle scope",
    },
]


def iter_files(root: Path, scopes: Iterable[str]) -> list[Path]:
    files: list[Path] = []
    for scope in scopes:
        base = root / scope
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if not path.is_file() or path.suffix not in {".ts", ".tsx", ".css", ".rs"}:
                continue
            if any(part in {".git", "target", "node_modules"} for part in path.parts):
                continue
            files.append(path)
    return sorted(set(files))


def read_lines(path: Path) -> list[str]:
    try:
        return path.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return []


def find_in_file(path: Path, token: str) -> list[int]:
    return [number for number, line in enumerate(read_lines(path), 1) if token in line]


def scan_check(root: Path, check: dict) -> dict:
    path = root / check["file"]
    tokens = []
    for token in check["tokens"]:
        lines = find_in_file(path, token) if path.exists() else []
        tokens.append({"token": token, "found": bool(lines), "lines": lines[:10]})
    return {
        "id": check["id"],
        "meaning": check["meaning"],
        "path": check["file"],
        "file_exists": path.exists(),
        "all_tokens_found": all(item["found"] for item in tokens),
        "tokens": tokens,
    }


def scan_absence(root: Path, files: list[Path], check: dict) -> dict:
    matches = []
    scan_files = [root / check["file"]] if "file" in check else files
    for path in scan_files:
        lines = read_lines(path)
        for token in check["tokens"]:
            hit_lines = [number for number, line in enumerate(lines, 1) if token in line]
            if hit_lines:
                matches.append({
                    "path": str(path.relative_to(root)),
                    "token": token,
                    "lines": hit_lines[:10],
                })
    return {
        "id": check["id"],
        "meaning": check["meaning"],
        **({"file": check["file"]} if "file" in check else {}),
        "tokens": check["tokens"],
        "exact_markers_absent": not matches,
        "matches": matches[:50],
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle", type=Path, default=ORACLE_DEFAULT)
    parser.add_argument("--target", type=Path, default=TARGET_DEFAULT)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    roots = {"oracle": args.oracle, "target": args.target}
    files = {side: iter_files(root, SCAN_SCOPES[side]) for side, root in roots.items()}
    evidence = []
    for check in CHECKS:
        evidence.append(scan_check(roots[check["side"]], check))
    absences = []
    for check in ABSENCE_MARKERS:
        absences.append(scan_absence(roots[check["side"]], files[check["side"]], check))

    report = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "lane": "ui-window-shell-contract",
        "method": "literal static source-marker scan; no compilation and no runtime validation",
        "roots": {side: str(root) for side, root in roots.items()},
        "scan_scopes": SCAN_SCOPES,
        "scan_file_counts": {side: len(paths) for side, paths in files.items()},
        "evidence": evidence,
        "scoped_absence_checks": absences,
        "missing_oracle_evidence": [item["id"] for item in evidence if item["side" if "side" in item else "id"].startswith("oracle.") and not item["all_tokens_found"]],
    }
    # scan_check deliberately omits side in its compact rows; recover it here.
    side_by_id = {check["id"]: check["side"] for check in CHECKS}
    for row in evidence:
        row["side"] = side_by_id[row["id"]]
    report["missing_oracle_evidence"] = [
        item["id"] for item in evidence if item["side"] == "oracle" and not item["all_tokens_found"]
    ]
    report["missing_target_evidence"] = [
        item["id"] for item in evidence if item["side"] == "target" and not item["all_tokens_found"]
    ]

    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

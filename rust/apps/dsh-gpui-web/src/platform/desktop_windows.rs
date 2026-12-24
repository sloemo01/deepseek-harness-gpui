//! The main window owns the tray icon for the lifetime of the desktop session.

use std::cell::RefCell;

use dsh_ui_prelude::{Catalog, Locale};
use gpui::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const ICON_MESSAGE: u32 = WM_APP + 0x47;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const SUBCLASS: usize = 1;
const OPEN: usize = 1;
const QUIT: usize = 2;
const ICON: &[u8] = include_bytes!("../../../../../apps/desktop/resources/tray-windows.ico");

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    static PREFERENCES: std::cell::Cell<Option<(std::time::Instant, bool, bool)>> = const { std::cell::Cell::new(None) };
}

pub(super) fn preferences() -> (bool, bool) {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    PREFERENCES.with(|cached| {
        if let Some((time, motion, contrast)) = cached.get()
            && time.elapsed().as_secs() < 1
        {
            return (motion, contrast);
        }
        let mut animation = windows::core::BOOL(1);
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let (reduced, forced) = unsafe {
            let reduced = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut animation as *mut windows::core::BOOL).cast()),
                Default::default(),
            )
            .is_ok()
                && !animation.as_bool();
            let forced = SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
                Default::default(),
            )
            .is_ok()
                && contrast.dwFlags.contains(HCF_HIGHCONTRASTON);
            (reduced, forced)
        };
        cached.set(Some((std::time::Instant::now(), reduced, forced)));
        (reduced, forced)
    })
}

struct Tray {
    data: NOTIFYICONDATAW,
    taskbar_created: u32,
    available: bool,
}

fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as _)),
        _ => None,
    }
}

fn icon() -> Option<HICON> {
    let count = u16::from_le_bytes(ICON.get(4..6)?.try_into().ok()?);
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let entry = ICON
        .get(6..)?
        .chunks_exact(16)
        .take(count as usize)
        .min_by_key(|record| {
            let width = if record[0] == 0 {
                256
            } else {
                i32::from(record[0])
            };
            (width - size).abs()
        })?;
    let start = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
    let length = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
    let bytes = ICON.get(start..start.checked_add(length)?)?;
    unsafe { CreateIconFromResourceEx(bytes, true, 0x30000, size, size, LR_DEFAULTCOLOR).ok() }
}

fn copy_text(target: &mut [u16], text: &str) {
    for (out, unit) in target.iter_mut().zip(text.encode_utf16()) {
        *out = unit;
    }
}

impl Tray {
    fn register(&mut self) -> bool {
        self.available = unsafe { Shell_NotifyIconW(NIM_ADD, &self.data).as_bool() };
        if self.available {
            self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &self.data) };
        }
        self.available
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = RemoveWindowSubclass(self.data.hWnd, Some(message), SUBCLASS);
            if self.available {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}

pub(super) fn install(window: &mut Window, cx: &mut App) {
    if std::env::var_os("DSH_WINDOWS_NATIVE_DESKTOP").is_none() {
        return;
    }
    let (Some(owner), Some(icon)) = (hwnd(window), icon()) else {
        return;
    };
    let mut tray = Tray {
        data: NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: ICON_MESSAGE,
            hIcon: icon,
            ..Default::default()
        },
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        available: false,
    };
    copy_text(&mut tray.data.szTip, "DeepSeek Harness GPUI");
    if !unsafe { SetWindowSubclass(owner, Some(message), SUBCLASS, 0).as_bool() }
        || !tray.register()
    {
        log::warn!("Windows tray registration failed. Closing the window exits DSH.");
        return;
    }
    TRAY.with_borrow_mut(|slot| *slot = Some(tray));
    log::info!("Windows tray registered");
    window.on_window_should_close(cx, |window, cx| {
        if !TRAY.with_borrow(|slot| slot.as_ref().is_some_and(|tray| tray.available)) {
            return true;
        }
        let handle = Window::window_handle(window);
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, _| {
                if let Some(hwnd) = hwnd(window) {
                    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
                }
            });
        });
        false
    });
}

pub(super) fn dispose() {
    let tray = TRAY.with_borrow_mut(Option::take);
    drop(tray);
}

pub(super) fn hidden() -> bool {
    TRAY.with_borrow(|slot| slot.as_ref().is_some_and(|tray| unsafe {
        !IsWindowVisible(tray.data.hWnd).as_bool() || IsIconic(tray.data.hWnd).as_bool()
    }))
}

pub(super) fn show(window: &Window) {
    if let Some(hwnd) = hwnd(window)
        && !unsafe { IsWindowVisible(hwnd).as_bool() }
    {
        let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    }
}

fn labels(locale: Locale) -> (&'static str, &'static str, &'static str) {
    match locale {
        Locale::En => (
            "Open DeepSeek Harness",
            "Quit DeepSeek Harness",
            "Task completed",
        ),
        Locale::Zh => (
            "打开 DeepSeek Harness",
            "退出 DeepSeek Harness",
            "任务已完成",
        ),
        Locale::Ja => (
            "DeepSeek Harness を開く",
            "DeepSeek Harness を終了",
            "タスクが完了しました",
        ),
        Locale::Es => (
            "Abrir DeepSeek Harness",
            "Salir de DeepSeek Harness",
            "Tarea completada",
        ),
        Locale::Fr => (
            "Ouvrir DeepSeek Harness",
            "Quitter DeepSeek Harness",
            "Tâche terminée",
        ),
        Locale::De => (
            "DeepSeek Harness öffnen",
            "DeepSeek Harness beenden",
            "Aufgabe abgeschlossen",
        ),
        Locale::Ru => (
            "Открыть DeepSeek Harness",
            "Выйти из DeepSeek Harness",
            "Задача завершена",
        ),
        Locale::Pt => (
            "Abrir DeepSeek Harness",
            "Sair do DeepSeek Harness",
            "Tarefa concluída",
        ),
    }
}

pub(crate) fn completed(cx: &App) {
    TRAY.with_borrow(|slot| {
        let Some(tray) = slot.as_ref().filter(|tray| tray.available) else {
            return;
        };
        if unsafe { GetForegroundWindow() } == tray.data.hWnd {
            return;
        }
        let mut data = tray.data;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        copy_text(&mut data.szInfoTitle, "DeepSeek Harness GPUI");
        copy_text(&mut data.szInfo, labels(cx.global::<Catalog>().locale()).2);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    });
}

fn menu(hwnd: HWND, cx: &mut App) {
    let (open, quit, _) = labels(cx.global::<Catalog>().locale());
    let open: Vec<_> = open.encode_utf16().chain([0]).collect();
    let quit: Vec<_> = quit.encode_utf16().chain([0]).collect();
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let mut point = POINT::default();
        let choice = if AppendMenuW(menu, MF_STRING, OPEN, PCWSTR(open.as_ptr())).is_ok()
            && AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()).is_ok()
            && AppendMenuW(menu, MF_STRING, QUIT, PCWSTR(quit.as_ptr())).is_ok()
            && GetCursorPos(&mut point).is_ok()
        {
            let _ = SetForegroundWindow(hwnd);
            TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0,
                point.x,
                point.y,
                hwnd,
                None,
            )
            .0 as usize
        } else {
            0
        };
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        match choice {
            OPEN => super::show_main_window(cx),
            QUIT => cx.quit(),
            _ => {}
        }
    }
}

unsafe extern "system" fn message(
    hwnd: HWND,
    event: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match event {
        ICON_MESSAGE => {
            match (lparam.0 & 0xffff) as u32 {
                NIN_SELECT | NIN_KEYSELECT | NIN_BALLOONUSERCLICK | WM_LBUTTONUP => {
                    super::with_app(super::show_main_window);
                }
                WM_CONTEXTMENU | WM_RBUTTONUP => {
                    super::with_app(move |cx| menu(hwnd, cx));
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_NCDESTROY => dispose(),
        WM_ENDSESSION if wparam.0 != 0 => {
            super::with_app(|cx| cx.quit());
        }
        WM_POWERBROADCAST
            if matches!(
                wparam.0 as u32,
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND
            ) =>
        {
            super::with_app(|cx| {
                for window in cx.windows() {
                    let _ = window.update(cx, |_, window, _| window.refresh());
                }
                super::plugin_bridge::look_again();
            });
        }
        _ if event >= 0xc000 => {
            let restore = TRAY.with_borrow_mut(|slot| {
                let Some(tray) = slot.as_mut().filter(|tray| tray.taskbar_created == event) else {
                    return false;
                };
                !tray.register()
            });
            if restore {
                super::with_app(super::show_main_window);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, event, wparam, lparam) }
}

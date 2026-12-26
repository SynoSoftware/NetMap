use std::{cell::Cell, marker::PhantomData, mem::size_of, rc::Rc, time::Instant};
use windows::{
    Win32::{
        Foundation::{
            E_FAIL, ERROR_SUCCESS, GetLastError, HWND, LPARAM, POINT, RECT, SetLastError, WPARAM,
        },
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW, MapWindowPoints,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Error, PCWSTR, Result, w},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Monitor {
    pub(crate) device: String,
    pub(crate) rect: RECT,
    pub(crate) primary: bool,
}

/// A discovery result can cross Work's reply boundary. Native handles are
/// borrowed identities, never ownership of Explorer's windows.
#[derive(Clone, Debug)]
pub(crate) struct Attachment {
    parent: Window,
    icons: Window,
    shell: Window,
}

#[derive(Clone, Debug)]
struct Window {
    handle: usize,
    process: u32,
    thread: u32,
    class: Vec<u16>,
    context: isize,
}

impl Window {
    fn read(window: HWND) -> Result<Self> {
        let mut process = 0;
        let mut class = [0; 256];
        // SAFETY: These queries borrow a window; neither accesses its process
        // memory nor sends a message to its procedure.
        unsafe {
            let thread = GetWindowThreadProcessId(window, Some(&mut process));
            let length = GetClassNameW(window, &mut class);
            if thread == 0 || length == 0 {
                return Err(unavailable("The desktop window is no longer available"));
            }
            Ok(Self {
                handle: window.0 as usize,
                process,
                thread,
                class: class[..length as usize].to_vec(),
                context: GetWindowLongPtrW(window, GWLP_USERDATA),
            })
        }
    }

    fn hwnd(&self) -> HWND {
        HWND(self.handle as *mut _)
    }

    fn valid(&self) -> bool {
        Self::read(self.hwnd()).is_ok_and(|current| {
            self.process == current.process
                && self.thread == current.thread
                && self.class == current.class
                && self.context == current.context
        })
    }
}

impl Attachment {
    pub(crate) fn valid(&self) -> bool {
        // SAFETY: GetShellWindow is a non-messaging identity query.
        self.parent.valid()
            && self.icons.valid()
            && self.shell.valid()
            && unsafe { GetShellWindow() } == self.shell.hwnd()
    }
}

/// Call through Work, never from a window procedure: Explorer may be hung.
/// Progman's private message and WorkerW topology are not a supported Windows
/// wallpaper API; the UI revalidates this result immediately before attaching.
pub(crate) fn discover() -> Result<Attachment> {
    // SAFETY: Only the discovered shell receives the bounded, pointer-free
    // request. No broadcast and no Explorer window mutation/destruction occur.
    unsafe {
        let shell = GetShellWindow();
        let shell_identity =
            Window::read(shell).map_err(|error| native("Read Explorer shell identity", error))?;
        let progman = FindWindowW(w!("Progman"), PCWSTR::null())
            .map_err(|_| unavailable("Find Explorer Progman window: Progman was not found"))?;
        if Window::read(progman)
            .map_err(|error| native("Read Progman identity", error))?
            .process
            != shell_identity.process
        {
            return Err(unavailable("Explorer's desktop host could not be verified"));
        }
        if SendMessageTimeoutW(
            progman,
            0x052c,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT | SMTO_BLOCK,
            1_000,
            None,
        )
        .0 == 0
        {
            return Err(unavailable(
                "Explorer did not answer the desktop attachment request",
            ));
        }
        let mut search = Search {
            process: shell_identity.process,
            found: None,
        };
        EnumWindows(
            Some(find_host),
            LPARAM((&mut search as *mut Search) as isize),
        )
        .map_err(|error| native("Enumerate Explorer desktop windows", error))?;
        let (parent, icons) = search.found.ok_or_else(|| {
            unavailable("Explorer did not provide a background window behind the desktop icons")
        })?;
        let attachment = Attachment {
            parent: Window::read(parent)
                .map_err(|error| native("Read background WorkerW identity", error))?,
            icons: Window::read(icons)
                .map_err(|error| native("Read desktop icon window identity", error))?,
            shell: shell_identity,
        };
        if !attachment.valid() {
            return Err(unavailable(
                "Explorer recreated the desktop during attachment discovery",
            ));
        }
        Ok(attachment)
    }
}

struct Search {
    process: u32,
    found: Option<(HWND, HWND)>,
}

unsafe extern "system" fn find_host(window: HWND, value: LPARAM) -> BOOL {
    // SAFETY: discover owns this stack record through synchronous EnumWindows.
    let search = unsafe { &mut *(value.0 as *mut Search) };
    if search.found.is_some()
        || !Window::read(window).is_ok_and(|identity| identity.process == search.process)
    {
        return BOOL(1);
    }
    // SAFETY: FindWindowEx only enumerates native children/siblings; absent
    // classes are an ordinary unsupported topology, not a thread error.
    unsafe {
        if let Ok(icons) = FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), PCWSTR::null())
        {
            // Recent Explorer builds can put WorkerW beside DefView inside
            // Progman. The older arrangement has a top-level WorkerW below it.
            let candidate = FindWindowExW(Some(window), Some(icons), w!("WorkerW"), PCWSTR::null())
                .or_else(|_| FindWindowExW(None, Some(window), w!("WorkerW"), PCWSTR::null()));
            if let Ok(parent) = candidate
                && Window::read(parent).is_ok_and(|identity| identity.process == search.process)
                && FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                    .is_err()
            {
                search.found = Some((parent, icons));
            }
        }
    }
    BOOL(1)
}

impl Monitor {
    /// Windows' own name for a display, such as `\\.\DISPLAY5`, matches nothing
    /// that a person sees. The size tells the screens apart.
    pub(crate) fn label(&self, number: usize) -> String {
        let width = self.rect.right - self.rect.left;
        let height = self.rect.bottom - self.rect.top;
        let main = if self.primary { " (main)" } else { "" };
        format!("Screen {number}, {width} × {height}{main}")
    }
}

/// The displays that show the map, with the main one first: the person's choices
/// that are connected, and without any the main display.
pub(crate) fn chosen<'a>(displays: &'a [Monitor], choices: &[String]) -> Vec<&'a Monitor> {
    let mut chosen: Vec<_> = displays
        .iter()
        .filter(|display| choices.contains(&display.device))
        .collect();
    if chosen.is_empty() {
        let main = displays.iter().find(|display| display.primary);
        chosen.extend(main.or(displays.first()));
    }
    chosen.sort_by_key(|display| !display.primary);
    chosen
}

/// The choices after the person selects `display`, while the map is on the
/// `shown` ones. Nothing when that takes the map off the last one.
pub(crate) fn toggled(
    shown: &[&Monitor],
    choices: &[String],
    display: &Monitor,
) -> Option<Vec<String>> {
    // A choice that is not connected now stays, for when it is again.
    let mut next = if shown.is_empty() {
        Vec::new()
    } else {
        choices.to_vec()
    };
    for other in shown {
        if !next.contains(&other.device) {
            next.push(other.device.clone());
        }
    }
    if !shown.contains(&display) {
        next.push(display.device.clone());
    } else if shown.len() > 1 {
        next.retain(|device| *device != display.device);
    } else {
        return None;
    }
    // The main display alone needs no name, so the map follows it.
    let main = shown.iter().chain([&display]).find(|other| other.primary);
    if main.is_some_and(|main| next == [main.device.as_str()]) {
        next.clear();
    }
    Some(next)
}

pub(crate) fn monitors() -> Result<Vec<Monitor>> {
    let mut found: Result<Vec<Monitor>> = Ok(Vec::new());
    // SAFETY: The callback receives this live stack-owned result only during
    // enumeration; no native monitor handle escapes the call.
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(read_monitor),
            LPARAM((&mut found as *mut Result<Vec<Monitor>>) as isize),
        )
        .ok()
        .map_err(|error| native("Enumerate connected monitors", error))?;
    }
    let monitors = found?;
    if monitors.is_empty() {
        return Err(unavailable("Windows did not report an attached display"));
    }
    Ok(monitors)
}

unsafe extern "system" fn read_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    value: LPARAM,
) -> BOOL {
    // SAFETY: monitors owns this result through synchronous enumeration.
    let result = unsafe { &mut *(value.0 as *mut Result<Vec<Monitor>>) };
    if let Ok(found) = result {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: cbSize identifies this writable SDK MONITORINFOEXW record.
        if !unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            *result = Err(native(
                "Read connected monitor information",
                Error::from_thread(),
            ));
        } else {
            let length = info
                .szDevice
                .iter()
                .position(|value| *value == 0)
                .unwrap_or(info.szDevice.len());
            found.push(Monitor {
                device: String::from_utf16_lossy(&info.szDevice[..length]),
                rect: info.monitorInfo.rcMonitor,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
    }
    BOOL(1)
}

/// The map's own window behind the desktop icons of one display, which this
/// destroys when it goes. Explorer's windows stay as they are.
pub(crate) struct Attached {
    map: Window,
    attachment: Attachment,
    pub(crate) monitor: Monitor,
    /// The share of it that other windows leave in sight.
    pub(crate) in_sight: Cell<f32>,
    /// When it went there.
    pub(crate) since: Instant,
    ui_thread: PhantomData<Rc<()>>,
}

/// Puts the hidden `map` behind the icons, and takes it over also on failure.
pub(crate) fn attach(map: HWND, attachment: &Attachment, monitor: &Monitor) -> Result<Attached> {
    let attached = Attached {
        map: Window::read(map).map_err(|error| native("Read owned map identity", error))?,
        attachment: attachment.clone(),
        monitor: monitor.clone(),
        in_sight: Cell::new(1.0),
        since: Instant::now(),
        ui_thread: PhantomData,
    };
    if !attachment.valid() {
        return Err(unavailable(
            "Explorer's desktop host changed; try desktop mode again",
        ));
    }
    // SAFETY: Called on the map's owning UI thread, with no model borrow held.
    // Only our own window moves.
    unsafe {
        SetParent(map, Some(attachment.parent.hwnd()))
            .map_err(|error| native("Attach map to Explorer WorkerW", error))?;
        let area = map_rect(monitor.rect, None, Some(attachment.parent.hwnd()))
            .map_err(|error| native("Map monitor bounds into Explorer WorkerW", error))?;
        SetWindowPos(
            map,
            Some(HWND_BOTTOM),
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        )
        .map_err(|error| native("Position desktop map behind icons", error))?;
    }
    if !attached.valid() {
        return Err(unavailable(
            "Explorer changed or rejected the desktop map attachment",
        ));
    }
    Ok(attached)
}

impl Attached {
    pub(crate) fn window(&self) -> HWND {
        self.map.hwnd()
    }

    pub(crate) fn valid(&self) -> bool {
        self.map.valid() && self.attachment.valid()
            // SAFETY: Identity checks above precede this non-messaging query.
            && unsafe { GetParent(self.map.hwnd()) }.is_ok_and(|parent| parent == self.attachment.parent.hwnd())
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        // Explorer takes the map with it when it ends.
        if self.map.valid() {
            // SAFETY: The identity check shows that this is still our window.
            unsafe {
                let _ = DestroyWindow(self.map.hwnd());
            }
        }
    }
}

fn map_rect(rect: RECT, from: Option<HWND>, to: Option<HWND>) -> Result<RECT> {
    let mut points = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    // SAFETY: Both points belong to this live stack record. A zero mapping can
    // mean no translation; clear/check last error rather than rejecting it.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        if MapWindowPoints(from, to, &mut points) == 0 && GetLastError() != ERROR_SUCCESS {
            return Err(Error::from_thread());
        }
    }
    Ok(RECT {
        left: points[0].x,
        top: points[0].y,
        right: points[1].x,
        bottom: points[1].y,
    })
}

fn unavailable(message: &str) -> Error {
    Error::new(E_FAIL, message)
}

fn native(operation: &str, error: Error) -> Error {
    Error::new(error.code(), format!("{operation}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_ticks_any_displays_and_the_main_one_serves_without_a_choice() {
        let display = |device: &str, primary| Monitor {
            device: device.into(),
            rect: RECT::default(),
            primary,
        };
        let all = [display("A", false), display("B", true), display("C", false)];
        let [a, b, c] = &all;
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };

        assert_eq!(chosen(&all, &[]), [b]);
        assert_eq!(chosen(&all, &names(&["gone"])), [b]);
        assert_eq!(chosen(&all, &names(&["A", "B", "gone"])), [b, a]);

        // Off: the selected display alone.
        assert_eq!(toggled(&[], &names(&["C"]), a), Some(names(&["A"])));
        assert_eq!(toggled(&[], &names(&["C"]), b), Some(Vec::new()));
        // On: one more, one less, and none.
        assert_eq!(toggled(&[b], &[], c), Some(names(&["B", "C"])));
        assert_eq!(
            toggled(&[b, c], &names(&["B", "C"]), b),
            Some(names(&["C"]))
        );
        assert_eq!(toggled(&[b, c], &names(&["B", "C"]), c), Some(Vec::new()));
        assert_eq!(toggled(&[b], &[], b), None);
        // A display that is unplugged keeps its choice.
        assert_eq!(
            toggled(&[b], &names(&["gone"]), a),
            Some(names(&["gone", "B", "A"]))
        );
    }
}

//! The small acrylic card beside the pointer that describes the place under it.

use super::acrylic::{self, Buffers, Canvas, Font, Surface, scale};
use crate::{map::model::Facts, units::rate};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, InvalidateRect},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{Error, Result, w},
};

const TOP: i32 = 10;
const SIDE: i32 = 14;
const BOTTOM: i32 = 12;
const LINE: i32 = 20;
const NOTE_LINE: i32 = 16;
const NOTE_GAP: i32 = 4;
/// Between an arrow and its speed, and between the two speeds.
const ARROW_GAP: i32 = 4;
const SPEED_GAP: i32 = 14;
/// Keeps the card clear of the pointer.
const DISTANCE: i32 = 16;

fn counts(facts: &Facts) -> String {
    let noun = if facts.connections == 1 {
        "connection"
    } else {
        "connections"
    };
    format!("{} {noun}, {} active", facts.connections, facts.active)
}

/// An address gives a country or a city, never the exact place.
fn notes(facts: &Facts) -> impl Iterator<Item = &'static str> {
    // Without any speeds, the line above already says that they are missing.
    let partial = facts.partial && facts.rates.is_some();
    partial
        .then_some("Some traffic is not measured")
        .into_iter()
        .chain(["Approximate location"])
}

/// One run of text on the card, placed in client pixels.
struct Run {
    text: String,
    bounds: RECT,
    face: Face,
}

#[derive(Clone, Copy)]
enum Face {
    Name,
    Text,
    Down,
    Up,
    Note,
}

struct Fonts {
    name: Font,
    text: Font,
    note: Font,
    dpi: u32,
}

impl Fonts {
    fn new(dpi: u32) -> Result<Self> {
        Ok(Self {
            name: Font::text(14, 600, dpi)?,
            text: Font::text(14, 400, dpi)?,
            note: Font::text(12, 400, dpi)?,
            dpi,
        })
    }

    fn of(&self, face: Face) -> &Font {
        match face {
            Face::Name => &self.name,
            Face::Text | Face::Down | Face::Up => &self.text,
            Face::Note => &self.note,
        }
    }
}

/// Places the card's text, and returns the size that holds it.
fn arrange(facts: &Facts, fonts: &Fonts) -> (SIZE, Vec<Run>) {
    let px = |value| scale(value, fonts.dpi);
    let mut runs = Vec::new();
    let mut size = SIZE { cx: 0, cy: px(TOP) };
    let mut line = |height: i32, parts: Vec<(String, Face, i32)>| {
        let mut left = px(SIDE);
        // A person's larger text size makes the line taller.
        let tallest = parts
            .iter()
            .map(|(text, face, _)| fonts.of(*face).measure(text).cy)
            .fold(px(height), i32::max);
        for (text, face, gap) in parts {
            let width = fonts.of(face).measure(&text).cx;
            runs.push(Run {
                text,
                bounds: RECT {
                    left,
                    top: size.cy,
                    right: left + width,
                    bottom: size.cy + tallest,
                },
                face,
            });
            size.cx = size.cx.max(left + width + px(SIDE));
            left += width + px(gap);
        }
        size.cy += tallest;
    };
    line(LINE, vec![(facts.name.clone(), Face::Name, 0)]);
    line(LINE, vec![(counts(facts), Face::Text, 0)]);
    line(
        LINE,
        match facts.rates {
            Some(rates) => vec![
                ("↓".into(), Face::Down, ARROW_GAP),
                (rate(rates.received), Face::Text, SPEED_GAP),
                ("↑".into(), Face::Up, ARROW_GAP),
                (rate(rates.sent), Face::Text, 0),
            ],
            None => vec![("Speeds not measured".into(), Face::Text, 0)],
        },
    );
    for note in notes(facts) {
        line(NOTE_GAP + NOTE_LINE, vec![(note.into(), Face::Note, 0)]);
    }
    size.cy += px(BOTTOM);
    (size, runs)
}

struct State {
    surface: Cell<Surface>,
    /// What the card shows. Painting borrows it, so nothing that sends a
    /// message to the card may run while it is borrowed for change.
    picture: RefCell<Option<Picture>>,
    _buffers: Buffers,
}

struct Picture {
    facts: Facts,
    fonts: Rc<Fonts>,
    size: SIZE,
    runs: Vec<Run>,
}

pub(super) struct Card {
    window: HWND,
    state: Rc<State>,
}

pub(super) fn register(instance: HINSTANCE) -> Result<()> {
    // SAFETY: The procedure lives as long as the process and its class.
    unsafe {
        let class = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(card_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("NetMap.Card"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
    }
    Ok(())
}

impl Card {
    /// Creates the hidden card. Windows destroys it together with `owner`.
    pub fn new(owner: HWND, surface: Surface) -> Result<Self> {
        let state = Rc::new(State {
            surface: Cell::new(surface),
            picture: RefCell::new(None),
            _buffers: Buffers::new()?,
        });
        // SAFETY: The window borrows the state that this Card keeps alive. Drop
        // clears the slot before the state goes.
        let window = unsafe {
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("NetMap.Card"),
                w!(""),
                acrylic::FRAME,
                0,
                0,
                0,
                0,
                Some(owner),
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            SetWindowLongPtrW(window, GWLP_USERDATA, Rc::as_ptr(&state) as isize);
            window
        };
        surface.apply(window);
        Ok(Self { window, state })
    }

    pub fn set_surface(&self, surface: Surface) {
        self.state.surface.set(surface);
        surface.apply(self.window);
        self.redraw();
    }

    /// Shows `facts` beside the screen point `at`.
    pub fn show(&self, facts: Facts, at: POINT) -> Result<()> {
        // SAFETY: Reads the scale of the monitor that the card's owner is on.
        let dpi = unsafe {
            let owner = GetWindow(self.window, GW_OWNER)?;
            GetDpiForWindow(owner)
        }
        .max(96);
        let shown = self.state.picture.borrow().as_ref().map(|picture| {
            (
                picture.facts == facts,
                Rc::clone(&picture.fonts),
                picture.size,
            )
        });
        let size = match shown {
            Some((true, fonts, size)) if fonts.dpi == dpi => size,
            shown => {
                let fonts = match shown {
                    Some((_, fonts, _)) if fonts.dpi == dpi => fonts,
                    _ => Rc::new(Fonts::new(dpi)?),
                };
                let (size, runs) = arrange(&facts, &fonts);
                self.state.picture.replace(Some(Picture {
                    facts,
                    fonts,
                    size,
                    runs,
                }));
                self.redraw();
                size
            }
        };
        let distance = scale(DISTANCE, dpi);
        let corner = acrylic::beside(
            RECT {
                left: at.x - distance,
                top: at.y - distance,
                right: at.x + distance,
                bottom: at.y + distance,
            },
            size,
            false,
        );
        // SAFETY: Places this thread's own window and leaves the focus alone.
        unsafe {
            SetWindowPos(
                self.window,
                None,
                corner.x,
                corner.y,
                size.cx,
                size.cy,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
            )
        }
    }

    pub fn hide(&self) {
        // SAFETY: Hides this thread's own window.
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }

    fn redraw(&self) {
        // SAFETY: Marks this thread's own window.
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        // SAFETY: When the owner is already gone, Windows destroyed the card
        // with it, and both calls fail without effect.
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
        }
    }
}

fn paint(window: HWND, state: &State) {
    let surface = state.surface.get();
    let Some(mut canvas) = Canvas::new(window, &surface) else {
        return;
    };
    let picture = state.picture.borrow();
    let Some(picture) = picture.as_ref() else {
        return;
    };
    for run in &picture.runs {
        let color: COLORREF = match run.face {
            Face::Name | Face::Text => surface.ink,
            Face::Down => surface.down,
            Face::Up => surface.up,
            Face::Note => surface.soft,
        };
        canvas.text(
            &run.text,
            run.bounds,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_LEFT,
            picture.fonts.of(run.face),
            color,
        );
    }
}

unsafe extern "system" fn card_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            // SAFETY: The slot is null or the state that the live Card holds.
            let state =
                unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref() };
            if let Some(state) = state {
                paint(window, state);
                return LRESULT(0);
            }
        }
        // The map under the card keeps the pointer.
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        _ => {}
    }
    if let Some(result) = acrylic::message(message) {
        return result;
    }
    // SAFETY: Everything else keeps Windows' own behaviour.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::Rates;

    #[test]
    fn a_card_names_what_it_could_not_measure() {
        let mut facts = Facts {
            name: "United States".into(),
            connections: 1,
            active: 0,
            rates: None,
            partial: true,
        };
        assert_eq!(counts(&facts), "1 connection, 0 active");
        assert_eq!(notes(&facts).collect::<Vec<_>>(), ["Approximate location"]);
        facts.rates = Some(Rates {
            received: 1.0,
            sent: 0.0,
        });
        assert_eq!(
            notes(&facts).collect::<Vec<_>>(),
            ["Some traffic is not measured", "Approximate location"]
        );
    }
}

use super::*;
use crate::app::{
    exploration::{Owner, ProcessNode, Query, Rows},
    work::process::{Action, Target},
};
use std::collections::{HashMap, HashSet};
use windows::{
    Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetDC, GetTextMetricsW, HFONT, ReleaseDC, SelectObject, TEXTMETRICW},
        UI::{
            Controls::*,
            Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT},
        },
    },
    core::PWSTR,
};

pub(super) fn control_height(window: HWND) -> i32 {
    // SAFETY: Borrow this control's font/DC only for a bounded metric query,
    // restoring the selected object before releasing the DC.
    unsafe {
        let dc = GetDC(Some(window));
        let font = HFONT(SendMessageW(window, WM_GETFONT, None, None).0 as *mut _);
        let previous = SelectObject(dc, font.into());
        let mut metrics = TEXTMETRICW::default();
        let measured = GetTextMetricsW(dc, &mut metrics).as_bool();
        let _ = SelectObject(dc, previous);
        let _ = ReleaseDC(Some(window), dc);
        if measured {
            (metrics.tmHeight * dialog::BUTTON_HEIGHT + 7) / 8
        } else {
            (24 * GetDpiForWindow(window).max(96) / 96) as i32
        }
    }
}

pub(super) enum Event {
    Query(Query),
    Action(Action, Target),
}

struct Item {
    handle: HTREEITEM,
    parent: Owner,
    label: Box<[u16]>,
    target: Option<Target>,
}

pub(super) struct Pane {
    heading: HWND,
    label: HWND,
    search: HWND,
    descendants: HWND,
    tree: HWND,
    hide: HWND,
    reveal: HWND,
    items: RefCell<HashMap<Owner, Item>>,
    owners: RefCell<HashMap<isize, Owner>>,
    collapsed: RefCell<HashSet<Owner>>,
    updating: Cell<bool>,
}

impl Pane {
    pub(super) fn create(instance: HINSTANCE, parent: HWND) -> Result<Self> {
        let child = |class: &windows::core::PCWSTR,
                     caption: &windows::core::PCWSTR,
                     style: WINDOW_STYLE,
                     id: u16| {
            // SAFETY: Ordinary children of this UI-thread host; the parent owns destruction.
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    *class,
                    *caption,
                    WS_CHILD | WS_CLIPSIBLINGS | style,
                    0,
                    0,
                    1,
                    1,
                    Some(parent),
                    Some(HMENU(id as usize as *mut _)),
                    Some(instance),
                    None,
                )
            }
        };
        let heading = child(
            &w!("STATIC"),
            &w!("Processes"),
            WINDOW_STYLE(windows::Win32::System::SystemServices::SS_ENDELLIPSIS.0),
            0,
        )?;
        let label = child(&w!("STATIC"), &w!("&Find process"), Default::default(), 0)?;
        let hide = child(
            &w!("BUTTON"),
            &w!("Hide"),
            WS_TABSTOP,
            ids::IDC_PROCESS_HIDE,
        )?;
        let search = child(
            &w!("EDIT"),
            &w!(""),
            WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            ids::IDC_PROCESS_SEARCH,
        )?;
        let descendants = child(
            &w!("BUTTON"),
            &w!("&Descendants"),
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            ids::IDC_PROCESS_DESCENDANTS,
        )?;
        let tree = child(
            &WC_TREEVIEWW,
            &w!("Processes"),
            WS_TABSTOP
                | WS_BORDER
                | WINDOW_STYLE(TVS_HASBUTTONS | TVS_HASLINES | TVS_LINESATROOT | TVS_SHOWSELALWAYS),
            ids::IDC_PROCESS_TREE,
        )?;
        let reveal = child(
            &w!("BUTTON"),
            &w!("&Processes"),
            WS_TABSTOP,
            ids::IDC_PROCESS_REVEAL,
        )?;
        // SAFETY: Bounded native style messages on the newly created controls.
        unsafe {
            SendMessageW(tree, TVM_SETUNICODEFORMAT, Some(WPARAM(1)), None);
            SendMessageW(
                tree,
                TVM_SETEXTENDEDSTYLE,
                Some(WPARAM(TVS_EX_DOUBLEBUFFER as usize)),
                Some(LPARAM(TVS_EX_DOUBLEBUFFER as isize)),
            );
            SendMessageW(search, EM_SETLIMITTEXT, Some(WPARAM(512)), None);
        }
        Ok(Self {
            heading,
            label,
            search,
            descendants,
            tree,
            hide,
            reveal,
            items: RefCell::new(HashMap::new()),
            owners: RefCell::new(HashMap::new()),
            collapsed: RefCell::new(HashSet::new()),
            updating: Cell::new(false),
        })
    }

    pub(super) fn tree_window(&self) -> HWND {
        self.tree
    }
    pub(super) fn reveal_window(&self) -> HWND {
        self.reveal
    }

    pub(super) fn font(&self, font: HFONT) {
        for window in [
            self.heading,
            self.label,
            self.search,
            self.descendants,
            self.tree,
            self.hide,
            self.reveal,
        ] {
            // SAFETY: Host retains this font until it has switched all children.
            unsafe {
                SendMessageW(
                    window,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
        }
    }

    pub(super) fn contains_focus(&self, focus: HWND) -> bool {
        [self.search, self.descendants, self.tree, self.hide].contains(&focus)
    }

    pub(super) fn layout(&self, parent: HWND, rect: RECT, visible: bool) {
        for window in [
            self.heading,
            self.label,
            self.search,
            self.descendants,
            self.tree,
            self.hide,
        ] {
            controls::visible(window, visible);
        }
        if !visible {
            return;
        }
        // SAFETY: The Host owns this native parent and its DPI context.
        let dpi = unsafe { GetDpiForWindow(parent) }.max(96) as i32;
        let px = |dip: i32| dip * dpi / 96;
        let bounds = |left, top, right, bottom| RECT {
            left: rect.left + px(left),
            top: rect.top + px(top),
            right: (rect.left + px(right)).min(rect.right),
            bottom: (rect.top + px(bottom)).min(rect.bottom),
        };
        let width = (rect.right - rect.left) * 96 / dpi;
        let height = (control_height(self.search) * 96 / dpi).max(18);
        let label_top = height + 14;
        let search_top = label_top + 20;
        let descendants_top = search_top + height + 8;
        controls::place(
            parent,
            &[
                (self.hide, bounds(8, 4, 54, 4 + height)),
                (self.heading, bounds(62, 8, width - 8, 4 + height)),
                (self.label, bounds(8, label_top, width - 8, label_top + 18)),
                (
                    self.search,
                    bounds(8, search_top, width - 8, search_top + height),
                ),
                (
                    self.descendants,
                    bounds(8, descendants_top, width - 8, descendants_top + height),
                ),
                (
                    self.tree,
                    RECT {
                        left: rect.left + px(4),
                        top: (rect.top + px(descendants_top + height + 4)).min(rect.bottom),
                        right: rect.right - px(4),
                        bottom: rect.bottom,
                    },
                ),
            ],
        );
    }

    pub(super) fn command(&self, id: u16, code: u16, current: &Query) -> Option<Query> {
        if self.updating.get() {
            return None;
        }
        let mut query = current.clone();
        match id {
            ids::IDC_PROCESS_SEARCH if code == EN_CHANGE as u16 => {
                query.tree_text = controls::text(self.search)
            }
            ids::IDC_PROCESS_DESCENDANTS if code == BN_CLICKED as u16 => {
                // SAFETY: Read the native checkbox's accepted state on its owning thread.
                query.descendants =
                    unsafe { SendMessageW(self.descendants, BM_GETCHECK, None, None) }.0
                        == BST_CHECKED.0 as isize;
            }
            _ => return None,
        }
        (query != *current).then_some(query)
    }

    pub(super) fn refresh(&self, rows: &Rows, query: &Query) {
        self.updating.set(true);
        // Native edits own caret/selection. Only explicit reset or restored query changes text.
        controls::set_text(self.search, &query.tree_text);
        // SAFETY: The native checkbox retains ordinary keyboard and accessibility behavior.
        unsafe {
            let checked = if query.descendants {
                BST_CHECKED
            } else {
                BST_UNCHECKED
            };
            if SendMessageW(self.descendants, BM_GETCHECK, None, None).0 != checked.0 as isize {
                SendMessageW(
                    self.descendants,
                    BM_SETCHECK,
                    Some(WPARAM(checked.0 as usize)),
                    None,
                );
            }
        }
        controls::enable(self.tree, rows.query() == query);
        if rows.query() == query {
            self.set_nodes(rows.tree(), query.owner, !query.tree_text.trim().is_empty());
        }
        self.updating.set(false);
    }

    fn set_nodes(&self, nodes: &[ProcessNode], selected: Owner, searching: bool) {
        let desired: HashMap<_, _> = nodes.iter().map(|node| (node.owner, node)).collect();
        let mut removed: HashSet<_> = self
            .items
            .borrow()
            .iter()
            .filter_map(|(&owner, item)| {
                desired
                    .get(&owner)
                    .is_none_or(|node| node.parent != item.parent)
                    .then_some(owner)
            })
            .collect();
        loop {
            let before = removed.len();
            for (&owner, item) in self.items.borrow().iter() {
                if owner != Owner::All && removed.contains(&item.parent) {
                    removed.insert(owner);
                }
            }
            if before == removed.len() {
                break;
            }
        }
        let handles: Vec<_> = removed
            .iter()
            .filter_map(|owner| self.items.borrow().get(owner).map(|item| item.handle))
            .collect();
        for handle in handles {
            // SAFETY: Remove only retired/moved branches, preserving every surviving handle.
            unsafe {
                SendMessageW(self.tree, TVM_DELETEITEM, None, Some(LPARAM(handle.0)));
            }
        }
        self.items
            .borrow_mut()
            .retain(|owner, _| !removed.contains(owner));
        self.owners
            .borrow_mut()
            .retain(|_, owner| !removed.contains(owner));
        for node in nodes {
            let existing = self
                .items
                .borrow()
                .get(&node.owner)
                .map(|item| (item.handle, item.label != node.label));
            if let Some((handle, changed)) = existing {
                if changed {
                    let mut label = node.label.to_vec();
                    label.push(0);
                    let item = TVITEMW {
                        mask: TVIF_TEXT,
                        hItem: handle,
                        pszText: PWSTR(label.as_mut_ptr()),
                        ..Default::default()
                    };
                    // SAFETY: TreeView copies this bounded temporary text synchronously.
                    unsafe {
                        SendMessageW(
                            self.tree,
                            TVM_SETITEMW,
                            None,
                            Some(LPARAM(&item as *const _ as isize)),
                        );
                    }
                }
                if let Some(item) = self.items.borrow_mut().get_mut(&node.owner) {
                    item.label = node.label.clone();
                    item.target = node.target;
                }
                continue;
            }
            let parent = if node.owner == Owner::All {
                TVI_ROOT
            } else {
                self.items
                    .borrow()
                    .get(&node.parent)
                    .map_or(TVI_ROOT, |item| item.handle)
            };
            let mut label = node.label.to_vec();
            label.push(0);
            let insert = TVINSERTSTRUCTW {
                hParent: parent,
                hInsertAfter: TVI_LAST,
                Anonymous: TVINSERTSTRUCTW_0 {
                    item: TVITEMW {
                        mask: TVIF_TEXT,
                        pszText: PWSTR(label.as_mut_ptr()),
                        ..Default::default()
                    },
                },
            };
            // SAFETY: This owned TreeView copies the item and text before returning.
            let handle = HTREEITEM(
                unsafe {
                    SendMessageW(
                        self.tree,
                        TVM_INSERTITEMW,
                        None,
                        Some(LPARAM(&insert as *const _ as isize)),
                    )
                }
                .0,
            );
            if handle.0 == 0 {
                continue;
            }
            self.items.borrow_mut().insert(
                node.owner,
                Item {
                    handle,
                    parent: node.parent,
                    label: node.label.clone(),
                    target: node.target,
                },
            );
            self.owners.borrow_mut().insert(handle.0, node.owner);
        }
        let branches: Vec<_> = self
            .items
            .borrow()
            .iter()
            .map(|(owner, item)| {
                (
                    item.handle,
                    searching || !self.collapsed.borrow().contains(owner),
                )
            })
            .collect();
        for (handle, expanded) in branches {
            let mut item = TVITEMW {
                mask: TVIF_STATE | TVIF_CHILDREN,
                stateMask: TVIS_EXPANDED,
                hItem: handle,
                ..Default::default()
            };
            // SAFETY: Query only native item state, expanding branches only when needed.
            unsafe {
                SendMessageW(
                    self.tree,
                    TVM_GETITEMW,
                    None,
                    Some(LPARAM(&mut item as *mut _ as isize)),
                );
                if item.cChildren.0 != 0 && (item.state.0 & TVIS_EXPANDED.0 != 0) != expanded {
                    SendMessageW(
                        self.tree,
                        TVM_EXPAND,
                        Some(WPARAM(if expanded {
                            TVE_EXPAND.0
                        } else {
                            TVE_COLLAPSE.0
                        } as usize)),
                        Some(LPARAM(handle.0)),
                    );
                }
            }
        }
        let handle = self
            .items
            .borrow()
            .get(&selected)
            .map(|item| item.handle)
            .unwrap_or_default();
        // SAFETY: Selection is the query's process scope; ignore resulting notifications during refresh.
        unsafe {
            if SendMessageW(
                self.tree,
                TVM_GETNEXTITEM,
                Some(WPARAM(TVGN_CARET as usize)),
                None,
            )
            .0 != handle.0
            {
                SendMessageW(
                    self.tree,
                    TVM_SELECTITEM,
                    Some(WPARAM(TVGN_CARET as usize)),
                    Some(LPARAM(handle.0)),
                );
            }
        }
    }

    pub(super) unsafe fn notify(&self, lparam: LPARAM, current: &Query) -> Option<Event> {
        if lparam.0 == 0 {
            return None;
        }
        // SAFETY: Host forwards a live WM_NOTIFY payload; inspect its sender before reading more.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.tree || self.updating.get() {
            return None;
        }
        match header.code {
            TVN_SELCHANGEDW => {
                // SAFETY: This notification carries NMTREEVIEWW.
                let info = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                let owner = self.owners.borrow().get(&info.itemNew.hItem.0).copied()?;
                let mut query = current.clone();
                query.owner = owner;
                (query != *current).then_some(Event::Query(query))
            }
            TVN_ITEMEXPANDEDW => {
                // SAFETY: Expansion notifications carry NMTREEVIEWW.
                let info = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                if let Some(owner) = self.owners.borrow().get(&info.itemNew.hItem.0).copied() {
                    if info.itemNew.state.0 & TVIS_EXPANDED.0 != 0 {
                        self.collapsed.borrow_mut().remove(&owner);
                    } else {
                        self.collapsed.borrow_mut().insert(owner);
                    }
                }
                None
            }
            NM_DBLCLK => self
                .hit_item()
                .and_then(|item| self.target_at(item))
                .map(|target| Event::Action(Action::Explore, target)),
            NM_RCLICK => {
                let item = self.hit_item()?;
                // SAFETY: Select the actual clicked item before its context menu.
                unsafe {
                    SendMessageW(
                        self.tree,
                        TVM_SELECTITEM,
                        Some(WPARAM(TVGN_CARET as usize)),
                        Some(LPARAM(item.0)),
                    );
                }
                self.process_menu(false)
            }
            TVN_KEYDOWN => {
                // SAFETY: The native notification supplies its packed key record.
                let key = unsafe {
                    std::ptr::addr_of!((*(lparam.0 as *const NMTVKEYDOWN)).wVKey).read_unaligned()
                };
                match key {
                    0x0d => self
                        .target()
                        .map(|target| Event::Action(Action::Explore, target)),
                    0x5d => self.process_menu(true),
                    // SAFETY: Read-only input state on this UI thread.
                    0x79 if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 => {
                        self.process_menu(true)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn target(&self) -> Option<Target> {
        // SAFETY: Bounded native selection query on this TreeView.
        let handle = unsafe {
            SendMessageW(
                self.tree,
                TVM_GETNEXTITEM,
                Some(WPARAM(TVGN_CARET as usize)),
                None,
            )
        }
        .0;
        self.target_at(HTREEITEM(handle))
    }

    fn target_at(&self, item: HTREEITEM) -> Option<Target> {
        let owner = self.owners.borrow().get(&item.0).copied()?;
        self.items.borrow().get(&owner)?.target
    }

    fn hit_item(&self) -> Option<HTREEITEM> {
        let mut hit = TVHITTESTINFO::default();
        // SAFETY: Read and hit-test this native TreeView's current pointer position.
        unsafe {
            GetCursorPos(&mut hit.pt).ok()?;
            if !windows::Win32::Graphics::Gdi::ScreenToClient(self.tree, &mut hit.pt).as_bool() {
                return None;
            }
            SendMessageW(
                self.tree,
                TVM_HITTEST,
                None,
                Some(LPARAM(&mut hit as *mut _ as isize)),
            );
        }
        (hit.hItem.0 != 0 && hit.flags.0 & (TVHT_ONITEMLABEL.0 | TVHT_ONITEMICON.0) != 0)
            .then_some(hit.hItem)
    }

    pub(super) fn menu_position(&self, keyboard: bool) -> Option<POINT> {
        let mut point = POINT::default();
        // SAFETY: Native queries address only this TreeView on its owning thread.
        unsafe {
            if keyboard {
                let item = HTREEITEM(
                    SendMessageW(
                        self.tree,
                        TVM_GETNEXTITEM,
                        Some(WPARAM(TVGN_CARET as usize)),
                        None,
                    )
                    .0,
                );
                if item.0 == 0 {
                    return None;
                }
                SendMessageW(self.tree, TVM_ENSUREVISIBLE, None, Some(LPARAM(item.0)));
                let mut bounds = RECT::default();
                // TVM_GETITEMRECT takes the item handle in the RECT's first
                // pointer-sized bytes. RECT does not promise pointer alignment.
                std::ptr::write_unaligned((&mut bounds as *mut RECT).cast::<HTREEITEM>(), item);
                if SendMessageW(
                    self.tree,
                    TVM_GETITEMRECT,
                    Some(WPARAM(1)),
                    Some(LPARAM(&mut bounds as *mut _ as isize)),
                )
                .0 == 0
                {
                    return None;
                }
                point = POINT {
                    x: bounds.left,
                    y: bounds.bottom,
                };
                if !windows::Win32::Graphics::Gdi::ClientToScreen(self.tree, &mut point).as_bool() {
                    return None;
                }
            } else {
                GetCursorPos(&mut point).ok()?;
            }
        }
        Some(point)
    }

    fn process_menu(&self, keyboard: bool) -> Option<Event> {
        let target = self.target();
        let point = self.menu_position(keyboard)?;
        // SAFETY: This menu belongs to the UI thread; all model borrows ended before tracking.
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let enabled = if target.is_some() {
                MF_ENABLED
            } else {
                MF_GRAYED
            };
            let added = AppendMenuW(
                menu,
                MF_STRING | enabled,
                ids::IDM_PROCESS_EXPLORE as usize,
                w!("Explore process"),
            )
            .and_then(|()| {
                AppendMenuW(
                    menu,
                    MF_STRING | enabled,
                    ids::IDM_PROCESS_TERMINATE as usize,
                    w!("Terminate process"),
                )
            })
            .and_then(|()| {
                AppendMenuW(
                    menu,
                    MF_STRING | enabled,
                    ids::IDM_PROCESS_VIRUSTOTAL as usize,
                    w!("View on VirusTotal"),
                )
            });
            if added.is_err() {
                let _ = DestroyMenu(menu);
                return None;
            }
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                None,
                self.tree,
                None,
            )
            .0 as u16;
            let _ = DestroyMenu(menu);
            let action = match command {
                ids::IDM_PROCESS_EXPLORE => Action::Explore,
                ids::IDM_PROCESS_TERMINATE => Action::Terminate,
                ids::IDM_PROCESS_VIRUSTOTAL => Action::VirusTotal,
                _ => return None,
            };
            target.map(|target| Event::Action(action, target))
        }
    }
}

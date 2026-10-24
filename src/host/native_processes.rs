//! Hidden native journey for the process pane and prepared table queries.

use super::*;
use crate::app::{
    exploration::{Grouping, Owner},
    native_checks as facts,
};
use crate::connections::ProcessId;
use std::time::Duration;
use windows::Win32::UI::Controls::*;
use windows::core::PWSTR;

thread_local! { static REQUESTED: Cell<bool> = const { Cell::new(false) }; }

pub(super) fn requested() -> bool {
    REQUESTED.get()
}

#[test]
#[ignore = "Creates only owned hidden native controls and a deterministic scene worker; run alone with a process watchdog"]
fn native_process_pane_preserves_query_and_layout_state() -> Result<()> {
    struct Scope;
    impl Drop for Scope {
        fn drop(&mut self) {
            REQUESTED.set(false);
        }
    }
    REQUESTED.set(true);
    let _scope = Scope;
    facts::run()
}

pub(super) fn exercise(host: &Host) -> Result<()> {
    let result = journey(host);
    // SAFETY: Cleanup runs outside FFI callbacks and destroys only this
    // fixture's owned top-level window, including all native children.
    let cleanup = unsafe { DestroyWindow(host.window.get()) };
    result.and(cleanup)
}

fn require(value: bool, reason: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(Error::new(E_FAIL, reason))
    }
}

fn pump(host: &Host) -> Result<()> {
    let mut message = MSG::default();
    for _ in 0..512 {
        // SAFETY: Dispatch only on the fixture's UI thread through the same
        // production routes as the ordinary loop. No global input is sent.
        unsafe {
            if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                return Ok(());
            }
            if message.message == WM_QUIT {
                PostQuitMessage(message.wParam.0 as i32);
                return Err(Error::new(
                    E_FAIL,
                    "Process fixture closed before completion",
                ));
            }
            if host.navigation_key(&message)
                || IsDialogMessageW(host.window.get(), &message).as_bool()
            {
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Err(Error::new(
        E_FAIL,
        "Process fixture message dispatch did not quiesce",
    ))
}

fn command(host: &Host, id: u16) -> Result<()> {
    // SAFETY: Numeric command to this same-thread owned window.
    unsafe {
        SendMessageW(
            host.window.get(),
            WM_COMMAND,
            Some(WPARAM(id as usize)),
            None,
        );
    }
    pump(host)
}

fn control(host: &Host, id: u16) -> Result<HWND> {
    // SAFETY: Query a child belonging to the fixture's owned window.
    unsafe { GetDlgItem(Some(host.window.get()), id as i32) }
}

fn shown(window: HWND) -> bool {
    // SAFETY: Read this UI thread's native style. IsWindowVisible would also
    // test the deliberately hidden top-level window, obscuring child state.
    unsafe { GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 }
}

fn settle(host: &Host) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        pump(host)?;
        if facts::scene_current(&host.app)
            && host
                .app
                .exploration_rows()
                .is_some_and(|rows| rows.query() == &host.app.exploration_query())
        {
            return Ok(());
        }
        require(
            Instant::now() < deadline,
            "Current process query did not reach the native table",
        )?;
    }
}

fn count(host: &Host) -> Result<usize> {
    let table = host
        .exploration
        .get()
        .ok_or_else(|| Error::new(E_FAIL, "Native table missing"))?;
    // SAFETY: Numeric query of this fixture's same-thread ListView.
    Ok(unsafe { SendMessageW(table.window(), LVM_GETITEMCOUNT, None, None) }.0 as usize)
}

fn search(host: &Host, id: u16, text: &str) -> Result<()> {
    let text = HSTRING::from(text);
    // SAFETY: SetWindowTextW raises the real edit notification synchronously;
    // its string remains live for the call and no other window is addressed.
    unsafe {
        SetWindowTextW(control(host, id)?, &text)?;
    }
    pump(host)
}

fn group(host: &Host, grouping: Grouping) -> Result<()> {
    let combo = control(host, ids::IDC_TABLE_GROUP)?;
    let index = match grouping {
        Grouping::Programs => 0,
        Grouping::Processes => 1,
        Grouping::Connections => 2,
    };
    // SAFETY: In-process native selection, followed by the same notification
    // that a user changing this ComboBox sends to its parent.
    unsafe {
        SendMessageW(combo, CB_SETCURSEL, Some(WPARAM(index)), None);
        SendMessageW(
            host.window.get(),
            WM_COMMAND,
            Some(WPARAM(
                ids::IDC_TABLE_GROUP as usize | ((CBN_SELCHANGE as usize) << 16),
            )),
            Some(LPARAM(combo.0 as isize)),
        );
    }
    settle(host)?;
    require(
        host.app.exploration_query().grouping == grouping,
        "Native grouping notification did not update the query",
    )
}

fn item_text(tree: HWND, item: HTREEITEM) -> Result<String> {
    let mut buffer = [0u16; 256];
    let mut read = TVITEMW {
        mask: TVIF_TEXT,
        hItem: item,
        pszText: PWSTR(buffer.as_mut_ptr()),
        cchTextMax: buffer.len() as i32,
        ..Default::default()
    };
    // SAFETY: The item and bounded output buffer belong to this process and
    // remain live throughout the synchronous TreeView request.
    let available = unsafe {
        SendMessageW(
            tree,
            TVM_GETITEMW,
            None,
            Some(LPARAM(&mut read as *mut _ as isize)),
        )
    }
    .0;
    require(available != 0, "Native process tree item could not be read")?;
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .ok_or_else(|| Error::new(E_FAIL, "Native process tree text exceeded its bound"))?;
    Ok(String::from_utf16_lossy(&buffer[..length]))
}

fn first_child(tree: HWND) -> HTREEITEM {
    // SAFETY: Numeric traversal of the fixture's native tree root and child.
    unsafe {
        let root = SendMessageW(
            tree,
            TVM_GETNEXTITEM,
            Some(WPARAM(TVGN_ROOT as usize)),
            None,
        );
        HTREEITEM(
            SendMessageW(
                tree,
                TVM_GETNEXTITEM,
                Some(WPARAM(TVGN_CHILD as usize)),
                Some(LPARAM(root.0)),
            )
            .0,
        )
    }
}

fn select_process(host: &Host, pid: u32) -> Result<()> {
    let tree = control(host, ids::IDC_PROCESS_TREE)?;
    let mut item = first_child(tree);
    let name = format!("fixture-{pid}.exe");
    while item.0 != 0 {
        if item_text(tree, item)?.contains(&name) {
            // SAFETY: Select a real item in the owned tree. Its SELCHANGED
            // notification runs the production process selection transition.
            unsafe {
                SendMessageW(
                    tree,
                    TVM_SELECTITEM,
                    Some(WPARAM(TVGN_CARET as usize)),
                    Some(LPARAM(item.0)),
                );
            }
            settle(host)?;
            return require(
                host.app.exploration_query().owner
                    == Owner::Process(ProcessId { pid, generation: 1 }),
                "Native process selection did not preserve its process instance",
            );
        }
        // SAFETY: Continue through this root's same-thread native children.
        item = HTREEITEM(
            unsafe {
                SendMessageW(
                    tree,
                    TVM_GETNEXTITEM,
                    Some(WPARAM(TVGN_NEXT as usize)),
                    Some(LPARAM(item.0)),
                )
            }
            .0,
        );
    }
    Err(Error::new(
        E_FAIL,
        "Declared fixture process was absent from the native tree",
    ))
}

fn selected_process(host: &Host, pid: u32) -> Result<()> {
    let tree = control(host, ids::IDC_PROCESS_TREE)?;
    // SAFETY: Read native selection without changing focus or selection.
    let selected = HTREEITEM(
        unsafe {
            SendMessageW(
                tree,
                TVM_GETNEXTITEM,
                Some(WPARAM(TVGN_CARET as usize)),
                None,
            )
        }
        .0,
    );
    require(
        selected.0 != 0 && item_text(tree, selected)?.contains(&format!("fixture-{pid}.exe")),
        "Hiding or restoring the pane lost native process selection",
    )
}

fn menu_checked(host: &Host, checked: bool) -> Result<()> {
    // SAFETY: Read only the fixture's own menu and invoke its production
    // opening notification so the checked state reflects current commands.
    unsafe {
        let menu = GetSubMenu(GetMenu(host.window.get()), 1);
        require(!menu.is_invalid(), "Native View menu missing")?;
        SendMessageW(
            host.window.get(),
            WM_INITMENUPOPUP,
            Some(WPARAM(menu.0 as usize)),
            None,
        );
        let state = GetMenuState(menu, ids::IDM_PROCESS_PANE as u32, MF_BYCOMMAND);
        require(
            state != u32::MAX && (state & MF_CHECKED.0 != 0) == checked,
            "View menu check disagrees with process pane visibility",
        )
    }
}

fn resize(host: &Host, width: i32, height: i32) -> Result<()> {
    // SAFETY: Resize only this fixture's hidden window. Its real WM_SIZE
    // applies the production process/map/table layout.
    unsafe {
        SetWindowPos(
            host.window.get(),
            None,
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )?;
    }
    pump(host)
}

fn tree_width(host: &Host) -> Result<i32> {
    let mut rect = RECT::default();
    // SAFETY: Query only the fixture's native process tree bounds.
    unsafe {
        GetWindowRect(control(host, ids::IDC_PROCESS_TREE)?, &mut rect)?;
    }
    Ok(rect.right - rect.left)
}

fn search_reveals_collapsed_ancestry(
    host: &Host,
    snapshot: &crate::connections::Snapshot,
) -> Result<()> {
    use crate::{
        app::exploration::{Query, Rows},
        connections::Process,
    };
    let parent = ProcessId {
        pid: 101,
        generation: 1,
    };
    let child = ProcessId {
        pid: 202,
        generation: 1,
    };
    let processes = std::collections::HashMap::from([
        (
            parent,
            Process {
                name: Some("parent.exe".into()),
                ..Default::default()
            },
        ),
        (
            child,
            Process {
                name: Some("child.exe".into()),
                parent: Some(parent),
                ..Default::default()
            },
        ),
    ]);
    let pane = host
        .processes
        .get()
        .ok_or_else(|| Error::new(E_FAIL, "Native pane missing"))?;
    let tree = pane.tree_window();
    let mut query = Query {
        owner: Owner::Process(parent),
        ..Default::default()
    };
    let prepare = |query: &Query| Rows::prepare_filtered(snapshot, None, &processes, None, query);
    pane.refresh(&prepare(&query), &query);
    let parent_item = first_child(tree);
    require(
        item_text(tree, parent_item)?.contains("parent.exe"),
        "Expected native parent branch missing",
    )?;
    let expanded = || {
        // SAFETY: Numeric state query of this fixture's owned native tree item.
        unsafe {
            SendMessageW(
                tree,
                TVM_GETITEMSTATE,
                Some(WPARAM(parent_item.0 as usize)),
                Some(LPARAM(TVIS_EXPANDED.0 as isize)),
            )
        }
        .0 & TVIS_EXPANDED.0 as isize
            != 0
    };
    // SAFETY: Exercise the selected branch's native Left-key behavior without
    // moving focus or injecting physical input. TVM_EXPAND can suppress repeat
    // expansion notifications after TVIS_EXPANDEDONCE, unlike user navigation.
    unsafe {
        SendMessageW(tree, WM_KEYDOWN, Some(WPARAM(0x25)), None);
    }
    require(!expanded(), "Native parent did not collapse")?;
    query.tree_text = "child.exe".into();
    pane.refresh(&prepare(&query), &query);
    require(
        expanded(),
        "Process search left its matching child behind a collapsed parent",
    )?;
    query.tree_text.clear();
    pane.refresh(&prepare(&query), &query);
    require(
        !expanded(),
        "Clearing process search lost the original collapse state",
    )?;
    query.owner = Owner::Process(parent);
    pane.refresh(&prepare(&query), &query);
    let point = pane
        .menu_position(true)
        .ok_or_else(|| Error::new(E_FAIL, "Keyboard menu anchor unavailable"))?;
    let mut bounds = RECT::default();
    // SAFETY: Query the owned tree bounds, without moving the physical pointer.
    unsafe {
        GetWindowRect(tree, &mut bounds)?;
    }
    require(
        point.x >= bounds.left
            && point.x < bounds.right
            && point.y > bounds.top
            && point.y <= bounds.bottom,
        "Keyboard menu was not anchored to its selected native tree row",
    )?;
    for id in [
        ids::IDC_PROCESS_TREE,
        ids::IDC_PROCESS_SEARCH,
        ids::IDC_PROCESS_DESCENDANTS,
        ids::IDC_PROCESS_HIDE,
        ids::IDC_TABLE_SEARCH,
        ids::IDC_TABLE_FILTER,
        ids::IDC_TABLE_GROUP,
        ids::IDC_TABLE_CLEAR,
    ] {
        require(
            host.can_escape_exploration(control(host, id)?),
            "A new exploration control lost its Escape route",
        )?;
    }
    eprintln!("native-processes check=collapsed-search-restoration-keyboard-anchor-and-escape");
    Ok(())
}

fn journey(host: &Host) -> Result<()> {
    let snapshot = facts::facts(&host.app, facts::observations(), 100, 1, None);
    facts::scene(&host.app, &snapshot, false);
    facts::enable_scene_preparation(&host.app);
    command(host, ids::IDM_TABLE_ONLY)?;
    settle(host)?;
    let tree = control(host, ids::IDC_PROCESS_TREE)?;
    require(shown(tree), "F4 did not show the native process tree")?;
    require(
        // SAFETY: Numeric count query of this same-thread native TreeView.
        unsafe { SendMessageW(tree, TVM_GETCOUNT, None, None) }.0 == 4,
        "Process tree did not contain All and the three contributing instances",
    )?;
    menu_checked(host, true)?;
    require(
        count(host)? == 3,
        "Programs grouping did not show three distinct fixture programs",
    )?;
    select_process(host, 101)?;
    require(
        count(host)? == 1,
        "Process selection did not narrow Programs grouping",
    )?;
    for descendants in [false, true] {
        // SAFETY: BM_CLICK exercises this owned native checkbox and its real
        // BN_CLICKED notification without moving the physical pointer.
        unsafe {
            SendMessageW(
                control(host, ids::IDC_PROCESS_DESCENDANTS)?,
                BM_CLICK,
                None,
                None,
            );
        }
        settle(host)?;
        require(
            host.app.exploration_query().descendants == descendants,
            "Native descendants checkbox did not update the process query",
        )?;
    }
    group(host, Grouping::Connections)?;
    require(
        count(host)? == 2,
        "Connections grouping merged distinct observation identities",
    )?;
    group(host, Grouping::Programs)?;
    require(
        count(host)? == 1,
        "Returning to Programs duplicated its combined total",
    )?;
    eprintln!("native-processes check=native-tree-query-and-grouping");

    search(host, ids::IDC_PROCESS_SEARCH, "202")?;
    settle(host)?;
    require(
        host.app.exploration_query().tree_text == "202",
        "Process search did not reach the prepared query",
    )?;
    require(
        // SAFETY: Numeric query of the fixture's owned same-thread TreeView.
        unsafe { SendMessageW(tree, TVM_GETCOUNT, None, None) }.0 == 2,
        "Process search did not narrow the native tree",
    )?;
    search(host, ids::IDC_PROCESS_SEARCH, "")?;
    settle(host)?;
    command(host, ids::IDC_TABLE_CLEAR)?;
    settle(host)?;
    group(host, Grouping::Connections)?;
    search(host, ids::IDC_TABLE_SEARCH, "no-such-fixture-process")?;
    settle(host)?;
    require(
        count(host)? == 0 && shown(control(host, ids::IDC_TABLE_CLEAR)?),
        "An empty result lost the reachable Clear command",
    )?;
    command(host, ids::IDC_TABLE_CLEAR)?;
    settle(host)?;
    require(
        !host.app.exploration_query().has_filters() && count(host)? == 5,
        "Clear did not restore the complete accepted observation membership",
    )?;

    // Queue several real edit notifications before accepting worker replies.
    // Only the last query is allowed to publish ready rows.
    search(host, ids::IDC_TABLE_SEARCH, "fixture-101")?;
    search(host, ids::IDC_TABLE_SEARCH, "no-such-fixture-process")?;
    search(host, ids::IDC_TABLE_SEARCH, "fixture-202")?;
    settle(host)?;
    require(
        host.app.exploration_query().text == "fixture-202" && count(host)? == 2,
        "A superseded search replaced the latest query's rows",
    )?;
    command(host, ids::IDC_TABLE_CLEAR)?;
    settle(host)?;
    eprintln!("native-processes check=search-empty-clear-and-latest-query");

    select_process(host, 101)?;
    command(host, ids::IDC_PROCESS_HIDE)?;
    require(
        !host.process_pane.get() && !shown(tree) && shown(control(host, ids::IDC_PROCESS_REVEAL)?),
        "Header hide did not expose the pane's reveal command",
    )?;
    selected_process(host, 101)?;
    menu_checked(host, false)?;
    command(host, ids::IDC_PROCESS_REVEAL)?;
    require(
        host.process_pane.get() && shown(tree),
        "Edge reveal did not restore the pane",
    )?;
    selected_process(host, 101)?;
    command(host, ids::IDM_PROCESS_PANE)?;
    require(
        !host.process_pane.get() && !shown(tree),
        "View command did not hide the same pane",
    )?;
    command(host, ids::IDM_PROCESS_PANE)?;
    selected_process(host, 101)?;
    menu_checked(host, true)?;

    host.process_width.set(420);
    resize(host, 1300, 650)?;
    let wide = tree_width(host)?;
    resize(host, 480, 650)?;
    require(
        tree_width(host)? < wide && host.process_width.get() == 420,
        "Narrow layout overwrote the requested process pane width or failed to clamp it",
    )?;
    resize(host, 1300, 650)?;
    require(
        tree_width(host)? == wide && host.process_width.get() == 420,
        "Wide layout did not restore the requested process pane width",
    )?;
    for mode in [ids::IDM_MAP_ONLY, ids::IDM_MAP_TABLE] {
        command(host, mode)?;
        require(!shown(tree), "Map modes retained the F4-only process pane")?;
    }
    command(host, ids::IDM_TABLE_ONLY)?;
    settle(host)?;
    require(
        shown(tree) && host.process_pane.get(),
        "Returning to F4 lost pane visibility",
    )?;
    selected_process(host, 101)?;
    require(
        host.process_width.get() == 420 && tree_width(host)? == wide,
        "View changes discarded the desired process pane width",
    )?;
    eprintln!("native-processes check=hide-reveal-menu-width-and-view-restoration");
    search_reveals_collapsed_ancestry(host, &snapshot)?;
    Ok(())
}

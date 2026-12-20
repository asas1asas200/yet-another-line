//! The Common Item Dialog (`IFileOpenDialog`, `IFileSaveDialog`), opened as Qt opens LINE's file
//! dialogs (ticket 72): from the window thread, modal to the main window, with the options, the
//! file types, the folder and the name a test asks for, and an `IFileDialogEvents` that keeps what
//! `GetResults` gives when the dialog says the user chose (`OnFileOk`), as Qt does. The dialog is
//! Wine's own, or the desktop's file chooser through the portal on a Runtime whose common dialogs
//! reach it; how it ended, and what the application heard, is the answer of `item-dialog-result`.
//!
//! windows-sys has no COM interfaces: the few this needs are laid out here, as their vtables are.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows_sys::Win32::UI::Shell::SHCreateItemFromParsingName;
use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

use stand_in_common::wide;

use crate::control::quote;

const CLSID_FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xdc1c5a9c_e88a_4dde_a5a1_60f82a20aef7);
const CLSID_FILE_SAVE_DIALOG: GUID = GUID::from_u128(0xc0b4e2f3_ba21_4773_8dba_335ec946eb8b);
const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_IFILE_DIALOG: GUID = GUID::from_u128(0x42f85136_db7e_439c_85f1_e4075d135fc8);
const IID_IFILE_OPEN_DIALOG: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
const IID_IFILE_DIALOG_EVENTS: GUID = GUID::from_u128(0x973510db_7d7f_452b_8975_74a85828d354);
const IID_ISHELL_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);

const FOS_PICKFOLDERS: u32 = 0x20;
const FOS_FORCEFILESYSTEM: u32 = 0x40;
const FOS_ALLOWMULTISELECT: u32 = 0x200;
const SIGDN_FILESYSPATH: i32 = 0x8005_8000_u32 as i32;
const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002_u32 as i32;

type This = *mut c_void;

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(This, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(This) -> u32,
    release: unsafe extern "system" fn(This) -> u32,
}

#[repr(C)]
struct FilterSpec {
    name: PCWSTR,
    spec: PCWSTR,
}

#[repr(C)]
struct IFileDialogVtbl {
    base: IUnknownVtbl,
    show: unsafe extern "system" fn(This, HWND) -> HRESULT,
    set_file_types: unsafe extern "system" fn(This, u32, *const FilterSpec) -> HRESULT,
    set_file_type_index: unsafe extern "system" fn(This, u32) -> HRESULT,
    get_file_type_index: unsafe extern "system" fn(This, *mut u32) -> HRESULT,
    advise: unsafe extern "system" fn(This, This, *mut u32) -> HRESULT,
    unadvise: unsafe extern "system" fn(This, u32) -> HRESULT,
    set_options: unsafe extern "system" fn(This, u32) -> HRESULT,
    get_options: unsafe extern "system" fn(This, *mut u32) -> HRESULT,
    set_default_folder: unsafe extern "system" fn(This, This) -> HRESULT,
    set_folder: unsafe extern "system" fn(This, This) -> HRESULT,
    get_folder: unsafe extern "system" fn(This, *mut This) -> HRESULT,
    get_current_selection: unsafe extern "system" fn(This, *mut This) -> HRESULT,
    set_file_name: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
    get_file_name: unsafe extern "system" fn(This, *mut PWSTR) -> HRESULT,
    set_title: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
    set_ok_button_label: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
    set_file_name_label: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
    get_result: unsafe extern "system" fn(This, *mut This) -> HRESULT,
}

#[repr(C)]
struct IFileOpenDialogVtbl {
    base: IFileDialogVtbl,
    add_place: usize,
    set_default_extension: usize,
    close: usize,
    set_client_guid: usize,
    clear_client_data: usize,
    set_filter: usize,
    get_results: unsafe extern "system" fn(This, *mut This) -> HRESULT,
}

#[repr(C)]
struct IShellItemVtbl {
    base: IUnknownVtbl,
    bind_to_handler: usize,
    get_parent: usize,
    get_display_name: unsafe extern "system" fn(This, i32, *mut PWSTR) -> HRESULT,
}

#[repr(C)]
struct IShellItemArrayVtbl {
    base: IUnknownVtbl,
    bind_to_handler: usize,
    get_property_store: usize,
    get_property_description_list: usize,
    get_attributes: usize,
    get_count: unsafe extern "system" fn(This, *mut u32) -> HRESULT,
    get_item_at: unsafe extern "system" fn(This, u32, *mut This) -> HRESULT,
}

/// The vtable of the object `this` points to, as `T`.
///
/// # Safety
/// `this` is a live COM object whose vtable begins as `T` does.
unsafe fn vtbl<'a, T>(this: This) -> &'a T {
    // SAFETY: as the caller promises.
    unsafe { &**(this as *const *const T) }
}

fn release(this: This) {
    if !this.is_null() {
        // SAFETY: every object here is a COM object, whose vtable begins with IUnknown's.
        unsafe { (vtbl::<IUnknownVtbl>(this).release)(this) };
    }
}

/// The file system path of a shell item.
fn item_path(item: This) -> Option<String> {
    let mut name: PWSTR = null_mut();
    // SAFETY: `item` is an IShellItem; the name it gives is freed with CoTaskMemFree.
    unsafe {
        if (vtbl::<IShellItemVtbl>(item).get_display_name)(item, SIGDN_FILESYSPATH, &mut name) < 0
            || name.is_null()
        {
            return None;
        }
        let len = (0..).take_while(|&i| *name.add(i) != 0).count();
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        CoTaskMemFree(name as *const c_void);
        Some(path)
    }
}

/// What the dialog gives as chosen now: `GetResults` for an open dialog, `GetResult` else.
fn results(dialog: This) -> Vec<String> {
    let mut paths = Vec::new();
    // SAFETY: `dialog` is an IFileDialog; the objects it gives are released here.
    unsafe {
        let mut open: This = null_mut();
        if (vtbl::<IUnknownVtbl>(dialog).query_interface)(dialog, &IID_IFILE_OPEN_DIALOG, &mut open)
            >= 0
            && !open.is_null()
        {
            let mut array: This = null_mut();
            if (vtbl::<IFileOpenDialogVtbl>(open).get_results)(open, &mut array) >= 0
                && !array.is_null()
            {
                let mut count = 0;
                (vtbl::<IShellItemArrayVtbl>(array).get_count)(array, &mut count);
                for i in 0..count {
                    let mut item: This = null_mut();
                    if (vtbl::<IShellItemArrayVtbl>(array).get_item_at)(array, i, &mut item) >= 0 {
                        paths.extend(item_path(item));
                        release(item);
                    }
                }
                release(array);
            }
            release(open);
            if !paths.is_empty() {
                return paths;
            }
        }
        let mut item: This = null_mut();
        if (vtbl::<IFileDialogVtbl>(dialog).get_result)(dialog, &mut item) >= 0 && !item.is_null() {
            paths.extend(item_path(item));
            release(item);
        }
    }
    paths
}

/// What a test asked of the dialog.
#[derive(Debug, Default)]
pub struct Ask {
    save: bool,
    folder_pick: bool,
    multiple: bool,
    folder: Option<String>,
    name: Option<String>,
    title: Option<String>,
    ok_label: Option<String>,
    types: Vec<(String, String)>,
    index: u32,
    refuse_first: bool,
}

impl Ask {
    /// `open`, `save` or `folder`, then options, each after a `|`: `multiple`, `folder=PATH`,
    /// `name=NAME`, `title=TITLE`, `ok=LABEL`, `type=NAME:PATTERNS` (each type in its order),
    /// `index=N` (the type shown first, from 1) and `refuse-first` (the first `OnFileOk` refuses
    /// the choice, as an application that checks it may).
    pub fn parse(argument: &str) -> Result<Self, String> {
        let mut parts = argument.split('|');
        let mut ask = Ask::default();
        match parts.next().map(str::trim) {
            Some("open") => {}
            Some("save") => ask.save = true,
            Some("folder") => ask.folder_pick = true,
            _ => return Err("item-dialog takes open, save or folder first".into()),
        }
        for part in parts {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            match key.trim() {
                "multiple" => ask.multiple = true,
                "refuse-first" => ask.refuse_first = true,
                "folder" => ask.folder = Some(value.to_owned()),
                "name" => ask.name = Some(value.to_owned()),
                "title" => ask.title = Some(value.to_owned()),
                "ok" => ask.ok_label = Some(value.to_owned()),
                "index" => {
                    ask.index = value
                        .parse()
                        .map_err(|_| format!("index takes a number, not {value:?}"))?
                }
                "type" => {
                    let (name, spec) = value
                        .rsplit_once(':')
                        .ok_or_else(|| format!("type takes NAME:PATTERNS, not {value:?}"))?;
                    ask.types.push((name.to_owned(), spec.to_owned()));
                }
                other => return Err(format!("item-dialog has no option {other:?}")),
            }
        }
        Ok(ask)
    }
}

/// The dialog's run: what is asked, whether it shows, and how it ended.
#[derive(Default)]
struct Run {
    pending: Option<Ask>,
    open: bool,
    result: Option<String>,
    refuse_next: bool,
    file_ok_calls: u32,
    file_ok_paths: Vec<String>,
}

thread_local! {
    static RUN: RefCell<Run> = RefCell::new(Run::default());
}

fn with<R>(f: impl FnOnce(&mut Run) -> R) -> R {
    RUN.with(|run| f(&mut run.borrow_mut()))
}

/// Keeps what a test asked for, for [`run`] once the command has been answered; an error while a
/// dialog shows or waits.
pub fn ask(ask: Ask) -> Result<(), String> {
    with(|run| {
        if run.open || run.pending.is_some() {
            return Err("an item dialog is open already".into());
        }
        run.result = None;
        run.pending = Some(ask);
        Ok(())
    })
}

/// `item-dialog-result`'s answer: whether the dialog shows, and how the last one ended.
pub fn state_json() -> String {
    with(|run| {
        format!(
            "{{\"open\":{},\"result\":{}}}",
            run.open || run.pending.is_some(),
            run.result.as_deref().unwrap_or("null")
        )
    })
}

// The events object: a static one, whose counts the run keeps.

#[repr(C)]
struct EventsVtbl {
    base: IUnknownVtbl,
    on_file_ok: unsafe extern "system" fn(This, This) -> HRESULT,
    on_folder_changing: unsafe extern "system" fn(This, This, This) -> HRESULT,
    on_folder_change: unsafe extern "system" fn(This, This) -> HRESULT,
    on_selection_change: unsafe extern "system" fn(This, This) -> HRESULT,
    on_share_violation: unsafe extern "system" fn(This, This, This, *mut i32) -> HRESULT,
    on_type_change: unsafe extern "system" fn(This, This) -> HRESULT,
    on_overwrite: unsafe extern "system" fn(This, This, This, *mut i32) -> HRESULT,
}

#[repr(C)]
struct Events {
    vtbl: *const EventsVtbl,
}

// SAFETY: the object holds a pointer to a static vtable only.
unsafe impl Sync for Events {}

unsafe extern "system" fn events_query_interface(
    this: This,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: COM hands valid pointers.
    unsafe {
        let iid = &*iid;
        let known = [IID_IUNKNOWN, IID_IFILE_DIALOG_EVENTS];
        if known.iter().any(|k| {
            k.data1 == iid.data1
                && k.data2 == iid.data2
                && k.data3 == iid.data3
                && k.data4 == iid.data4
        }) {
            *out = this;
            S_OK
        } else {
            *out = null_mut();
            E_NOINTERFACE
        }
    }
}

unsafe extern "system" fn events_add_ref(_: This) -> u32 {
    2
}

unsafe extern "system" fn events_release(_: This) -> u32 {
    1
}

unsafe extern "system" fn events_on_file_ok(_: This, dialog: This) -> HRESULT {
    // Qt keeps the chosen files here, as GetResults gives them now.
    let paths = results(dialog);
    with(|run| {
        run.file_ok_calls += 1;
        run.file_ok_paths = paths;
        if std::mem::take(&mut run.refuse_next) {
            S_FALSE
        } else {
            S_OK
        }
    })
}

unsafe extern "system" fn events_ok_2(_: This, _: This, _: This) -> HRESULT {
    S_OK
}

unsafe extern "system" fn events_ok_1(_: This, _: This) -> HRESULT {
    S_OK
}

unsafe extern "system" fn events_response(_: This, _: This, _: This, _: *mut i32) -> HRESULT {
    S_OK
}

static EVENTS_VTBL: EventsVtbl = EventsVtbl {
    base: IUnknownVtbl {
        query_interface: events_query_interface,
        add_ref: events_add_ref,
        release: events_release,
    },
    on_file_ok: events_on_file_ok,
    on_folder_changing: events_ok_2,
    on_folder_change: events_ok_1,
    on_selection_change: events_ok_1,
    on_share_violation: events_response,
    on_type_change: events_ok_1,
    on_overwrite: events_response,
};

static EVENTS: Events = Events { vtbl: &EVENTS_VTBL };

/// Opens the dialog asked for, modal to `owner`, and keeps how it ended. Runs on the window
/// thread, whose messages the dialog's loop dispatches meanwhile.
pub fn run(owner: HWND) {
    let Some(ask) = with(|run| {
        let ask = run.pending.take();
        if let Some(ask) = &ask {
            run.open = true;
            run.refuse_next = ask.refuse_first;
            run.file_ok_calls = 0;
            run.file_ok_paths.clear();
        }
        ask
    }) else {
        return;
    };
    let answer = show(owner, &ask);
    with(|run| {
        run.open = false;
        run.result = Some(answer);
    });
}

fn show(owner: HWND, ask: &Ask) -> String {
    // SAFETY: COM calls on this thread, with objects released before the function returns and
    // strings that outlive the calls.
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let class = if ask.save {
            &CLSID_FILE_SAVE_DIALOG
        } else {
            &CLSID_FILE_OPEN_DIALOG
        };
        let mut dialog: This = null_mut();
        let hr = CoCreateInstance(
            class,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IFILE_DIALOG,
            &mut dialog,
        );
        if hr < 0 || dialog.is_null() {
            return format!("{{\"created\":false,\"hr\":\"{:#010x}\"}}", hr as u32);
        }
        let d = vtbl::<IFileDialogVtbl>(dialog);
        let mut options = 0;
        (d.get_options)(dialog, &mut options);
        options |= FOS_FORCEFILESYSTEM;
        if ask.multiple {
            options |= FOS_ALLOWMULTISELECT;
        }
        if ask.folder_pick {
            options |= FOS_PICKFOLDERS;
        }
        (d.set_options)(dialog, options);
        let strings: Vec<(Vec<u16>, Vec<u16>)> = ask
            .types
            .iter()
            .map(|(name, spec)| (wide(name), wide(spec)))
            .collect();
        let specs: Vec<FilterSpec> = strings
            .iter()
            .map(|(name, spec)| FilterSpec {
                name: name.as_ptr(),
                spec: spec.as_ptr(),
            })
            .collect();
        if !specs.is_empty() {
            (d.set_file_types)(dialog, specs.len() as u32, specs.as_ptr());
            if ask.index > 0 {
                (d.set_file_type_index)(dialog, ask.index);
            }
        }
        if let Some(folder) = &ask.folder {
            let path = wide(folder);
            let mut item: This = null_mut();
            if SHCreateItemFromParsingName(path.as_ptr(), null_mut(), &IID_ISHELL_ITEM, &mut item)
                >= 0
            {
                (d.set_folder)(dialog, item);
                release(item);
            }
        }
        if let Some(name) = &ask.name {
            (d.set_file_name)(dialog, wide(name).as_ptr());
        }
        if let Some(title) = &ask.title {
            (d.set_title)(dialog, wide(title).as_ptr());
        }
        if let Some(label) = &ask.ok_label {
            (d.set_ok_button_label)(dialog, wide(label).as_ptr());
        }
        let mut cookie = 0;
        let events = &EVENTS as *const Events as This;
        let advised = (d.advise)(dialog, events, &mut cookie) >= 0;

        let hr = (d.show)(dialog, owner);

        let paths = if hr >= 0 { results(dialog) } else { Vec::new() };
        let mut index = 0;
        (d.get_file_type_index)(dialog, &mut index);
        let mut folder: This = null_mut();
        let folder_path = if (d.get_folder)(dialog, &mut folder) >= 0 && !folder.is_null() {
            let path = item_path(folder);
            release(folder);
            path
        } else {
            None
        };
        if advised {
            (d.unadvise)(dialog, cookie);
        }
        release(dialog);
        let list = |paths: &[String]| {
            format!(
                "[{}]",
                paths.iter().map(|p| quote(p)).collect::<Vec<_>>().join(",")
            )
        };
        let (file_ok_calls, file_ok_paths) =
            with(|run| (run.file_ok_calls, list(&run.file_ok_paths)));
        format!(
            "{{\"created\":true,\"hr\":\"{:#010x}\",\"paths\":{},\"type_index\":{index},\
             \"folder\":{},\"file_ok_calls\":{file_ok_calls},\"file_ok_paths\":{file_ok_paths}}}",
            hr as u32,
            list(&paths),
            folder_path
                .map(|p| quote(&p))
                .unwrap_or_else(|| "null".into()),
        )
    }
}

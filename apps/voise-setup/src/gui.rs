use crate::APP;
use crate::sys::wide;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, LPARAM, S_FALSE, S_OK, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TDE_CONTENT,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_CALLBACK_TIMER, TDF_ENABLE_HYPERLINKS,
    TDF_SHOW_PROGRESS_BAR, TDF_USE_HICON_MAIN, TDF_VERIFICATION_FLAG_CHECKED, TDM_ENABLE_BUTTON,
    TDM_NAVIGATE_PAGE, TDM_SET_ELEMENT_TEXT, TDM_SET_PROGRESS_BAR_POS,
    TDM_SET_PROGRESS_BAR_RANGE, TDN_BUTTON_CLICKED, TDN_HYPERLINK_CLICKED, TDN_TIMER,
    TDN_VERIFICATION_CLICKED, TD_ERROR_ICON, TD_INFORMATION_ICON, TD_WARNING_ICON,
    TaskDialogIndirect,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{LoadIconW, SendMessageW};
use windows::core::{BOOL, HRESULT, PCWSTR};

pub const CANCEL: i32 = 2;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    App,
    Info,
    Warning,
    Error,
}

pub struct Page {
    pub title: &'static str,
    pub icon: Icon,
    pub heading: String,
    pub text: String,
    pub buttons: Vec<(i32, String)>,
    pub checkbox: Option<(String, bool)>,
    pub progress: bool,
    pub links: bool,
}

impl Page {
    pub fn new(icon: Icon, heading: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            title: "Voise Setup",
            icon,
            heading: heading.into(),
            text: text.into(),
            buttons: Vec::new(),
            checkbox: None,
            progress: false,
            links: false,
        }
    }

    pub fn titled(mut self, title: &'static str) -> Self {
        self.title = title;
        self
    }

    pub fn button(mut self, id: i32, label: &str) -> Self {
        self.buttons.push((id, label.to_string()));
        self
    }

    pub fn checkbox(mut self, label: &str, ticked: bool) -> Self {
        self.checkbox = Some((label.to_string(), ticked));
        self
    }

    pub fn progress(mut self) -> Self {
        self.progress = true;
        self
    }

    pub fn links(mut self) -> Self {
        self.links = true;
        self
    }
}

struct Built {
    config: TASKDIALOGCONFIG,
    _strings: Vec<Vec<u16>>,
    _buttons: Vec<TASKDIALOG_BUTTON>,
}

fn build(page: &Page, data: isize) -> Box<Built> {
    let mut strings: Vec<Vec<u16>> = Vec::new();
    let mut keep = |s: &str| {
        let text = wide(s);
        let pointer = PCWSTR(text.as_ptr());
        strings.push(text);
        pointer
    };
    let buttons: Vec<TASKDIALOG_BUTTON> = page
        .buttons
        .iter()
        .map(|(id, label)| TASKDIALOG_BUTTON {
            nButtonID: *id,
            pszButtonText: keep(label),
        })
        .collect();
    let mut config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        ..Default::default()
    };
    let mut flags = TDF_CALLBACK_TIMER;
    if page.buttons.iter().any(|(id, _)| *id == CANCEL) {
        flags |= TDF_ALLOW_DIALOG_CANCELLATION;
    }
    if page.progress {
        flags |= TDF_SHOW_PROGRESS_BAR;
    }
    if page.links {
        flags |= TDF_ENABLE_HYPERLINKS;
    }
    let app_icon = unsafe {
        GetModuleHandleW(PCWSTR::null())
            .ok()
            .and_then(|module| LoadIconW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1))).ok())
    };
    match (page.icon, app_icon) {
        (Icon::App, Some(icon)) => {
            flags |= TDF_USE_HICON_MAIN;
            config.Anonymous1.hMainIcon = icon;
        }
        (Icon::App | Icon::Info, _) => config.Anonymous1.pszMainIcon = TD_INFORMATION_ICON,
        (Icon::Warning, _) => config.Anonymous1.pszMainIcon = TD_WARNING_ICON,
        (Icon::Error, _) => config.Anonymous1.pszMainIcon = TD_ERROR_ICON,
    }
    if let Some((label, ticked)) = &page.checkbox {
        config.pszVerificationText = keep(label);
        if *ticked {
            flags |= TDF_VERIFICATION_FLAG_CHECKED;
        }
    }
    config.dwFlags = flags;
    config.pszWindowTitle = keep(page.title);
    config.pszMainInstruction = keep(&page.heading);
    config.pszContent = keep(&page.text);
    config.cButtons = buttons.len() as u32;
    config.pButtons = buttons.as_ptr();
    config.nDefaultButton = page.buttons.first().map_or(0, |(id, _)| *id);
    config.pfCallback = Some(callback);
    config.lpCallbackData = data;
    Box::new(Built {
        config,
        _strings: strings,
        _buttons: buttons,
    })
}

pub trait Handler {
    fn clicked(&mut self, ui: &Ui, button: i32) -> bool;
    fn checkbox(&mut self, _ticked: bool) {}
    fn link(&mut self, _url: &str) {}
    fn tick(&mut self, _ui: &Ui) {}
}

pub struct Ui<'a> {
    hwnd: HWND,
    #[allow(clippy::vec_box)]
    pages: &'a RefCell<Vec<Box<Built>>>,
    data: isize,
}

impl Ui<'_> {
    fn send(&self, message: i32, wparam: usize, lparam: isize) {
        unsafe {
            let _ = SendMessageW(
                self.hwnd,
                message as u32,
                Some(WPARAM(wparam)),
                Some(LPARAM(lparam)),
            );
        }
    }

    pub fn navigate(&self, page: Page) {
        let built = build(&page, self.data);
        let config: *const TASKDIALOGCONFIG = &built.config;
        self.pages.borrow_mut().push(built);
        self.send(TDM_NAVIGATE_PAGE.0, 0, config as isize);
    }

    pub fn set_text(&self, text: &str) {
        let text = wide(text);
        self.send(
            TDM_SET_ELEMENT_TEXT.0,
            TDE_CONTENT.0 as usize,
            text.as_ptr() as isize,
        );
    }

    pub fn set_progress(&self, thousandths: u32) {
        self.send(TDM_SET_PROGRESS_BAR_RANGE.0, 0, 1000 << 16);
        self.send(
            TDM_SET_PROGRESS_BAR_POS.0,
            thousandths.min(1000) as usize,
            0,
        );
    }

    pub fn enable(&self, button: i32, enabled: bool) {
        self.send(TDM_ENABLE_BUTTON.0, button as usize, enabled as isize);
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

struct Context<'a> {
    handler: RefCell<&'a mut dyn Handler>,
    #[allow(clippy::vec_box)]
    pages: RefCell<Vec<Box<Built>>>,
    busy: Cell<bool>,
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    message: TASKDIALOG_NOTIFICATIONS,
    wparam: WPARAM,
    lparam: LPARAM,
    data: isize,
) -> HRESULT {
    let context = unsafe { &*(data as *const Context) };
    let is_click = message == TDN_BUTTON_CLICKED;
    if context.busy.replace(true) {
        return if is_click { S_FALSE } else { S_OK };
    }
    let ui = Ui {
        hwnd,
        pages: &context.pages,
        data,
    };
    let mut handler = context.handler.borrow_mut();
    let mut close = true;
    if is_click {
        close = handler.clicked(&ui, wparam.0 as i32);
    } else if message == TDN_VERIFICATION_CLICKED {
        handler.checkbox(wparam.0 != 0);
    } else if message == TDN_HYPERLINK_CLICKED {
        let url = unsafe { PCWSTR(lparam.0 as *const u16).to_string().unwrap_or_default() };
        handler.link(&url);
    } else if message == TDN_TIMER {
        handler.tick(&ui);
    }
    drop(handler);
    context.busy.set(false);
    if is_click && !close { S_FALSE } else { S_OK }
}

pub fn run(page: Page, handler: &mut dyn Handler) -> (i32, bool) {
    let context = Context {
        handler: RefCell::new(handler),
        pages: RefCell::new(Vec::new()),
        busy: Cell::new(false),
    };
    let first = build(&page, &context as *const Context as isize);
    let (mut button, mut ticked) = (CANCEL, BOOL(0));
    let shown =
        unsafe { TaskDialogIndirect(&first.config, Some(&mut button), None, Some(&mut ticked)) };
    if shown.is_ok() {
        (button, ticked.as_bool())
    } else {
        (CANCEL, false)
    }
}

pub fn show(page: Page) -> (i32, bool) {
    struct Simple;
    impl Handler for Simple {
        fn clicked(&mut self, _ui: &Ui, _button: i32) -> bool {
            true
        }
    }
    run(page, &mut Simple)
}

pub fn error(title: &'static str, heading: &str, text: &str) {
    show(Page::new(Icon::Error, heading, text).titled(title).button(1, "Close"));
}

pub fn info(title: &'static str, heading: &str, text: &str) {
    show(Page::new(Icon::App, heading, text).titled(title).button(1, "Close"));
}

pub fn retry(title: &'static str, heading: &str, text: &str) -> bool {
    show(
        Page::new(Icon::Warning, heading, text)
            .titled(title)
            .button(1, "Retry")
            .button(CANCEL, "Cancel"),
    )
    .0 == 1
}

pub fn pick_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog
            .SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        let title = wide(format!("Where should {APP} be installed?"));
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        if let Some(existing) = start.ancestors().find(|p| p.is_dir()) {
            let existing_w = wide(existing);
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                PCWSTR(existing_w.as_ptr()),
                None,
            ) {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.Show(Some(owner)).ok()?;
        let name = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const c_void));
        path.map(PathBuf::from)
    }
}

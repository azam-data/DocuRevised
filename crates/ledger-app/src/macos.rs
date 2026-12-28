//! macOS only (P16-S3): the native menu bar, and documents opened from Finder,
//! which arrive as Apple events and not as arguments.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSString};

use crate::app::{Action, LedgerApp};

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CHOSEN: Mutex<Vec<Action>> = Mutex::new(Vec::new());
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

/// Four-character codes of the Apple event "open documents".
const CORE_EVENT: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[name = "LedgerOpenHandler"]
    struct Handler;

    impl Handler {
        // AppKit sets its own handler while launching, so ours goes in here.
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _note: &NSNotification) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            // SAFETY: the selector is defined below with these two arguments.
            unsafe {
                let _: () = msg_send![
                    &manager,
                    setEventHandler: self,
                    andSelector: sel!(openDocuments:withReplyEvent:),
                    forEventClass: CORE_EVENT,
                    andEventID: OPEN_DOCUMENTS
                ];
            }
        }

        #[unsafe(method(openDocuments:withReplyEvent:))]
        fn open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            // SAFETY: plain getters on the event AppKit hands us.
            unsafe {
                let list: Option<Retained<NSAppleEventDescriptor>> = msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT];
                let Some(list) = list else { return };
                for i in 1..=list.numberOfItems() {
                    let url = list.descriptorAtIndex(i).and_then(|d| d.fileURLValue());
                    if let Some(path) = url.and_then(|u| u.path()) {
                        crate::crash::step(&format!("open document event: {path}"));
                        OPENED.lock().unwrap_or_else(|e| e.into_inner()).push(PathBuf::from(path.to_string()));
                    }
                }
            }
            if let Some(ctx) = CONTEXT.get() {
                ctx.request_repaint();
            }
        }
    }
);

/// Call before the window is opened.
pub fn watch_open_events() {
    let handler: Retained<Handler> = unsafe { msg_send![Handler::alloc(), init] };
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the selector takes one notification, and the handler is never freed.
    unsafe {
        let _: () = msg_send![
            &center,
            addObserver: &*handler,
            selector: sel!(willFinishLaunching:),
            name: &*NSString::from_str("NSApplicationWillFinishLaunchingNotification"),
            object: None::<&NSObject>
        ];
    }
    std::mem::forget(handler);
}

/// The menu bar, replacing winit's default one. Call once the app has launched.
pub fn install_menu(ctx: &egui::Context) {
    let _ = CONTEXT.set(ctx.clone());
    let command = |key| Some(Accelerator::new(Modifiers::META, key));
    let item = |action: Action, label: &str, key: Option<Accelerator>| {
        MenuItem::with_id(format!("{action:?}"), label, true, key)
    };
    let ours = [
        (Action::Quit, "Quit Ledger", command(Code::KeyQ)),
        (Action::New, "New", command(Code::KeyN)),
        (Action::Open, "Open…", command(Code::KeyO)),
        (Action::Save, "Save", command(Code::KeyS)),
        (Action::SaveAs, "Save As…", Some(Accelerator::new(Modifiers::META | Modifiers::SHIFT, Code::KeyS))),
        (Action::ExportPdf, "Export PDF…", None),
        // No keys here: a text box handles its own undo.
        (Action::Undo, "Undo", None),
        (Action::Redo, "Redo", None),
        (Action::ZoomIn, "Zoom In", None),
        (Action::ZoomOut, "Zoom Out", None),
        (Action::ZoomReset, "Actual Size", None),
    ];
    let items: Vec<(Action, MenuItem)> = ours.into_iter().map(|(a, l, k)| (a, item(a, l, k))).collect();
    let by = |a: Action| &items.iter().find(|(x, _)| *x == a).expect("listed above").1;
    let sep = PredefinedMenuItem::separator;
    let build = || -> muda::Result<Menu> {
        let app = Submenu::new("Ledger", true);
        app.append_items(&[
            &PredefinedMenuItem::about(None, None),
            &sep(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &sep(),
            by(Action::Quit),
        ])?;
        let file = Submenu::new("File", true);
        file.append_items(&[by(Action::New), by(Action::Open), &sep(), by(Action::Save), by(Action::SaveAs), by(Action::ExportPdf)])?;
        let edit = Submenu::new("Edit", true);
        edit.append_items(&[by(Action::Undo), by(Action::Redo)])?;
        let view = Submenu::new("View", true);
        view.append_items(&[by(Action::ZoomIn), by(Action::ZoomOut), by(Action::ZoomReset)])?;
        let window = Submenu::new("Window", true);
        window.append_items(&[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::maximize(None)])?;
        Menu::with_items(&[&app, &file, &edit, &view, &window])
    };
    let Ok(menu) = build() else { return };
    menu.init_for_nsapp();
    let actions: Vec<(String, Action)> = items.iter().map(|(a, _)| (format!("{a:?}"), *a)).collect();
    let ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if let Some((_, a)) = actions.iter().find(|(id, _)| *id == e.id.0) {
            CHOSEN.lock().unwrap_or_else(|p| p.into_inner()).push(*a);
            ctx.request_repaint();
        }
    })));
    // The menu lives as long as the app.
    std::mem::forget(menu);
    std::mem::forget(items);
}

/// Hand what arrived since the last frame to the app.
pub fn deliver(app: &mut LedgerApp, ctx: &egui::Context) {
    for path in std::mem::take(&mut *OPENED.lock().unwrap_or_else(|e| e.into_inner())) {
        app.open_file_later(path);
    }
    for action in std::mem::take(&mut *CHOSEN.lock().unwrap_or_else(|e| e.into_inner())) {
        app.menu_action(ctx, action);
    }
}

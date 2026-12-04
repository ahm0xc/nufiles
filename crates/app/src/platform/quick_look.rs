//! Finder's own Quick Look panel (`QLPreviewPanel`), which previews images,
//! video, audio, PDFs, text and anything else a Quick Look extension covers.
//!
//! The panel looks for a controller up the responder chain, so the app object
//! is taught to answer for it. Arrow keys and Space pressed while the panel is
//! key come back as [`PreviewEvent`]s, so the file list keeps driving it.

use std::cell::RefCell;
use std::ffi::c_char;
use std::path::Path;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEvent, NSEventType};
use objc2_foundation::{NSInteger, NSURL};

/// Something the user did in the panel that the file list has to follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewEvent {
    Up,
    Down,
    /// The panel closed itself (Escape, its close button, or Space).
    Closed,
}

// Linking the framework is what registers `QLPreviewPanel` with the runtime.
#[link(name = "QuickLookUI", kind = "framework")]
unsafe extern "C" {}

struct ControllerIvars {
    url: RefCell<Option<Retained<NSURL>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NuFilesPreviewController"]
    #[ivars = ControllerIvars]
    struct PreviewController;

    impl PreviewController {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn number_of_items(&self, _panel: &AnyObject) -> NSInteger {
            NSInteger::from(self.ivars().url.borrow().is_some())
        }

        #[unsafe(method(previewPanel:previewItemAtIndex:))]
        fn item_at(&self, _panel: &AnyObject, _index: NSInteger) -> *mut NSURL {
            // Autoreleased by convention: the panel retains what it keeps.
            match self.ivars().url.borrow().as_ref() {
                Some(url) => Retained::autorelease_return(url.clone()),
                None => std::ptr::null_mut(),
            }
        }

        #[unsafe(method(previewPanel:handleEvent:))]
        fn handle_event(&self, _panel: &AnyObject, event: &NSEvent) -> Bool {
            if event.r#type() != NSEventType::KeyDown {
                return Bool::NO;
            }

            let flags = event.modifierFlags().0;
            // Command, Option and Control combinations belong to the panel.
            if flags & ((1 << 20) | (1 << 19) | (1 << 18)) != 0 {
                return Bool::NO;
            }

            match event.keyCode() {
                126 => send(PreviewEvent::Up),
                125 => send(PreviewEvent::Down),
                // Space closes, as it does in Finder.
                49 => close(),
                _ => return Bool::NO,
            }

            Bool::YES
        }
    }
);

impl PreviewController {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(ControllerIvars {
            url: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }
}

struct State {
    controller: Retained<PreviewController>,
    events: UnboundedSender<PreviewEvent>,
    /// Whether the panel is ours right now, between begin and end control.
    controlling: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn send(event: PreviewEvent) {
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            let _ = state.events.unbounded_send(event);
        }
    });
}

fn panel_class() -> Option<&'static AnyClass> {
    AnyClass::get(c"QLPreviewPanel")
}

fn shared_panel() -> Option<Retained<AnyObject>> {
    let class = panel_class()?;
    unsafe { msg_send![class, sharedPreviewPanel] }
}

extern "C-unwind" fn accepts_control(_this: &AnyObject, _cmd: Sel, _panel: *mut AnyObject) -> Bool {
    Bool::from(STATE.with_borrow(|state| state.is_some()))
}

extern "C-unwind" fn begin_control(_this: &AnyObject, _cmd: Sel, panel: *mut AnyObject) {
    STATE.with_borrow_mut(|state| {
        let Some(state) = state else { return };
        let Some(panel) = (unsafe { panel.as_ref() }) else {
            return;
        };

        state.controlling = true;
        let controller: &AnyObject = &state.controller;
        unsafe {
            let _: () = msg_send![panel, setDataSource: controller];
            let _: () = msg_send![panel, setDelegate: controller];
        }
    });
}

extern "C-unwind" fn end_control(_this: &AnyObject, _cmd: Sel, panel: *mut AnyObject) {
    let was_controlling = STATE.with_borrow_mut(|state| {
        let Some(state) = state else { return false };
        std::mem::replace(&mut state.controlling, false)
    });

    if let Some(panel) = unsafe { panel.as_ref() } {
        let none: *const AnyObject = std::ptr::null();
        unsafe {
            let _: () = msg_send![panel, setDataSource: none];
            let _: () = msg_send![panel, setDelegate: none];
        }
    }

    if was_controlling {
        send(PreviewEvent::Closed);
    }
}

/// Teaches the app object to control the panel and returns the stream of
/// panel events. Call once, after GPUI has created `NSApp`.
pub fn install() -> Option<UnboundedReceiver<PreviewEvent>> {
    let mtm = MainThreadMarker::new()?;

    panel_class()?;

    let _ = NSApplication::sharedApplication(mtm);
    // On NSApplication itself: the app object's own class can be a KVO
    // subclass created later, which would not see methods added to it now.
    let class: &AnyClass = AnyClass::get(c"NSApplication")?;
    let class_ptr = class as *const AnyClass as *mut AnyClass;

    unsafe {
        type Accepts = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> Bool;
        type Control = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject);

        let accepts: Accepts = accepts_control;
        let begin: Control = begin_control;
        let end: Control = end_control;

        add_method(
            class_ptr,
            sel!(acceptsPreviewPanelControl:),
            accepts as *const (),
            c"c@:@",
        );
        add_method(
            class_ptr,
            sel!(beginPreviewPanelControl:),
            begin as *const (),
            c"v@:@",
        );
        add_method(
            class_ptr,
            sel!(endPreviewPanelControl:),
            end as *const (),
            c"v@:@",
        );
    }

    let (events, receiver) = unbounded();
    STATE.with_borrow_mut(|state| {
        *state = Some(State {
            controller: PreviewController::new(),
            events,
            controlling: false,
        });
    });

    Some(receiver)
}

unsafe fn add_method(class: *mut AnyClass, name: Sel, imp: *const (), types: &std::ffi::CStr) {
    unsafe {
        let imp = std::mem::transmute::<*const (), unsafe extern "C-unwind" fn()>(imp);
        objc2::ffi::class_addMethod(class, name, imp, types.as_ptr() as *const c_char);
    }
}

fn set_item(path: &Path) {
    let url = NSURL::from_file_path(path);
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            *state.controller.ivars().url.borrow_mut() = url;
        }
    });
}

/// Whether the panel is up and showing our items.
pub fn is_open() -> bool {
    let controlling =
        STATE.with_borrow(|state| state.as_ref().is_some_and(|state| state.controlling));
    controlling
        && shared_panel().is_some_and(|panel| unsafe {
            let visible: Bool = msg_send![&panel, isVisible];
            visible.as_bool()
        })
}

/// Opens the panel on `path`, or moves an open panel to it.
pub fn show(path: &Path) {
    set_item(path);

    let Some(panel) = shared_panel() else { return };

    unsafe {
        if is_open() {
            let _: () = msg_send![&panel, reloadData];
        } else {
            let none: *const AnyObject = std::ptr::null();
            let _: () = msg_send![&panel, updateController];
            let _: () = msg_send![&panel, makeKeyAndOrderFront: none];
            let _: () = msg_send![&panel, reloadData];
        }
    }
}

/// Points an open panel at `path` without bringing it forward.
pub fn update(path: &Path) {
    if !is_open() {
        return;
    }

    set_item(path);
    if let Some(panel) = shared_panel() {
        unsafe {
            let _: () = msg_send![&panel, reloadData];
        }
    }
}

pub fn close() {
    if let Some(panel) = shared_panel() {
        unsafe {
            let visible: Bool = msg_send![&panel, isVisible];
            if visible.as_bool() {
                let none: *const AnyObject = std::ptr::null();
                let _: () = msg_send![&panel, orderOut: none];
            }
        }
    }
}

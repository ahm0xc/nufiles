//! Dragging files out of the window as real files, so Finder, Mail, a chat
//! client or any other app gets them exactly as if they came from Finder.

use std::cell::RefCell;
use std::path::PathBuf;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{AnyThread, MainThreadMarker, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSEvent, NSView};
use objc2_foundation::{NSArray, NSInteger, NSPoint, NSRect, NSSize, NSString, NSURL};

/// `NSDragOperationCopy`: a drop copies, it never moves the user's files away.
const DRAG_OPERATION_COPY: usize = 1;

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NuFilesDragSource"]
    struct DragSource;

    impl DragSource {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operation_mask(&self, _session: &AnyObject, _context: NSInteger) -> usize {
            DRAG_OPERATION_COPY
        }
    }
);

impl DragSource {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    // The session does not own its source, so it lives here for the app's life.
    static SOURCE: RefCell<Option<Retained<DragSource>>> = const { RefCell::new(None) };
}

const ICON_EDGE: f64 = 48.0;

/// Starts a native drag of `paths` from the mouse event AppKit is handling
/// right now. Call it from a mouse-move handler while the button is down.
pub fn start(window: &gpui::Window, paths: &[PathBuf]) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(view_ptr) = super::ns_view_ptr(window) else {
        return false;
    };
    if paths.is_empty() {
        return false;
    }

    // SAFETY: the pointer is the live content view of `window`.
    let view: &NSView = unsafe { &*(view_ptr as *const NSView) };
    let app = NSApplication::sharedApplication(mtm);
    let Some(event) = app.currentEvent() else {
        return false;
    };

    let source =
        SOURCE.with_borrow_mut(|source| source.get_or_insert_with(DragSource::new).clone());
    let location = view.convertPoint_fromView(event_location(&event), None);
    let workspace_class = AnyClass::get(c"NSWorkspace");

    let mut items = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let Some(url) = NSURL::from_file_path(path) else {
            continue;
        };

        unsafe {
            let item_class = AnyClass::get(c"NSDraggingItem").expect("AppKit is linked");
            let item: Allocated<AnyObject> = msg_send![item_class, alloc];
            let item: Retained<AnyObject> = msg_send![item, initWithPasteboardWriter: &*url];

            let offset = index as f64 * 4.0;
            let frame = NSRect::new(
                NSPoint::new(
                    location.x - ICON_EDGE / 2.0 + offset,
                    location.y - ICON_EDGE / 2.0 - offset,
                ),
                NSSize::new(ICON_EDGE, ICON_EDGE),
            );
            let icon: Option<Retained<AnyObject>> = workspace_class.and_then(|class| {
                let workspace: Retained<AnyObject> = msg_send![class, sharedWorkspace];
                let path = NSString::from_str(&path.to_string_lossy());
                msg_send![&workspace, iconForFile: &*path]
            });
            let contents: *const AnyObject = icon.as_deref().map_or(std::ptr::null(), |icon| icon);
            let _: () = msg_send![&item, setDraggingFrame: frame, contents: contents];
            items.push(item);
        }
    }

    if items.is_empty() {
        return false;
    }

    let items = NSArray::from_retained_slice(&items);
    unsafe {
        let _: Retained<AnyObject> = msg_send![
            view,
            beginDraggingSessionWithItems: &*items,
            event: &*event,
            source: &*source
        ];
    }

    true
}

fn event_location(event: &NSEvent) -> NSPoint {
    event.locationInWindow()
}

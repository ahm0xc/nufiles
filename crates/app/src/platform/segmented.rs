//! Real `NSSegmentedControl`s laid over a GPUI window, so a picker looks and
//! feels like the system's own (Liquid Glass on macOS 26 and later).
//!
//! GPUI draws everything into one Metal layer, so a native control cannot be
//! one of its elements. Instead the controls live in a transparent host view
//! stacked above GPUI's view. GPUI lays out an empty box of the control's size
//! and, every frame, tells the control where that box landed; the host is
//! clipped to the scrolling area the box sits in, so controls scroll with the
//! page and hide under its edges like everything else.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{Bounds, Pixels, Size, px, size};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, Sel};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel,
};
use objc2_app_kit::{NSEvent, NSView};
use objc2_foundation::{NSInteger, NSPoint, NSRect, NSSize, NSString};

/// `NSSegmentSwitchTrackingSelectOne`.
const TRACKING_SELECT_ONE: usize = 0;
/// `NSWindowAbove`.
const ABOVE: NSInteger = 1;

struct HostIvars {
    /// GPUI's view, which scroll events over a control are handed back to.
    gpui_view: Cell<*mut AnyObject>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NuFilesNativeControlHost"]
    #[ivars = HostIvars]
    struct HostView;

    impl HostView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> Bool {
            Bool::YES
        }

        /// Clicks between controls fall through to GPUI.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: point] };
            if std::ptr::eq(hit, (self as *const Self).cast()) {
                std::ptr::null_mut()
            } else {
                hit
            }
        }

        /// A control passes scrolling up the responder chain, which ends here
        /// instead of at GPUI's view, so hand it over.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let view = self.ivars().gpui_view.get();
            if !view.is_null() {
                let _: () = unsafe { msg_send![view, scrollWheel: event] };
            }
        }
    }
);

type OnChange = Box<dyn Fn(NSInteger, NSInteger)>;

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NuFilesSegmentTarget"]
    #[ivars = OnChange]
    struct SegmentTarget;

    impl SegmentTarget {
        #[unsafe(method(segmentChanged:))]
        fn segment_changed(&self, sender: &AnyObject) {
            let tag: NSInteger = unsafe { msg_send![sender, tag] };
            let segment: NSInteger = unsafe { msg_send![sender, selectedSegment] };
            (self.ivars())(tag, segment);
        }
    }
);

struct Control<K> {
    key: K,
    /// Clips the control to the GPUI box it sits in, like a card or the
    /// scrolling page.
    clip: Retained<HostView>,
    view: Retained<AnyObject>,
    labels: Vec<String>,
}

/// Where one control goes; GPUI calls [`Placement::place`] while painting.
#[derive(Clone)]
pub struct Placement {
    clip: Retained<HostView>,
    view: Retained<AnyObject>,
    pub size: Size<Pixels>,
}

impl Placement {
    /// Moves the control onto `bounds`, showing only the part inside `mask`
    /// (GPUI's content mask there), both in window coordinates.
    pub fn place(&self, bounds: Bounds<Pixels>, mask: Bounds<Pixels>) {
        let visible = bounds.intersect(&mask);
        let hidden = visible.size.width <= px(0.) || visible.size.height <= px(0.);
        unsafe {
            let _: () = msg_send![&*self.clip, setHidden: Bool::new(hidden)];
            if hidden {
                return;
            }
            set_frame(
                &self.clip,
                rect(visible.origin.x, visible.origin.y, visible.size),
            );
            set_frame(
                &self.view,
                rect(
                    bounds.origin.x - visible.origin.x,
                    bounds.origin.y - visible.origin.y,
                    bounds.size,
                ),
            );
        }
    }
}

fn rect(x: Pixels, y: Pixels, size: Size<Pixels>) -> NSRect {
    let f = |value: Pixels| f64::from(f32::from(value));
    NSRect::new(
        NSPoint::new(f(x), f(y)),
        NSSize::new(f(size.width), f(size.height)),
    )
}

unsafe fn set_frame(view: &AnyObject, frame: NSRect) {
    let current: NSRect = unsafe { msg_send![view, frame] };
    if current != frame {
        let _: () = unsafe { msg_send![view, setFrame: frame] };
    }
}

/// The native segmented controls of one window, keyed by `K`.
pub struct NativeSegments<K> {
    host: Retained<HostView>,
    target: Retained<SegmentTarget>,
    /// Each control's tag is its key's index here.
    keys: Rc<RefCell<Vec<K>>>,
    controls: Vec<Control<K>>,
    dark: Option<bool>,
    mtm: MainThreadMarker,
}

impl<K: Copy + PartialEq + 'static> NativeSegments<K> {
    /// Adds the host view to `window`. `on_change(key, segment)` runs when
    /// the user picks a segment with the mouse.
    pub fn new(window: &gpui::Window, on_change: impl Fn(K, usize) + 'static) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let gpui_view = super::ns_view_ptr(window)? as *mut AnyObject;

        let keys: Rc<RefCell<Vec<K>>> = Rc::default();
        let lookup = keys.clone();
        let target = SegmentTarget::alloc().set_ivars(Box::new(move |tag, segment| {
            let key = usize::try_from(tag)
                .ok()
                .and_then(|tag| lookup.borrow().get(tag).copied());
            if let (Some(key), Ok(segment)) = (key, usize::try_from(segment)) {
                on_change(key, segment);
            }
        }) as OnChange);
        let target: Retained<SegmentTarget> = unsafe { msg_send![super(target), init] };

        // The host covers the whole window; being flipped, its coordinates
        // are GPUI's.
        let host = host_view(mtm, gpui_view);
        unsafe {
            let parent: *mut AnyObject = msg_send![gpui_view, superview];
            if parent.is_null() {
                return None;
            }
            let parent_bounds: NSRect = msg_send![parent, bounds];
            let _: () = msg_send![&*host, setFrame: parent_bounds];
            // NSViewWidthSizable | NSViewHeightSizable.
            let _: () = msg_send![&*host, setAutoresizingMask: 2usize | 16usize];
            let _: () = msg_send![
                parent,
                addSubview: &*host,
                positioned: ABOVE,
                relativeTo: gpui_view
            ];
        }

        Some(Self {
            host,
            target,
            keys,
            controls: Vec::new(),
            dark: None,
            mtm,
        })
    }

    /// Draws the controls in the light or dark system look.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark == Some(dark) {
            return;
        }
        self.dark = Some(dark);
        let name = NSString::from_str(if dark {
            "NSAppearanceNameDarkAqua"
        } else {
            "NSAppearanceNameAqua"
        });
        unsafe {
            let appearance: *mut AnyObject =
                msg_send![class!(NSAppearance), appearanceNamed: &*name];
            let _: () = msg_send![&*self.host, setAppearance: appearance];
        }
    }

    /// Keeps exactly the controls in `wanted` (key, labels, picked segment),
    /// creating and removing as needed, and returns where each one goes.
    pub fn sync(&mut self, wanted: &[(K, Vec<&str>, usize)]) -> Vec<(K, Placement)> {
        self.controls.retain(|control| {
            let keep = wanted
                .iter()
                .any(|(key, labels, _)| *key == control.key && *labels == control.labels);
            if !keep {
                let _: () = unsafe { msg_send![&*control.clip, removeFromSuperview] };
            }
            keep
        });

        wanted
            .iter()
            .map(|(key, labels, picked)| {
                let index = match self.controls.iter().position(|c| c.key == *key) {
                    Some(index) => index,
                    None => {
                        let (clip, view) = self.make_control(*key, labels);
                        self.controls.push(Control {
                            key: *key,
                            clip,
                            view,
                            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
                        });
                        self.controls.len() - 1
                    }
                };
                let clip = self.controls[index].clip.clone();
                let view = self.controls[index].view.clone();
                let frame: NSRect = unsafe {
                    let _: () = msg_send![&*view, setSelectedSegment: *picked as NSInteger];
                    msg_send![&*view, frame]
                };
                let placement = Placement {
                    clip,
                    view,
                    size: size(px(frame.size.width as f32), px(frame.size.height as f32)),
                };
                (*key, placement)
            })
            .collect()
    }

    fn make_control(&self, key: K, labels: &[&str]) -> (Retained<HostView>, Retained<AnyObject>) {
        let tag = {
            let mut keys = self.keys.borrow_mut();
            match keys.iter().position(|k| *k == key) {
                Some(tag) => tag,
                None => {
                    keys.push(key);
                    keys.len() - 1
                }
            }
        };
        let action: Sel = sel!(segmentChanged:);
        unsafe {
            let view: Retained<AnyObject> = msg_send![class!(NSSegmentedControl), new];
            let _: () = msg_send![&*view, setSegmentCount: labels.len() as NSInteger];
            for (index, label) in labels.iter().enumerate() {
                let label = NSString::from_str(label);
                let _: () = msg_send![&*view, setLabel: &*label, forSegment: index as NSInteger];
            }
            let _: () = msg_send![&*view, setTrackingMode: TRACKING_SELECT_ONE];
            let _: () = msg_send![&*view, setTag: tag as NSInteger];
            let _: () = msg_send![&*view, setTarget: &*self.target];
            let _: () = msg_send![&*view, setAction: action];
            // Keys stay with GPUI's view, which drives the whole window.
            let _: () = msg_send![&*view, setRefusesFirstResponder: Bool::YES];
            let _: () = msg_send![&*view, sizeToFit];
            let gpui_view = self.host.ivars().gpui_view.get();
            let clip = host_view(self.mtm, gpui_view);
            let _: () = msg_send![&*clip, setHidden: Bool::YES];
            let _: () = msg_send![&*clip, addSubview: &*view];
            let _: () = msg_send![&*self.host, addSubview: &*clip];
            (clip, view)
        }
    }
}

/// A transparent, flipped, clipping view that lets clicks between its
/// controls through to GPUI.
fn host_view(mtm: MainThreadMarker, gpui_view: *mut AnyObject) -> Retained<HostView> {
    let view = HostView::alloc(mtm).set_ivars(HostIvars {
        gpui_view: Cell::new(gpui_view),
    });
    let view: Retained<HostView> = unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
    let _: () = unsafe { msg_send![&*view, setClipsToBounds: Bool::YES] };
    view
}

impl<K> Drop for NativeSegments<K> {
    fn drop(&mut self) {
        let _: () = unsafe { msg_send![&*self.host, removeFromSuperview] };
    }
}

//! Thumbnails from `QLThumbnailGenerator`, the same source Finder (and
//! Electron's `nativeImage.createThumbnailFromPath`) uses. The generator runs
//! off the main thread and hands back PNG bytes for GPUI to decode.

use std::path::Path;

use block2::RcBlock;
use futures::channel::oneshot;
use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSData, NSDictionary, NSURL};

#[link(name = "QuickLookThumbnailing", kind = "framework")]
unsafe extern "C" {}

/// `QLThumbnailGenerationRequestRepresentationTypes`.
const REPRESENTATION_ICON: usize = 1 << 0;
const REPRESENTATION_THUMBNAIL: usize = 1 << 2;
/// `NSBitmapImageFileTypePNG`.
const PNG_FILE_TYPE: usize = 4;

/// Requests a thumbnail at `edge` points (rendered at 2x). App bundles get
/// their icon; everything else only gets a real thumbnail, so a file Quick Look
/// cannot draw falls back to the app's own file-type icon.
pub fn request(path: &Path, edge: f64, icon_allowed: bool) -> oneshot::Receiver<Option<Vec<u8>>> {
    let (sender, receiver) = oneshot::channel();
    let sender = std::sync::Mutex::new(Some(sender));
    let finish = move |png: Option<Vec<u8>>| {
        if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
            let _ = sender.send(png);
        }
    };

    let Some(url) = NSURL::from_file_path(path) else {
        finish(None);
        return receiver;
    };
    let (Some(request_class), Some(generator_class)) = (
        AnyClass::get(c"QLThumbnailGenerationRequest"),
        AnyClass::get(c"QLThumbnailGenerator"),
    ) else {
        finish(None);
        return receiver;
    };

    let types = if icon_allowed {
        REPRESENTATION_ICON | REPRESENTATION_THUMBNAIL
    } else {
        REPRESENTATION_THUMBNAIL
    };

    unsafe {
        let request: Allocated<AnyObject> = msg_send![request_class, alloc];
        let request: Retained<AnyObject> = msg_send![
            request,
            initWithFileAtURL: &*url,
            size: CGSize::new(edge, edge),
            scale: 2.0f64,
            representationTypes: types
        ];
        let generator: Retained<AnyObject> = msg_send![generator_class, sharedGenerator];

        // Called once, on a queue of the generator's choosing.
        let block = RcBlock::new(
            move |representation: *mut AnyObject, _error: *mut AnyObject| {
                finish(
                    representation
                        .as_ref()
                        .and_then(|thumbnail| png_of(thumbnail)),
                );
            },
        );

        let _: () = msg_send![
            &generator,
            generateBestRepresentationForRequest: &*request,
            completionHandler: &*block
        ];
    }

    receiver
}

/// Encodes a `QLThumbnailRepresentation`'s image as PNG.
unsafe fn png_of(representation: &AnyObject) -> Option<Vec<u8>> {
    unsafe {
        let image: Option<Retained<AnyObject>> = msg_send![representation, NSImage];
        let image = image?;
        let tiff: Option<Retained<NSData>> = msg_send![&image, TIFFRepresentation];
        let tiff = tiff?;

        let rep_class = AnyClass::get(c"NSBitmapImageRep")?;
        let rep: Allocated<AnyObject> = msg_send![rep_class, alloc];
        let rep: Option<Retained<AnyObject>> = msg_send![rep, initWithData: &*tiff];
        let rep = rep?;

        let properties = NSDictionary::<AnyObject, AnyObject>::new();
        let png: Option<Retained<NSData>> = msg_send![
            &rep,
            representationUsingType: PNG_FILE_TYPE,
            properties: &*properties
        ];

        png.map(|data| data.to_vec())
    }
}

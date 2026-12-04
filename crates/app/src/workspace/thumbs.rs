//! Row thumbnails, fetched lazily for the rows the list actually draws, a
//! few at a time, and kept in memory for the life of the window.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Context, Image, ImageFormat};
use nufiles_core::FileEntry;

use super::Workspace;

const CONCURRENCY: usize = 3;
/// Rows are 28px tall; thumbnails are generated at 2x.
pub const EDGE: f64 = 28.0;
const MEMORY_LIMIT: usize = 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    modified_ms: i64,
    size_bytes: Option<u64>,
}

enum Slot {
    Queued,
    Loading,
    Ready(Option<Arc<Image>>),
}

#[derive(Default)]
pub struct Thumbnails {
    slots: HashMap<Key, Slot>,
    queue: VecDeque<(Key, bool)>,
    running: usize,
    order: VecDeque<Key>,
}

impl Thumbnails {
    fn key(entry: &FileEntry) -> Key {
        Key {
            path: entry.path.clone(),
            modified_ms: entry.modified_ms,
            size_bytes: entry.size_bytes,
        }
    }

    /// The thumbnail for `entry` if it is ready, queueing it otherwise.
    /// Returns whether a new request was queued.
    fn lookup(&mut self, entry: &FileEntry) -> (Option<Arc<Image>>, bool) {
        let key = Self::key(entry);
        match self.slots.get(&key) {
            Some(Slot::Ready(image)) => (image.clone(), false),
            Some(_) => (None, false),
            None => {
                self.slots.insert(key.clone(), Slot::Queued);
                self.queue.push_back((key, entry.is_app_bundle()));
                (None, true)
            }
        }
    }

    fn finish(&mut self, key: Key, image: Option<Arc<Image>>) {
        self.running = self.running.saturating_sub(1);
        self.slots.insert(key.clone(), Slot::Ready(image));
        self.order.push_back(key);

        while self.order.len() > MEMORY_LIMIT {
            if let Some(oldest) = self.order.pop_front() {
                self.slots.remove(&oldest);
            }
        }
    }

    /// Forgets queued requests for rows that scrolled away before their turn.
    pub fn clear_queue(&mut self) {
        for (key, _) in self.queue.drain(..) {
            self.slots.remove(&key);
        }
    }
}

impl Workspace {
    pub(super) fn thumbnail(
        &mut self,
        entry: &FileEntry,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Image>> {
        if !crate::settings::get(cx).thumbnails || !nufiles_core::wants_thumbnail(entry) {
            return None;
        }

        let (image, queued) = self.thumbnails.lookup(entry);
        if queued {
            self.pump_thumbnails(cx);
        }
        image
    }

    fn pump_thumbnails(&mut self, cx: &mut Context<Self>) {
        while self.thumbnails.running < CONCURRENCY {
            let Some((key, icon_allowed)) = self.thumbnails.queue.pop_front() else {
                return;
            };

            self.thumbnails.running += 1;
            self.thumbnails.slots.insert(key.clone(), Slot::Loading);
            let receiver = crate::platform::thumbnails::request(&key.path, EDGE, icon_allowed);

            cx.spawn(async move |this, cx| {
                let png = receiver.await.ok().flatten();
                let image = png.map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                let _ = this.update(cx, |this, cx| {
                    this.thumbnails.finish(key, image);
                    this.pump_thumbnails(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}

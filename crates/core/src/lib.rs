//! The non-UI logic of NuFiles: listing, sorting, file operations with undo,
//! search, path completion, the file browser state machine and the small
//! helpers the list and palette are drawn from.
//!
//! Everything here is plain blocking Rust. Filesystem calls block, so the UI
//! runs them on a background thread; pure functions are cheap enough to call
//! while rendering.

mod browser;
mod columns;
mod commands;
mod entry;
mod favorites;
mod format;
mod history;
mod icons;
mod listing;
mod locations;
mod media;
mod ops;
mod path_completion;
mod search;
mod search_view;
mod settings;
mod sorting;
mod store;
mod terminal;
mod text;
mod type_ahead;
mod undo;
mod update;
mod watcher;

pub use browser::{
    BrowserAction, BrowserState, PARENT_ROW, Selection, parent_path, parent_row_path,
    reconcile_selection, selection_after_removal, shows_parent_row,
};
pub use columns::{ColumnKey, Columns};
pub use commands::{
    BACKGROUND_COMMAND_GROUPS, CommandDefinition, ENTRY_COMMAND_GROUPS, FAVORITE_COMMAND_GROUPS,
    FavoriteCommandId, FileCommandId, SIDEBAR_COMMAND_GROUPS, is_file_command_disabled,
};
pub use entry::{EntryKind, FileEntry, entry_from_path, is_app_bundle_name, is_hidden_name};
pub use favorites::{Favorite, FavoriteKind, default_favorites, move_favorite};
pub use format::{display_path, format_date, format_date_in, format_size, rename_selection_end};
pub use history::NavigationHistory;
pub use icons::{FILE_ICON_IDS, file_icon_id};
pub use listing::{DirectoryListing, ListFailure, ListFailureCode, list_directory};
pub use locations::{
    LocationEntry, LocationKind, VOLUMES_PATH, VolumeEntry, read_locations, volume_locations,
};
pub use media::{
    PreviewKind, is_audio_name, is_document_name, is_image_name, is_pdf_name, is_text_name,
    is_video_name, preview_kind_of, wants_thumbnail,
};
pub use ops::{ClipboardMode, FileOps, TrashItem};
pub use path_completion::{
    CompletionInput, PathCompletion, PathCompletionResult, PathTarget, complete_path, expand_path,
    resolve_path_target, split_completion_input,
};
pub use search::{
    SEARCH_DEFAULT_BUDGET, SEARCH_DEFAULT_LIMIT, SearchHit, SearchRequest, SearchSummary,
    score_name, search_tree,
};
pub use search_view::{
    SearchBatch, SearchPhase, SearchView, compare_hits, match_range, merge_hits,
};
pub use settings::{
    Accent, Appearance, CursorShape, Density, Settings, StartIn, TERMINAL_FONT_SIZE_MAX,
    TERMINAL_FONT_SIZE_MIN, step_choice,
};
pub use sorting::{
    SortDirection, SortKey, SortOrder, compare_entries, compare_names, next_sort_order,
    sort_entries,
};
pub use store::Store;
pub use terminal::clamp_terminal_size;
pub use type_ahead::{
    TYPE_AHEAD_TIMEOUT_MS, TypeAheadOutcome, TypeAheadState, fold_for_type_ahead,
    type_ahead_append, type_ahead_backspace,
};
pub use undo::UndoOutcome;
pub use update::{
    CHECK_INTERVAL_SECS, Manifest, RELEASES_URL, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY, UpdateAsset,
    UpdateKind, UpdateRecord, generate_secret_key, is_newer, parse_version, plain_notes,
    public_key_for, sha256_hex, sign, verify_download, verify_signature,
};
pub use watcher::{DirectoryWatcher, watch_volumes};

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send<T: Send>() {}
    fn assert_sync<T: Sync>() {}

    /// The UI moves these onto background threads.
    #[test]
    fn background_types_are_send() {
        assert_send::<FileOps>();
        assert_send::<Store>();
        assert_send::<DirectoryWatcher>();
        assert_send::<BrowserState>();
        assert_send::<SearchRequest>();
        assert_sync::<SearchRequest>();
        assert_send::<SearchHit>();
    }
}

# Changelog

Notable changes for each release. Entries are written in English.

## Unreleased

- Chats: the image viewer now snaps its drawn bounds to the physical pixel grid, so panning a large original image reuses CPUI's cached scaled bitmap instead of re-averaging the whole image whenever rounding crosses a pixel boundary.
- Task drawer: inventory storage usage now lives only in the bottom-right drawer and the top of the Inventory page; it persists across page changes/backgrounding instead of clearing when leaving Inventory, refreshes after chat uploads, and the duplicate status-bar storage text/progress is gone.
- Task drawer: the bottom-right status bar corner now toggles an overlay drawer that collects long-running work — chat/inventory uploads, downloads, inventory batch actions, mods install/update/uninstall/sync, game data migration and account sign-in/switch/resync — with a compact overall progress trigger while collapsed, per-task ring progress, safe retry/cancel actions, a quick overview (unread messages, online friends, storage, available update, abnormal connection), and a five-entry recent-completed history. Progress uses byte-weighted totals where known, indeterminate animations otherwise, login-screen support, and localized labels in English, Simplified Chinese and Japanese.
- Inventory: an **All records** view loads `GET /users/{id}/records` for the whole account and shows visible, broken-path, no-path (chat attachments, voice clips, icons) and deleted records together. Filters, search, per-record details and demo samples cover every category. Broken-path records can be moved to a visible folder (single PUT after a full GET) or repaired by creating their missing folder records; folders are not moved as a whole. Every deletion — here and in the folder view — now goes through three confirmation stages, an acknowledgement checkbox and a typed `DELETE` phrase, and deleting a folder now resolves its subtree from the full record list and deletes descendants before the folder itself (in both the all-records and folder views).
- Inventory: the all-records view now classifies chat attachments and voice clips as their own **Message item** (消息物品) status, filter and sorting block (after broken paths, before other no-path specials), keeps deleted precedence, blocks moving/repairing message items, unifies the wording and warnings, and adds a non-message pathless special sample to demo mode.
- Inventory: message items are now recognised only when a record carries both `message_item` and a non-empty `message_id:*` tag, fixing avatars and other objects with generic voice/message tags being misclassified.
- Inventory: the all-records table now supports native multi-selection (Ctrl/Shift-click, Ctrl+A, Select all shown / Clear selection) and **Delete selected**, with a three-stage bulk confirmation showing selected, expanded folder-descendant and message-item counts, deepest-first deduplicated deletion, and selection cleanup after reloads.
- Inventory: fixed a panic when leaving the All records view while its table still had rows.
- Chats: the reply quote bar now uses the blue template colour (`mid.cyan`) instead of red.
- Chats: all message bubbles and rich message cards now share the same 12 px corner radius.
- Updates: finding a newer GitHub release now immediately shows a desktop notification, including from the startup check while the window is focused.

## v1.0.0-beta.3 - 2026-12-31

- The custom loading logo now paints through CPUI's animated custom area (`App::paint`) so only the logo rectangle repaints each frame instead of the whole window, and it keeps animating while the window is visible but unfocused (motion still stops when the window is minimized, hidden or backgrounded, or when motion is disabled).
- Localization: enabled CPUI's `i18n` feature for `Translations::check()` parity validation, cached parsed Fluent bundles process-wide so language switches no longer reparse FTL files, and added streaming `Localizer::display*` adapters now used by hot chat, contact, mod, inventory, settings and login views to avoid per-lookup String allocation.
- Chat and image preview: pinch/Ctrl-wheel zoom and keyboard zoom (`+`, `-`, `0`) with hold-to-repeat toolbar buttons, pasting a clipboard image into the composer, drag-and-drop file attachments with a drop hint, avatar hover cards, scrollbar gutters, tabular digits and pressed states.
- Native polish: sortable inventory details columns, popconfirm for mod uninstall, contact hover cards, `ui.kbd`/`ui.key_for` hints in the command palette, auto scrollbars with gutters, tabular numbers and pressed states on clickable cards/rows, and disabled-with-reason primary actions. The conversation-list divider is now invisible at rest and shows an accent strip matching the sidebar toggle handle on hover, press or keyboard focus.
- Updated to CPUI 0.5.0 and adopted its newer native widgets and options: copy buttons with confirmed clipboard feedback, native full-width settings switches, middle-truncated filenames and paths, striped inventory table with an empty state, progress tones, dashboard statistics, single-line paste rejection, checked menu items that close on choice, and paused loading animations when unfocused.
- Settings → Game can register the per-user Linux URL protocol handler (`resrec`, `ressession`, `resdb`, `lnl-nat`) for the detected Resonite folder and reports whether a handler is already registered.
- Chats: conversation list search now scans cached message bodies across conversations (old messages included) and shows the matching snippet; Ctrl+F in-conversation search with match navigation and highlighting, right-click Copy/Reply plus aligned hover actions that stay visible while the pointer is on the message row, a quote bar in the composer, replies sent as a Resonite rich-text quote line without sender names, and composer drafts persisted per account.
- Multiple saved accounts: switch accounts from the account menu, add another account without revoking the current token, and resume saved accounts from the login screen.
- Command palette (Ctrl+K): jump to pages, settings tabs, contacts, worlds, favorites and recently viewed worlds.
- Worlds: favorite a world from its detail panel; new Favorites and Recently viewed categories stored per account.
- CPUI audit fixes: virtualized lists use stable row keys, the conversation list divider is resizable with its width remembered, the composer uses the native unframed input with a card focus ring, overlays use the theme scrim and gate page shortcuts, the custom loading logo pauses while unfocused and passes pointer input through, and the migration dialog stays open when Escape is pressed while copying.
- Desktop notifications no longer tie up the four-worker pool while waiting for a click, cap the queue, and use a localized action label; file-dialog titles and filters are localized too.
- Release packages ship THIRD_PARTY.md, the Windows release hides its console window and the release profile aborts on panic.

## v1.0.0-beta.2 - 2026-12-24

- Redesigned the sign-in page with a two-pane layout that matches the rest of the app, inline field validation, a keyboard-accessible password reveal, clearer focus and error handling, and improved text contrast across themes.
- Session tokens are now stored in the operating system credential store (macOS Keychain, Windows Credential Manager, or Secret Service on Linux/BSD), migrating existing plaintext tokens from `prefs.json` automatically. If the keyring is unavailable, Resonitex falls back to `prefs.json`. **You may need to sign in again after updating**, especially if the system keyring is locked or unavailable.
- Release builds now use full LTO, a single codegen unit and symbol stripping for smaller, faster binaries.
- Stale temporary media cache directories from crashed sessions are now cleaned up on Windows and macOS, matching Linux.

## v1.0.0-beta.1 - 2026-12-23

- Rebuilt the interface on CPUI with a responsive three-pane layout, native widgets, keyboard shortcuts, accessible controls, localized built-in UI and native file dialogs.
- Added switchable colour themes: Flexoki, Rosé Pine (Main/Moon/Dawn), Tokyo Night (Night/Storm/Day), Catppuccin (Mocha/Macchiato/Frappé/Latte), Nord, Iceberg, Vague, One Dark Pro (plus Darker/Vivid/Vaporwave/Light) and Monokai Pro (plus Classic/Light/Octagon/Machine/Ristretto/Spectrum), with custom JSON themes loaded from `~/.config/resonitex/themes/`.
- Added independent 0–100% transparency sliders for the window backdrop and background cards, a configurable online-friend status threshold, and a status bar showing username, inventory usage and online friends.
- Improved performance with cached filtered views, virtualized lists and grids, cached rich-text parsing, visible-only thumbnail loading and a faster interactive panorama renderer.
- Moved media decoding, resizing, hashing and cache I/O to background workers, with a session-scoped disk cache for decoded media.
- Redesigned the mods page with header filters, cleaner rows and a detail pane, and moved manifest, store and hashing work off async workers.
- Polished inventory navigation, card aspect handling, chats, contacts, worlds, activity, status and settings layouts.
- Added `cpui-test` harness tests for accessibility, navigation, responsive layout and all main pages.

## v0.2.0-rc.2 - 2026-12-18

- Replaced the retired RedX discovery source with ResDex, including ResDex
  category, owner, path and date filters and safe-content search.
- Split **Published worlds** (all published worlds across Resonite) from
  **My worlds** (all uploaded world records, including unpublished and unlisted
  worlds).

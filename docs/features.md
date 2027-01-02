# Feature guide

Everything below is user-facing behaviour. Implementation notes live in
[architecture.md](architecture.md); API details live in [api.md](api.md).

## Messages first

- Real-time conversations over Resonite, with history loaded from the server and
  cached locally.
- Unread counts, read receipts, day separators, grouped bubbles, and explicit
  delivery states: Sending, Sent, Read, or Not delivered with a Retry. A retry
  reuses the original message id, so a message whose echo was lost is not
  duplicated on the server.
- Session-invite cards show the world, host, population, and access level, and
  let you copy the session link.
- The composer sends images, files and recorded voice messages as ordinary
  Resonite attachment records. Images and files are capped at 25 MiB; voice
  clips at 10 MiB. Attachments use the same preprocess/archive upload flow as
  the inventory, and failed sends stay in the conversation with a Retry state.
  A clipboard image can be pasted straight into the composer, and supported
  files dropped on an open conversation are attached the same way.
- Voice messages are decoded and played in place (Ogg Vorbis, WAV, MP3, FLAC).
  Object messages show the record thumbnail, item name, size, and a copyable
  `resrec` link instead of a generic "sent an item" label.
- Opening a chat refreshes it from Resonite in the background. The message
  endpoint caps a request at 100 items, so the window loads the latest 100
  messages per conversation.
- The conversation list search matches contact names, the latest preview and every
  cached message body across conversations; a conversation matched by message
  content shows the matching snippet as its preview.
- The divider between the conversation/contact list and the main pane can be
  dragged (220–460 px) and remembers its width. It stays invisible until hovered,
  pressed or keyboard-focused, then shows an accent strip matching the sidebar
  toggle handle; keyboard focus also allows Left/Right and Home/End resizing.
- Ctrl+F (Command+F on macOS) searches the open conversation. Matching bubbles
  get an accent outline, the counter and previous/next buttons cycle matches,
  Enter jumps to the next match and Shift+Enter to the previous one, and Escape
  closes the search bar.
- Right-click a message for **Copy message** and **Reply**; hovering also shows
  copy and reply icon buttons beside the bubble. Replying adds a quote bar above
  the composer, and the sent message is prefixed with a Resonite rich-text quote
  line (an accent bar and italic muted snippet, using named template colours and
  no sender name since chats are one-to-one). Sending or switching conversations
  clears the pending reply.
- Unsent composer text is saved per contact in the account database, so drafts
  survive restarts and account switches; reopening a conversation restores its
  draft and a successful send clears it.

## Task drawer

- The bottom-right corner of the status bar (where the version lives) is a quiet
  task trigger. Idle it shows `Resonitex <version>` with a small expand cue; when
  work is running it shows a compact progress bar, percentage and task count
  (an animated indeterminate bar and count when no task has a measurable
  fraction).
- Clicking opens an overlay drawer upward from the bottom-right corner (about
  320 px wide, scrollable past 360 px, dismissed by clicking outside or Escape)
  that never pushes the page content.
- **Active tasks** each have a ring progress indicator on the left, a title,
  optional phase/error detail, and a trailing percentage when determinate.
  Rows with a destination jump to the relevant page; cancellable operations show
  Cancel. The drawer tracks chat attachment uploads, inventory file uploads,
  inventory and chat item downloads, all-records delete/move/repair actions,
  Mods install/update/uninstall/manifest sync, game data migration, and account
  login/switch/resync (until contacts, conversations and account data finish
  loading). Ordinary page loads and list refreshes do not clutter it.
- **Overview** (main screen only) shows unread messages and online friends
  shortcuts, inventory storage usage with a small bar, an update row when a new
  release is available, and a connection warning only while connecting,
  reconnecting or offline. Storage usage is always shown here (it survives
  page changes, backgrounding, and viewing shared inventories; it refreshes on
  sign-in, inventory loads and after uploads) instead of in the status bar; the
  personal inventory page keeps its own storage bar at the top.
- **Recent** keeps the last five finished tasks for this run (newest first,
  clearable): successes get a check mark, failures keep their error detail, and
  cancellable failures can be retried. Retry is limited to safe operations
  (uploads, downloads, Mods install/update/uninstall/manifest sync, repair,
  migration); destructive delete and move failures only offer removal. Failed chat uploads that later confirm as
  sent are reconciled to success instead of inviting a duplicate resend.
- Progress summaries weight byte-based tasks by total bytes, average tasks
  without byte totals, and count indeterminate tasks without letting them drag
  down the percentage. Animations stop while unfocused or when motion is off,
  and labels are localized in all three languages.
- On the login screen the same drawer shows active sign-in/switch tasks, recent
  history and the version footer, without the main-screen overview.

## Resonite rich text

Resonite user content is not plain text. Display names, messages, session and
world titles, invite descriptions, and profile bios can all contain
[rich text formatting](https://wiki.resonite.com/Text_formatting). Resonitex
renders those tags with a deliberate visual policy rather than reproducing
every tag literally:

- **Message bodies** honour inline emphasis (`<b>`, `<i>`, `<u>`, `<s>`), colour,
  alpha, and `<mark>`. Uniform `<size>` is honoured but clamped to 80–140% (or
  10–22 px); line height follows the clamped size.
- **Display names, conversation previews, chat headers, status lines, activity
  rows, contact details, dialogs, banners, and invite names** use text-only
  mode. Tags are stripped, so the app's own type hierarchy, colours, and
  truncation win.
- **Profile and invite descriptions** use emphasis mode: bold, italic,
  underline, and strikethrough are allowed; colour, size, mark, and font are
  locked to the card's styles.

The parser also handles `<br>`, `<noparse>`, `<closeall>`/`<closeallblock>`,
named/branding colours, short hex colours, alpha, overlapping/unclosed tags,
and uppercase/lowercase transforms. Font family, alignment, line height,
sprite/glyph images, gradients, sub/sup baseline shifts, and no-break spans are
parsed but not applied; smallcaps is approximated as uppercase. See
[architecture.md](architecture.md#rich-text) for the implementation.

## Personal inventory

The Inventory page is a small file manager for the signed-in account's own
Resonite inventory. Folders, objects, worlds, voice clips, links, and public
shared folders all appear without a separate catalog.

- **Two views**: icons and a details table with sortable Name, Type, Modified
  and Size columns. The chosen view is remembered in
  `prefs.json`.
- **Folders live in their own strip** above the item grid, with the same card
  width but half the height. Your folders are faintly yellow; somebody else's
  and links are faintly blue; public shared folders carry a small blue corner
  mark.
  Item cards have no extra icon plate — the card itself is the surface.
- **Breadcrumbs, up, refresh, search, and storage usage** in the top of the
  page (the task drawer also keeps a permanent storage row, while the status
  bar no longer duplicates it), with the same
  right-hand details panel as chats and contacts: a full, uncropped preview image
  (when the record has one), type, size, dates, owner, record id, asset URI,
  thumbnail URI, description, tags, and copy/open/delete actions.
- **Download** the underlying file with a save dialog. Image records use the
  source texture; audio records use the `.ogg`. The wrapper is not what gets
  saved.
- **Upload** a file into the current folder (25 MiB limit). Images become
  Resonite image objects, other files become generic file objects; both are
  preprocessed, uploaded, and saved as ordinary records, so they can be spawned
  in game. A progress strip shows reading, preprocessing, uploading, and saving.
- **Create folder** and **delete record**. Every deletion opens a confirmation
  dialog. Folder deletion additionally requires typing `DELETE`, because it
  removes everything inside the folder.
- **All records**: an archive button in the personal inventory header opens a
  read/repair view backed by `/users/{id}/records` without a path. It lists
  every record the account owns and classifies each one as Visible, Broken
  path, Message item (chat image/file attachments and voice clips, recognised
  by the shared `message_item` + `message_id:*` tag rule), No path (other
  pathless special records such as account icons) or Deleted. Deleted wins
  over Message item, which wins over the path categories. A segmented filter
  (All, Visible, Broken path, Message item, No path, Deleted), search across
  name, id, path and tags, and a summary count keep the list navigable. The
  default order groups records into status blocks: broken paths, message
  items, no-path specials, deleted records, then visible records; within a
  block they sort by name and id. Rows support multi-selection (`Click`,
  `Ctrl/Command-click`, `Shift-click`, `Ctrl/Command+A`, plus **Select all
  shown** / **Clear selection** buttons). **Delete selected** opens a
  three-stage bulk confirmation with the same checkbox and typed `DELETE`
  requirement, listing how many records will be deleted, how many come from
  folder descendants, and how many are message items; folders are expanded
  deepest-first and deduplicated before deletion. Selecting a record shows its
  details and category warnings. Message items cannot be moved or path-repaired and are
  deleted only through the chat-attachment warning. Broken-path records can be
  moved to any visible folder
  (one full GET followed by one PUT that changes only `path`, bumping the
  local version) or repaired by creating the missing folder records along
  their path, shallowest first; folder records cannot be moved as a single
  record. Deleting from this view removes a folder's hidden descendants first
  and then the folder itself; deleting a folder from the normal folder view
  does the same.
- **Multi-step delete confirmation**: every record deletion (single or
  multi-selected, from the folder view and the all-records view) requires
  three stages: a warning screen with category-specific consequences (message
  item, folder subtree size, already deleted, broken path, how many selected
  rows expand to descendants), then an acknowledgement checkbox plus typing
  `DELETE`, then a final confirmation. Demo mode shows sample visible, broken,
  message-item attachment/voice, non-message no-path and deleted records.
- **Ctrl+C / Ctrl+V**: copy the selected record's `resrec` link, or paste a
  `resrec:///` folder link into the current folder to save it as a Resonite
  hyperlink record.
- **Shared and group inventory links open in-app.** A `resrec:///G-...` or
  `resrec:///U-...` folder link is resolved by path or record id, then loaded
  read-only. Nested folder links can be followed too. The home button returns to
  your own inventory; downloads still work, but upload, create-folder, and
  delete are hidden while viewing someone else's inventory.

## Worlds and sessions

The Worlds page is a discovery browser for Resonite records and the live
sessions built from them.

- **Categories**: all worlds, featured, MMC26, published worlds (all published
  worlds across Resonite), active sessions, friends' sessions, headless
  sessions, social, avatars, games, art, tutorials, education, random, my worlds
  (your uploaded world records, including unpublished and unlisted ones),
  group worlds, favorites and recently viewed worlds.
- **Favorites and recent views**: the star button in a world's detail panel adds
  it to **Favorites** or removes it. Opening a world records it in **Recently
  viewed** (the newest 30). Both categories are stored per account, filter by
  the search box, and open worlds in the same detail panel.
- **Search and pagination**: the search box accepts a world name or tag. Server
  categories page 60 records; the range in the header is the current server
  window, and the arrows move between pages without resetting the category. My
  worlds filters your uploaded world records locally by name or tag.
- **World cards** show the 360° thumbnail, name, owner, active-session count,
  and visit count. Session cards show the host, current/max users, access
  level, and headless/public badges. The list refreshes live. A neutral
  placeholder means the API published no thumbnail; session thumbnails are
  frequently omitted. A red alert placeholder means a thumbnail URL existed
  but could not be loaded after retries.
- **Details**: selecting a card opens the right-hand pane with a draggable
  equirectangular panorama, description, tags, dates, record/session ids, and
  the matching active sessions. Links can be opened in Resonite, copied as
  `resrec:///` / `ressession:///`, or opened on `go.resonite.com`.
- **Session filters**: include ended sessions, keep empty headless sessions, or
  require a minimum number of active users. Search also matches host names.
- **Panorama**: world and session thumbnails are monoscopic 360° photographs.
  Drag the preview to pan around the world.

## Item discovery

The Discover page mixes two public Resonite item indexes in one quiet card
grid:

- **Sources**: All, UniPocket and ResDex. UniPocket contributes curated,
  localized metadata and a recent-updates feed; ResDex contributes raw record
  and public-folder results. Results with the same record id are merged and
  marked as coming from both.
- **Categories**: everything, avatars, models, worlds, audio, visuals and other.
  The category narrows the ResDex query and filters UniPocket copies locally.
- **Search**: Enter or the search icon queries both services. The page keeps
  working when one source is down, and falls back to a clear error with a retry
  only when both are unavailable.
- **Cards** show the public thumbnail, source badge, title, creator and
  category. Selecting one opens a detail pane with the description, path,
  record URI, tags and dates. Thumbnails are cached locally, and the record
  link can be copied. A neutral placeholder means the record has no thumbnail;
  a red alert placeholder means its thumbnail failed to load after retries.
- **Demo data** is used in `--demo`, so the page can be inspected without
  touching either community service.

The API details and availability notes are in
[community-indexers.md](community-indexers.md). Neither index is required for
the rest of the app.

## Mod management

The Mods page manages Resonite mod installations from the public Resonite Mod
Manifest, with the same on-disk layout Resolute uses (`rml_mods/`, `rml_libs/`,
`Libraries/`).

- **Index**: downloads and caches `manifest.json` (6-hour TTL, stale-cache
  fallback), parses all mod metadata, versions, artifacts, dependencies,
  conflicts, authors, tags, flags and platforms. Refresh forces a fresh
  manifest download. A custom manifest URL can be set under Settings → Game.
- **Browse and search**: All / Installed / Updates filters, category filter,
  search over names/ids/descriptions/authors/tags, and an optional Show
  deprecated switch. Each row shows a status pill beside the title and
  borderless pale icon actions for Install, Update, Reinstall, and Uninstall;
  a sidebar legend and hover tooltips explain the icons. Recognized installed
  mods expose Reinstall and Uninstall directly in the row; selecting a row opens
  a details pane.
- **Details**: version selector, description, authors, links, tags/platforms,
  artifact list with destination and copyable SHA-256, dependency/conflict
  lists, and changelog. Install, update, downgrade, reinstall and uninstall act
  on the selected version; uninstall asks for confirmation in a popconfirm
  beside the button.
- **Installation**: downloads each artifact to `<file>.new`, streams SHA-256,
  rejects checksum mismatches, backs up an existing file as `<file>.old`, and
  only replaces it after verification. A failure rolls back already finalized
  files; old backups are removed after success. Downloads show per-artifact
  progress and can be cancelled.
- **Updates**: Update all queues every installed mod with a newer version.
  Updates are serialized, remove artifacts that existed only in the old
  version, and report success/failure per mod.
- **Discovery**: scans the Resonite folder for installed mods by exact
  artifact SHA-256 first, then falls back to filenames in `rml_mods/` and
  `rml_libs/`. Unknown files are retained as Unrecognized mods rather than
  ignored; matching unrecognized records are repaired into known mods on the
  next load. Discovery runs once automatically after a valid path becomes
  available and can be repeated from the header. The mod folders are watched
  with `notify`; external adds/deletes/renames are debounced and reconciled
  silently so deleted files disappear from the list and selected details close
  safely.
- **Resonite path**: uses Steam detection from `game.rs`; a detected path can
  be overridden with a folder picker. The page warns when the path is missing,
  and can open `rml_mods/` or `Libraries/`. Settings → Game exposes
  auto-detect, choose folder, open folders, custom manifest URL, and a
  ResoniteModLoader switch inside the Launch command card (enabled by default
  when RML is installed).
- **Prerequisites**: the filter panel shows RML and Harmony installation state
  and can install or update `com.resonitemodloader.ResoniteModLoader` and
  `net.pardeike.harmony`. A warning strip and the Mods rail badge flag missing,
  unknown-version, or outdated prerequisites, with a one-click action. Latest
  means the highest manifest semver, including prereleases, because the loader
  ecosystem tracks fast Resonite updates with prerelease builds.
- **Storage**: installed state is machine-level in
  `$XDG_DATA_HOME/resonitex/mods.db`, separate from per-account chat databases;
  the manifest cache is in `$XDG_CACHE_HOME/resonitex/mod-manifest.json`.
- **Demo**: `--demo` provides fictional mod data and never touches the disk,
  network, or mod store.

Not yet implemented: enable/disable toggles, drag-and-drop Mod installation,
and automatic dependency resolution.

The backend lives in the `resonite-mod` workspace crate; architecture and
Resolute compatibility notes are in [mod-management/README.md](mod-management/README.md).

## Activity and events

- **Feed** keeps the presence, world-move, contact and session-start/end log,
  grouped by day and filterable by presence or contact events.
- **Events** shows the public Resonite community calendar from
  `events.resonite.com`, with cover images, community, local start/end time,
  location, tags and a persistent favorite pin. Selecting an event opens its
  web session or community page.
- Events are fetched independently of the Resonite API, so an unavailable
  calendar does not affect messages or presence.

## Server status

The Server status page combines four independent public sources in one view:

- **Platform**: platform name, Steam app id, and support identity.
- **Stats**: online users, total sessions, active sessions, instances, VR users,
  and the access/client breakdown used by the service cards.
- **Status page**: monitor groups, current state, 24-hour uptime, ping, and
  recent heartbeat bars. The page-wide badge follows the worst current monitor
  state. Incident history is grouped by date, with active maintenance entries
  included as a fallback.
- **Steam updates**: the public announcement feed with title, date, cleaned
  summary, and a link to the Steam post. No Steam Web API key is required.

The page refreshes on demand from the header. Each source is fetched
independently, so an unavailable status page does not hide the API stats or
Steam feed.

## Contacts and relationships

- Friends, incoming requests, outgoing requests, and online presence (including
  the current world when Resonite publishes it).
- Accept, ignore, cancel, remove, and block contacts; add someone by username
  or a pasted `U-` user id. Blocked contacts have their own filter and group.
- View a contact's public worlds, and edit your own tagline and bio from
  Settings → Account.
- Private notes, tags, and pinning per contact. These never leave the machine.
- Account registration date from the user API, last-seen dates, and an activity
  log of presence, world changes, and contact events.
- Search conversations and filter contacts by all / online / requests.

## Interface languages

- English, 简体中文, and 日本語, built on
  [Project Fluent](https://github.com/projectfluent/fluent-rs). The first launch
  follows the desktop locale; Settings → Appearance → Language switches
  immediately and is remembered per install.
- Relative times, dates, weekday labels, plural counts, activity entries, and
  validation/network errors are localized alongside the chrome, so switching
  languages does not leave a half-English screen behind.
- Activity entries follow later language changes instead of freezing the
  language that was active when they happened.

## Desktop notifications

- Uses the desktop's freedesktop notification service. A dedicated worker thread
  owns the D-Bus calls, so a slow or missing daemon never blocks rendering.
- Settings → Notifications has a master switch and independent switches for
  direct messages, session invites, join requests, friend requests, accepted
  friend requests, friends online, friends offline, friend session changes,
  inventory uploads, inventory downloads, message delivery failures, connection
  loss/recovery, and new status-page incidents.
- **Only when in background** is on by default: nothing pops up while the
  Resonitex window is focused. Messages for the conversation already open are
  never duplicated as desktop notifications.
- Presence notifications are off by default because they are noisy; every
  category can be enabled independently. A test button verifies the notification
  daemon without waiting for a real event.
- Message notifications are grouped per contact, include the contact avatar
  when it is available, and open the conversation when the notification is
  clicked.
- Notification text follows the selected interface language.

## System tray and window behaviour

- A tray icon is created at startup. Left click shows the window; the menu also
  offers **Show Resonitex** and **Quit Resonitex**.
- Settings → Appearance → Window controls what the window close button does:
  quit (the default) or **Close to tray**, plus two 0–100 % transparency sliders
  (1 % steps): one for the outermost window backdrop and one for the
  background cards one layer above it (the sidebar card and main content
  panes). Text, controls and foreground cards stay opaque.
- Closing to the tray keeps the view, network session, local store and event
  pipeline alive without a mapped window. Incoming messages still produce
  desktop notifications, and the tray reopens the same in-memory state instead
  of reconnecting from scratch. Choosing **Quit** ends the process immediately.

## Steam launch options and data relocation

Settings → Game builds a Steam launch options line that starts with `%command%`
and supports the common value arguments: `-DataPath`, `-CachePath`,
`-LogsPath`, `-Device`, `-Join`, `-Open`, `-CloudProfile`, `-LoadAssembly`, plus
the usual flags and free-form extra arguments. Copy the line into Steam →
Resonite → Properties → Launch Options.

The same page can copy the current data and cache directories to new paths and
then points the launch options at them. It never deletes the originals; verify
the copy before removing the old folders. The fields and the guide link follow
the Resonite wiki:
`https://wiki.resonite.com/Command_line_arguments` and
`https://wiki.resonite.com/Tutorial:Relocating_and_deleting_cache_and_data`.

## Accounts

Several Resonite accounts can stay saved and be switched without typing a
password again. The account menu lists every saved account and checks the
current one; selecting another switches the network session, opens that
account's own database (drafts, favorites and history), reloads the current
page and shows a toast. **Add account…** opens the login screen without
forgetting or revoking the current token; the login screen also lists saved
accounts for quick resuming, and add-account mode has a back button to return
to the active account. **Sign out** revokes the active token and removes it
from the saved list. Tokens for all saved accounts live in the system keyring,
with the same private `prefs.json` fallback as before; the account list is
migrated from the older single-account layout automatically.

## Command palette

Ctrl+K (Command+K on macOS) opens the command palette from any main page. It
searches and jumps to pages, settings tabs, contacts, loaded worlds, favorite
worlds and recently viewed worlds; empty queries show pages, settings tabs and
saved worlds first. Up/Down move the selection, Enter opens it, Escape or a
press outside dismisses it.

## Online status

Clicking the account avatar opens the status menu: **Looking to socialize**,
**Online**, **Away**, **Busy** or **Invisible**. The selection is stored in
`prefs.json` and refreshed every 30 seconds so it does not expire. Invisible is
sent as an absent/offline presence while the client keeps receiving messages,
and the status is rebroadcast after a reconnect.

## Settings and game tools

The settings window is a small workspace rather than one long scroll. Centered
icon tabs cover **Account**, **Appearance**, **Notifications**, **Game**, **Data**
and **About**, with group labels in a left column and flat separated rows. The
main navigation sidebar can be collapsed or expanded, stays out of the way at
56 px by default, and remembers the chosen width.

- **Appearance** switches the colour palette (Flexoki; Rosé Pine with Moon and
  Dawn; Tokyo Night with Storm and Day; Catppuccin with Mocha, Macchiato,
  Frappé and Latte; Nord; Iceberg; Vague; One Dark Pro with Darker, Vivid,
  Vaporwave and Light; Monokai Pro with Classic, Light, Octagon, Machine,
  Ristretto and Spectrum; or custom JSON themes in
  `~/.config/resonitex/themes/`), the accent colour (yellow, green, red,
  purple, cyan, or orange), interface language, sidebar expansion, window
  frame, the two 0–100 % opacity sliders and close-to-tray behaviour without
  restarting. The status-bar online-friend threshold is also configured there.
- **Notifications** keeps the per-event switches and test button.
- **Game** discovers the Steam installation and the Resonite data/cache/log
  directories. Each detected directory has an open-folder button. The newest
  regular log is shown in a scrollable monospace view. On Linux it also registers
  the per-user `resrec://`, `ressession://`, `resdb` and `lnl-nat` protocol
  handler by writing `resonite-protocol-handler.desktop` to the XDG applications
  directory, so system links open Resonite while the game is running.
- **Launch command** assembles the common switches (`-Screen`, `-Invisible`,
  `-Verbose`, `-SkipIntroTutorial`, `-NoUI`, `-Kiosk`, `-ForceNoVoice`) plus an
  editable extra-arguments field. The result can be copied straight into Steam's
  Resonite launch options. Reference pages:
  [data and cache directories](https://wiki.resonite.com/Data_and_cache_directories),
  [log files](https://wiki.resonite.com/Log_files), and
  [command line arguments](https://wiki.resonite.com/Command_line_arguments).
- **Data** keeps the database path, cached-message count and clear-history
  action.
- **About** shows the version and credits, checks the public GitHub Releases
  feed, and links to a newer release. Startup checks can be disabled. Whenever a
  check finds a newer release, a desktop notification is shown immediately,
  including the startup check while the window is focused.

## Local-first

- One SQLite database per Resonite account, so multiple accounts never mix notes
  or history.
- Cached contacts and messages are readable while offline. The hub reconnects on
  its own; idempotent HTTP reads retry once on a transport error, and a failed
  conversation load can be retried by opening it again. The session token is
  extended with `PATCH /userSessions` every 30 minutes and when a stored
  session is restored, so privacy-gated endpoints do not silently start
  returning 403.
- The session token is stored in the operating system's credential store
  (Keychain, Credential Manager, or Secret Service) when available. If the
  keyring fails, it falls back to a private `prefs.json` entry; existing
  plaintext tokens migrate to the keyring automatically on startup.
- No telemetry and no analytics. Outside Resonite, the app only contacts the
  public status/Steam feeds, the GitHub Releases update check, and — when the
  Discover page is used — the UniPocket and ResDex community indexes.

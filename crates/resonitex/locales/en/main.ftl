# Application shell
app-name = Resonitex
app-tagline = Messages and contacts for Resonite
app-footer = Resonitex { $version } · api.resonite.com
app-disclaimer = Unofficial client. Your session token is stored locally in your config directory.

# Shared actions
common-cancel = Cancel
common-add = Add
common-remove = Remove
common-retry = Retry
common-refresh = Refresh
common-pin = Pin
common-unpin = Unpin
common-ignore = Ignore
common-accept = Accept
common-message = Message
common-copy-id = Copy ID
common-add-contact = Add contact
common-cancel-request = Cancel request
common-remove-contact = Remove contact
common-clear-history = Clear message history
common-sign-out = Sign out
common-signed-in = Signed in

# Connection state
conn-offline = Offline
conn-connecting = Connecting
conn-connected = Connected
conn-reconnecting = Reconnecting in { $seconds }s
conn-demo = Demo data

status-demo = DEMO
status-request = REQUEST
status-pending = PENDING

# Presence and sessions
presence-online = Online
presence-offline = Offline
presence-away = Away
presence-busy = Busy
presence-sociable = Looking to socialize
presence-in-session = In { $name }
presence-in-a-session = In a session
presence-last-seen = Last seen { $time }

session-type-in-game = In game
session-type-chat = Chat client
session-type-headless = Headless
session-type-bot = Bot
session-type-unknown = Unknown

contact-status-friend = Contact
contact-status-incoming = Wants to be contacts
contact-status-outgoing = Request sent
contact-status-none = Not a contact

# Login
login-username = Username or email
login-password = Password
login-totp = Two-factor code
login-totp-hint = The current code from your authenticator app.
login-use-totp = Use a two-factor code
login-submit = Sign in
login-submitting = Signing in…
login-error-username-first = Enter your username first.
login-error-username = Enter your username.
login-error-password = Enter your password.
login-error-invalid = Incorrect username or password.
login-error-totp-required = This account uses two-factor authentication. Enter your code.
login-error-totp-invalid = That two-factor code was not accepted. Try the current code.
login-error-totp = This account uses two-factor authentication. Enter the current code.
login-error-rejected = Resonite rejected the sign-in request.
login-error-network = Could not reach Resonite. Check your connection and try again.
login-error-session-expired = Your session expired. Sign in to Resonite again.

# Chats
chats-title = Messages
chats-unread = { $count } unread
chats-conversations = { $count ->
    [one] { $count } conversation
   *[other] { $count } conversations
}
chats-empty = No conversations yet. Open a contact and send a message.
chats-no-match = No conversations match that search.
chats-none-selected = No conversation selected
chats-none-selected-body = Pick a conversation on the left, or open a contact and send the first message.
chats-no-messages = No messages with { $name }
chats-send-first = Send the first message below.
chats-you-preview = You: { $preview }
placeholder-chat-search = Search conversations
placeholder-contact-search = Search contacts
placeholder-composer = Write a message
placeholder-username = Username
placeholder-password = Password
placeholder-totp = 6-digit code
placeholder-add-search = Search by username or paste a U- id
placeholder-note = A private note about this person
placeholder-tag = Add a tag

# Messages
message-sending = Sending…
message-failed = Not delivered
message-sent = Sent
message-read = Read
message-voice = Voice message
message-voice-detail = Play it in Resonite.
message-item = Sent an item
message-item-detail = Open it in Resonite.
message-join = Asked to join
message-credit = Credit transfer
message-unsupported = Unsupported message
message-session-invite = Session invite
message-session-invite-label = SESSION INVITE
message-copy-session-link = Copy session link

preview-session-invite = Session invite · { $name }
preview-session-invite-noname = Session invite
preview-voice = Voice message
preview-item = Sent an item
preview-item-named = Item · { $name }
inventory-stage-reading = Reading file…
inventory-stage-preprocessing = Preparing record…
inventory-stage-uploading = Uploading asset { $done } / { $total }
inventory-stage-saving = Saving record…
preview-join = Asked to join
preview-credit = Credit transfer
preview-unsupported = Message

# Contacts
contacts-title = Contacts
contacts-summary = { $online } online · { $contacts } contacts · { $requests } requests
contacts-filter-all = All
contacts-filter-online = Online { $count }
contacts-filter-requests = Requests { $count }

contacts-group-requests = Requests
contacts-group-online = Online
contacts-group-offline = Offline
contacts-empty = No contacts match this view.
contacts-none-selected = Select a contact
contacts-none-selected-body = Notes, tags and presence live here. Pick someone from the list, or add someone new.
contacts-request-banner = { $name } sent you a contact request.
contacts-about = About
contacts-no-description = No profile description.
contacts-presence = Presence
contacts-session = Session
contacts-unnamed-session = Unnamed session
contacts-population = Population
contacts-client = Client
contacts-mode = Mode
contacts-last-seen = Last seen
contacts-last-seen-value = { $ago } ({ $date })
contacts-tags = Tags
contacts-private-note = Private note
contacts-add-note = Add
contacts-edit-note = Edit
contacts-save-note = Save note
contacts-note-empty = Nothing yet. Notes stay on this device.
contacts-details = Details
contacts-username = Username
contacts-user-id = User ID
contacts-registered = Registered
contacts-last-message = Last message
contacts-add-dialog = Add contact
contacts-add-hint = Requests are sent through Resonite. They can accept or ignore it in game.
contacts-search-prompt = Search for a Resonite username, or paste a user ID.
contacts-searching = Searching…
contacts-no-users = No users found.
contacts-relation-friend = Contact
contacts-relation-accept = Accept
contacts-relation-requested = Requested
contacts-relation-add = Add

# Inventory
common-delete = Delete
placeholder-inventory-search = Search inventory
placeholder-delete-confirm = DELETE
placeholder-folder-name = Folder name
nav-inventory = Inventory
message-audio-loading = Loading audio…
message-audio-unavailable = Audio is unavailable.
inventory-loading = Loading inventory
inventory-loading-body = Fetching records from Resonite.
inventory-empty = This folder is empty
inventory-items = Items
inventory-empty-items = No items in this folder.
inventory-empty-body = Upload a file, create a folder, or select something else.
inventory-select = Select an item
inventory-select-body = Its details will appear here.
inventory-shared = Shared by { $owner }
inventory-read-only = read only
inventory-storage = { $used } of { $total }
inventory-folders = Folders
inventory-new-folder = New folder
inventory-new-folder-body = Create a folder in the current inventory location.
inventory-create-folder = Create folder
inventory-folder-created = Folder created.
inventory-uploaded = File uploaded to inventory.
inventory-deleted = Item deleted.
inventory-delete-title = Delete item
inventory-delete-folder-body = This folder and everything inside it will be deleted. Type DELETE to confirm.
inventory-delete-body = Permanently delete “{ $name }” from your inventory?
inventory-delete-note = This removes the record from Resonite. It cannot be undone.
inventory-download = Download
inventory-downloaded = Saved { $name } to { $path }
inventory-no-download = This record has no downloadable asset.
inventory-copy-url = Copy link
inventory-url-copied = Record link copied.
inventory-open-folder = Open folder
inventory-demo-link = Shared inventories require a signed-in account.
inventory-link-saved = Link saved to this folder.
inventory-link-hint = This inventory link cannot be opened here.
inventory-upload-demo = Uploads are disabled in demo mode.
inventory-name = Name
inventory-type = Type
inventory-modified = Modified
inventory-created = Created
inventory-size = Size
inventory-owner = Owner
inventory-record-id = Record ID
inventory-asset = Asset
inventory-thumbnail = Thumbnail
inventory-description = Description
inventory-tags = Tags
inventory-type-folder = Folder
inventory-type-object = Object
inventory-type-world = World
inventory-type-link = Link
inventory-type-audio = Audio
inventory-type-texture = Texture
inventory-type-file = File

# Activity
activity-title = Activity
activity-subtitle = Presence and contact changes, kept on this device.
activity-filter-all = All
activity-filter-presence = Presence
activity-filter-contacts = Contacts
activity-empty-title = Nothing here yet
activity-empty-body = When contacts come online, change worlds, or you accept a request, it appears here.

event-contact-request = { $name } sent a contact request
event-contact-accepted-incoming = Accepted { $name }'s contact request
event-contact-accepted-outgoing = { $name } accepted your contact request
event-contact-added = You are now contacts with { $name }
event-contact-removed = No longer contacts with { $name }
event-online = { $name } came online
event-offline = { $name } went offline
event-session = { $name } is in { $session }

# Settings
settings-title = Settings
settings-account = Account
settings-connection = Connection
settings-language = Language
settings-language-description = Interface language
settings-language-system = System
settings-language-note = Changes apply immediately.
settings-local-data = Local data
settings-about = About
settings-updates = Updates
settings-update-label = GitHub Releases
settings-update-check = Check now
settings-update-checking = Checking…
settings-update-current = You are up to date.
settings-update-available = { $version } is available.
settings-update-open = Open release
settings-update-error = Could not check for updates.
settings-update-not-checked = Not checked yet.
settings-update-auto = Check on startup
settings-update-auto-description = Check GitHub Releases when Resonitex starts.
settings-credits = Credits
settings-credit-resonite = Resonite and its API are by Yellow Dog Man Studios. Resonitex is unofficial and not affiliated with them.
settings-credit-protocol = Protocol details were cross-checked against
settings-credit-cyberia = Inventory wrappers and BRSON encoding are adapted from
settings-credit-oss = Icons, UI toolkit and font:
settings-third-party = Third-party notices
settings-players = { $users } players online · { $sessions } sessions
settings-api-description = Messages, contacts and presence use Resonite's public API and SignalR hub.
settings-cached = { $count ->
    [one] { $count } cached message
   *[other] { $count } cached messages
}
settings-unofficial = unofficial
settings-disclaimer = Not affiliated with Yellow Dog Man Studios. Resonite is a trademark of its respective owners.
settings-api-docs = API documentation
settings-demo-path = in-memory demo

# Menus and dialogs
menu-copy-id = Copy user ID
dialog-clear-history-title = Clear message history
dialog-clear-history-body = Remove every cached message and activity entry for this account? Contacts, tags and notes stay. This cannot be undone.
dialog-clear-history-confirm = Clear history
dialog-remove-title = Remove contact
dialog-remove-body = Remove { $name } from your Resonite contacts?
dialog-remove-note = Your local messages and notes are kept on this device.

# Notices
notice-signed-in = Signed in.
notice-connected = Connected to Resonite.
notice-connection-lost = Connection lost. Reconnecting…
notice-message-failed = Message not delivered. Use Retry on the message.
notice-note-saved = Note saved.
notice-contact-request = Contact request sent to { $name }.
notice-accepted = Accepted { $name }.
notice-request-ignored = Request ignored.
notice-removed = Removed { $name }.
notice-refreshing = Refreshing contacts…
notice-history-cleared = Local message history cleared.
notice-debug-build = Debug build

# Errors
error-network = Could not reach Resonite. Check your connection and try again.
error-decode = Resonite returned a response this build could not read. Try again.
error-http = Resonite returned HTTP { $status }.
error-http-body = Resonite returned HTTP { $status }: { $body }
error-hub = Resonite rejected the request. Try again.
error-not-signed-in = You are not signed in.

# Date and time
time-yesterday = Yesterday
time-just-now = just now
time-minutes = { $count ->
    [one] { $count } minute ago
   *[other] { $count } minutes ago
}
time-hours = { $count ->
    [one] { $count } hour ago
   *[other] { $count } hours ago
}
time-days = { $count ->
    [one] { $count } day ago
   *[other] { $count } days ago
}
time-weeks = { $count ->
    [one] { $count } week ago
   *[other] { $count } weeks ago
}
time-months = { $count ->
    [one] { $count } month ago
   *[other] { $count } months ago
}
time-years = { $count ->
    [one] { $count } year ago
   *[other] { $count } years ago
}
day-today = Today
weekday-mon = Mon
weekday-tue = Tue
weekday-wed = Wed
weekday-thu = Thu
weekday-fri = Fri
weekday-sat = Sat
weekday-sun = Sun

media-stage-reading = Reading…
media-stage-preprocessing = Preparing…
media-stage-uploading = Uploading…
media-stage-saving = Saving…
media-failed = Could not send the attachment.
media-mic-unavailable = The microphone is unavailable.
media-too-large = The attachment is too large.
media-recording = Recording. Press the microphone again to send.

common-block = Block
notice-blocked = Blocked { $name }.
contacts-filter-blocked = Blocked
profile-tagline-placeholder = Tagline
profile-bio-placeholder = Bio
profile-saved = Profile saved.
profile-save-failed = Could not save your profile.
profile-worlds = Public worlds
profile-worlds-empty = No public worlds.
profile-worlds-error = Could not load public worlds.

settings-profile = Profile
profile-tagline = Tagline
profile-bio = Bio
profile-save = Save profile
profile-saving = Saving…

profile-worlds-loading = Loading public worlds…
activity-tab-feed = Feed
activity-tab-events = Events
events-subtitle = { $count } upcoming events
events-loading = Loading events
events-loading-body = Fetching the public Resonite community calendar.
events-empty = No events found
events-empty-body = There are no public events right now.
events-error = Could not load events.

event-session-opened = { $name } opened { $session }
event-session-ended = { $name } left { $session }
contacts-group-blocked = Blocked
common-unblock = Unblock
# Discover
discover-title = Discover
discover-search-placeholder = Search UniPocket and RedX
discover-sources = Sources
discover-source-all = All sources
discover-source-unipocket = UniPocket
discover-source-redx = RedX
discover-source-both = Mixed
discover-source-unknown = Unknown
discover-categories = Categories
discover-cat-all = Everything
discover-cat-avatars = Avatars
discover-cat-models = Models
discover-cat-worlds = Worlds
discover-cat-audio = Audio
discover-cat-visuals = Visuals
discover-cat-other = Other
discover-subtitle-browse = Public items from UniPocket and RedX
discover-subtitle-results = { $count } results from UniPocket and RedX
discover-subtitle-loading = Querying community indexes…
discover-subtitle-error = Community indexes are unavailable
discover-loading = Searching community indexes
discover-loading-body = Querying UniPocket and RedX for public items.
discover-empty = Nothing found
discover-empty-body = Try a different term, source, or category.
discover-error = Could not reach the community indexes.
discover-open-page = Open item page
discover-copy-record = Copy record link
discover-copied-record = Record link copied.
discover-details = Details
discover-category = Category
discover-path = Path
discover-record = Record
discover-updated = Updated
discover-tags = Tags
discover-description = Description
discover-no-description = No description provided.

# Worlds and sessions
nav-worlds = Worlds
placeholder-world-search = Search worlds and tags
worlds-section-worlds = Worlds
worlds-section-sessions = Sessions
worlds-section-tags = Tags
worlds-section-more = More
worlds-cat-all = All
worlds-cat-featured = Featured
worlds-cat-mmc26 = MMC26
worlds-cat-published = Published
worlds-cat-active-sessions = Active sessions
worlds-cat-friend-sessions = Friends' sessions
worlds-cat-headless = Headless sessions
worlds-cat-social = Social
worlds-cat-avatars = Avatars
worlds-cat-games = Games
worlds-cat-art = Art
worlds-cat-tutorial = Tutorials
worlds-cat-education = Education
worlds-cat-random = Random
worlds-cat-mine = My worlds
worlds-cat-groups = Group worlds
worlds-loading = Loading worlds
worlds-loading-body = Fetching public worlds and live sessions from Resonite.
worlds-empty = No worlds found
worlds-empty-body = Try another category, clear the search, or refresh the list.
worlds-no-sessions = No sessions found
worlds-no-sessions-body = There are no live sessions in this category right now.
worlds-error = Could not load worlds
worlds-range-sessions = { $count } sessions
worlds-filter-ended = Ended
worlds-filter-empty = Empty
worlds-headless = Headless
worlds-public = Public
worlds-private = Private
worlds-listed = Listed
worlds-unlisted = Unlisted
worlds-visits = Visits
worlds-description = Description
worlds-tags = Tags
worlds-details = Details
worlds-created = Created
worlds-modified = Last modified
worlds-record-id = Record ID
worlds-sessions = Active sessions
worlds-no-active-sessions = No active sessions for this world.
worlds-join = Open in Resonite
worlds-copy-link = Copy link
worlds-open-web = Web page
worlds-users = Users
worlds-begin = Started
worlds-updated = Last update
worlds-session-id = Session ID
worlds-panorama-hint = Drag to look around
worlds-link-copied = Link copied.
worlds-filter-users = Users { $count }+

# Server status
nav-status = Server status
status-subtitle = Platform, sessions, services and updates
status-updated = Updated { $time }
status-loading = Loading server status
status-loading-body = Asking the Resonite API, status page and Steam for the latest state.
status-empty = Nothing to show yet
status-empty-body = Refresh to collect the current server status.
status-description = Resonite platform health, live population and service uptime.
status-operational = All systems operational
status-degraded = Degraded
status-outage = Outage
status-maintenance = Maintenance
status-unknown = Status unavailable
status-users = Online users
status-sessions = Sessions
status-active = Active sessions
status-instances = Instances
status-vr = Users in VR
status-services = Services
status-unavailable = Status page unavailable
status-unavailable-body = The API and Steam data are still shown when they can be reached.
status-incidents = Incident history
status-no-incidents = No incidents recorded.
status-steam = Steam updates
status-no-steam = No recent announcements.
status-ms = { $ms } ms
status-incident-created = Created { $time }
status-incident-updated = Updated { $time }

# Notifications
settings-notifications = Notifications
notifications-enabled-label = Desktop notifications
notifications-enabled-description = Master switch for everything below.
notifications-only-unfocused-label = Only when in background
notifications-only-unfocused-description = Skip notifications while the Resonitex window is focused.
notifications-group-messages = Messages
notifications-direct-label = Direct messages
notifications-direct-description = Text, voice messages, objects and credit transfers.
notifications-session-invites-label = Session invites
notifications-session-invites-description = When someone invites you to a Resonite session.
notifications-join-requests-label = Join requests
notifications-join-requests-description = When someone asks to join your session.
notifications-group-social = Social
notifications-contact-requests-label = Friend requests
notifications-contact-requests-description = Incoming requests from new contacts.
notifications-contact-accepted-label = Friend request accepted
notifications-contact-accepted-description = When a request becomes a friendship.
notifications-friend-online-label = Friends online
notifications-friend-online-description = When a friend comes online.
notifications-friend-offline-label = Friends offline
notifications-friend-offline-description = When a friend goes offline.
notifications-friend-sessions-label = Friend sessions
notifications-friend-sessions-description = When a friend joins a different session.
notifications-group-transfers = Transfers
notifications-uploads-label = Uploads
notifications-uploads-description = Inventory uploads that finish or fail.
notifications-downloads-label = Downloads
notifications-downloads-description = Asset downloads that finish or fail.
notifications-group-system = System
notifications-connection-label = Connection status
notifications-connection-description = Hub disconnects and reconnections.
notifications-incidents-label = Service incidents
notifications-incidents-description = New active incidents on the Resonite status page.
notifications-test = Send test notification
notifications-test-note = Uses the notification daemon provided by your desktop. Your compositor must be running one.
notifications-test-summary = Resonitex notifications are working
notifications-test-body = This is what a desktop notification looks like.
notifications-empty-message = New message
notifications-contact-request-body = wants to add you as a friend.
notifications-contact-accepted-body = is now your friend.
notifications-online-body = is online.
notifications-offline-body = went offline.
notifications-session-body = is now in { $session }.
notifications-session-invite-body = Session invite · { $name }
notifications-session-invite-noname = Session invite
notifications-join-request-body = asked to join your session.
notifications-download-title = Download complete
notifications-download-failed-title = Download failed
notifications-upload-title = Upload complete
notifications-upload-failed-title = Upload failed
notifications-disconnected-title = Connection lost
notifications-disconnected-body = Resonitex will reconnect automatically. Messages will sync when the connection returns.
notifications-reconnected-title = Reconnected
notifications-reconnected-body = Resonitex is connected to Resonite again.
notifications-incident-title = Resonite service incident
notifications-message-failed-label = Message delivery failures
notifications-message-failed-description = When an outgoing message cannot be delivered.
notifications-message-failed-title = Message not delivered
notifications-message-failed-body = Open Resonitex to retry the message.

# Settings pages
settings-subtitle = Appearance, notifications, account and game
settings-tab-account = Account
settings-tab-appearance = Appearance
settings-tab-notifications = Notifications
settings-tab-game = Game
settings-tab-data = Data
settings-tab-about = About
settings-page-account = Account
settings-page-account-description = The signed-in Resonite account, connection and local session.
settings-page-appearance = Appearance
settings-page-appearance-description = Choose the accent, interface language and window behavior. These changes apply immediately.
settings-page-notifications = Notifications
settings-page-notifications-description = Choose which events should reach the desktop notification service.
settings-page-game = Game
settings-page-game-description = Locate the Resonite installation, inspect its newest log, and assemble launch arguments.
settings-page-data = Data
settings-page-data-description = Local message cache and the per-account SQLite database.
settings-page-about = About
settings-page-about-description = Version, updates, credits and the usual disclaimer.
rail-collapse = Collapse sidebar
appearance-accent = Accent
appearance-accent-description = One colour for selection, badges and primary actions.
appearance-accent-group = Interface
appearance-accent-yellow = Yellow
appearance-accent-green = Green
appearance-accent-red = Red
appearance-accent-purple = Purple
appearance-accent-cyan = Cyan
appearance-accent-orange = Orange
appearance-sidebar = Expanded sidebar
appearance-sidebar-description = Show navigation labels. Collapsed by default; this can also be changed from the sidebar footer.
notifications-group-general = General
game-paths = Game folders
game-install-dir = Installation
game-data-dir = Data
game-cache-dir = Cache
game-logs-dir = Logs
game-not-detected = Not detected
game-paths-note = Detected from Steam libraries and the paths written at the top of the latest Resonite log.
game-latest-log = Latest log
game-log-empty = The log is empty.
game-log-missing = No Resonite log was found. Start the game once, then refresh.
game-launch-title = Launch command
game-extra-args = Additional arguments
game-copy-command = Copy launch options
game-command-note = Steam → Library → right-click Resonite → Properties → Launch Options. Paste the whole line; keep %command% at the start.
game-arg-screen = Screen mode
game-arg-invisible = Invisible
game-arg-verbose = Verbose
game-arg-skip-intro = Skip intro
game-arg-no-ui = No UI
game-arg-kiosk = Kiosk
game-arg-no-voice = No voice
settings-database = Database
settings-database-description = Local SQLite file for this account.
settings-cached-label = Cached messages
settings-cached-description = Messages already stored on this machine.
settings-clear-label = Clear history
settings-clear-description = Remove cached messages and the local activity log.
placeholder-game-args = e.g. -Join Auto or -Open resrec:///...
game-open = Launch game
menu-status = Online status
presence-invisible = Invisible
chats-list-title = Conversations
contacts-list-title = Address book
inventory-all-items = All items
game-arg-force-lan = LAN only
game-arg-disable-platform = Disable platform interfaces
game-arg-no-auto-home = Don't auto-load home
game-section-paths = Custom paths
game-section-flags = Flags
game-section-values = Values
game-data-path = Data path (-DataPath)
game-data-path-desc = Leave empty to keep the current data path.
game-cache-path = Cache path (-CachePath)
game-cache-path-desc = Leave empty to keep the current cache path.
game-logs-path = Logs path (-LogsPath)
game-logs-path-desc = Leave empty to keep the current logs path.
game-path-placeholder = Resonite default
game-device = Device (-Device)
game-device-desc = Auto / SteamVR / OculusQuest / Screen360 / StaticCamera…
game-device-placeholder = Auto / SteamVR / OculusQuest
game-join = Join session (-Join)
game-join-desc = Auto, or a session URL / lnl address.
game-join-placeholder = Auto or lnl-nat://…
game-open-arg = Open world (-Open)
game-open-desc = Open a world from a resrec URL on start.
game-open-placeholder = resrec:///…
game-cloud-profile = Cloud profile (-CloudProfile)
game-cloud-desc = Production, Staging, StagingCloudflare or Local.
game-cloud-placeholder = Production
game-load-assembly = Load assembly (-LoadAssembly)
game-load-desc = Path to an extra CLR assembly for mods.
game-load-placeholder = /path/to/assembly.dll
game-migration-title = Migrate data & cache
game-migration-description = Copy the current data and cache folders to the paths above. Set both paths first; the generated launch options will then point Resonite at the copies.
game-migration-warning = Resonite must be closed. The original folders are kept, and the data and cache folders are linked — verify the copy before deleting anything.
game-migration-wiki = Relocation guide
game-migration-confirm = Resonite is closed; I understand the risk
game-migration-start = Copy data and cache
game-migration-source-ready = Current data and cache folders were detected.
game-migration-needs-source = Current data or cache folder was not detected.
game-migration-needs-paths = Set both data and cache paths first.
game-migration-not-confirmed = Confirm that Resonite is closed before migrating.
game-migration-running = Copying…
game-migration-progress = { $done } / { $total }
game-migration-done = Copied { $files } files ({ $bytes }). Paste the new launch options into Steam.
game-migration-failed = Migration failed: { $error }
game-arguments-wiki = Command line arguments guide
game-migration-dialog-title = Confirm migration
game-migration-dialog-body = Copy the current data and cache to these paths: { $data } and { $cache }. The original folders are kept.
game-migration-dialog-hint = Type “{ $phrase }” exactly to confirm.
game-migration-confirm-phrase = I understand the risks
game-migration-phrase-mismatch = The confirmation text does not match.
appearance-window-group = Window
appearance-close-action = When closing the window
appearance-close-action-description = Keep Resonitex running in the system tray, or quit when the window closes.
appearance-close-quit = Quit
appearance-close-tray = Close to tray
tray-show = Show Resonitex
tray-quit = Quit Resonitex
tray-unavailable = The system tray is unavailable. Closing the window will quit Resonitex.

## Profiles

profile-name = Profile name
profile-new-name = New profile name
# Why the buttons are disabled while the user names a new profile.
profile-name-first = Name the new profile first
profile-new = New…
profile-new-hint = Add a profile with the default settings
profile-clone = Clone
profile-clone-hint = Add a copy of { $name }
# Name of a new profile, which gets a number if it is taken.
profile-copy-name = { $name } copy
profile-remove = Remove…
profile-remove-hint = Remove { $name }
profile-remove-only = The only profile stays
profile-make-default = Make default
profile-make-default-hint = Start Qlover with { $name }
profile-is-default = Already the default: { $name }
profile-rename = Rename…
profile-name-blank = A profile needs a name
profile-name-taken = There is a profile named { $name } already
profile-removal-title = Remove { $name }?
profile-removal-text = Its settings are lost.
profile-removal-confirm = Remove

## New versions of Qlover

update-title = Updates
update-available = Qlover { $version } is available
update-current-version = You have { $version }
update-news = What is new
update-later = Later
update-later-hint = Settings > Application still has it
update-install = Update and restart
update-install-hint = Download it, put it in the place of this version and start it
update-installing = Updating…
update-retry = Try again
# Why the buttons are disabled during the installation.
update-busy = It is being installed
# $percent is a whole number from 0 to 100.
update-downloading = Downloading… { $percent }%
update-failed = Not updated: { $reason }
update-check = Check now
update-check-hint = Look for a new version on GitHub
# Why the button is disabled while Qlover looks for a new version.
update-check-busy = It is being looked for
update-checking = Checking…
update-is-latest = This is the latest version
update-check-failed = Not checked: { $reason }

## Feedback

feedback-kind = What is it about?
feedback-bug = Something does not work
feedback-idea = An idea
feedback-name = Your name
feedback-name-note = Any name will do
feedback-message = Message
feedback-bug-hint = What you did, what you expected, and what happened instead
feedback-idea-hint = What you want to do, and how you work around it now
feedback-email = Email
feedback-email-note = Optional, for a reply
feedback-diagnostics = Diagnostics
feedback-attach = Send what Qlover knows of this computer, its devices and your configuration
feedback-diagnostics-reading = Reading the diagnostics…
feedback-diagnostics-failed = They cannot be read, so they are left out: { $reason }
feedback-send-title = Send
feedback-privacy = It goes to the developer of Qlover with what you see here and the version of Qlover, and is deleted after 180 days.
feedback-public = Report in public on GitHub instead
feedback-send = Send
feedback-sending = Sending…
feedback-copy = Copy message
feedback-copy-hint = Keep it to send it later or in another way
# Why the button is disabled.
feedback-name-first = Fill in a name first
feedback-message-first = Write a message first
# $bytes is a whole number.
feedback-too-long =
    { $bytes ->
        [one] It is 1 byte too long
       *[other] It is { $bytes } bytes too long
    }
feedback-sent = Thank you! It has arrived.
feedback-too-many = Not sent: this was too much at once. Try again in a minute.
feedback-full = Not sent: the server takes no more today. Try again tomorrow.
feedback-failed = Not sent: { $reason }

## Tray icon

tray-show = Show Qlover
tray-steno = Enable steno
tray-reconnect = Reconnect
tray-quit = Quit Qlover
tray-typing = Qlover: typing
tray-disabled = Qlover: steno disabled

## Bar at the top of the window

bar-settings = Settings
# $shortcut is a shortcut, such as Ctrl+,
bar-settings-show = Show the settings ({ $shortcut })
bar-settings-close = Close the settings ({ $shortcut })
bar-layout = Layout
bar-layout-hint =
    Pick the layout
    { $shortcut } switches between columns and rows
bar-steno = Steno
bar-steno-hint =
    On: your strokes type text. Off: they only show in this window.
    { $shortcut } turns it on and off
bar-profile = Profile
bar-profile-hint = Profile in use
bar-profile-edit = Edit profile
bar-devices = Show the devices

## Devices

devices-searching = Looking for devices
devices-none-on = no protocol is on
device-connected = Connected
device-missing = Not plugged in
device-silent = No strokes yet
device-failed = Cannot be used
machine-keyboard = Keyboard

## Permissions that Qlover lacks

permission-missing = Permission missing
# Takes the place of permission-missing where there is little room.
permission-allow = Allow…
permission-show = Show how to grant it
permission-copy = Copy command
permission-settings = Open System Settings
permission-hide = Hide
permission-guide = Documentation
permission-accessibility = No permission to control other applications
permission-uinput = No write access to /dev/uinput
permission-input-devices = No read access to the keyboards in /dev/input
# $id is the USB IDs of the vendor and the product.
permission-hidraw = No access to the HID device { $id }
permission-serial-port = No access to the serial port { $port }
permission-accessibility-advice = In System Settings → Privacy & Security → System & App Protection Override, add Qlover, or the terminal it runs in, with the plus button and choose Override System Protections. Before macOS 27, turn it on in Accessibility there
permission-rule-advice = A possible solution, which may not suit your system, is to add a udev rule:
permission-group-advice = A possible solution, which may not suit your system, is to join the group, then log out and in again:

## Tabs and their contents

tab-lookup = Lookup
tab-dictionaries = Dictionaries
tab-strokes = Strokes
tab-messages = Messages
# $count is the number of unread errors, or 99+
tab-messages-unread = Messages ({ $count })
drop-target = Drop to add to the dictionaries of { $profile }
loading = Loading { $what }
strokes-paper-tape = Paper tape
strokes-save = Save
strokes-save-hint = Save the strokes to a file
strokes-none = No strokes yet
strokes-count =
    { $count ->
        [one] { $count } stroke
       *[other] { $count } strokes
    }
strokes-empty = Your strokes show here
messages-empty = No messages yet

## Steno machine

board-system = System of the profile: { $system }
# $status is why the system is not in use, in a few words.
board-system-problem = { $system } ({ $status })
board-empty = Stroke something
suggestions-title = Suggestions
suggestions-empty = Outlines of your last words show here
suggestion-none = No outlines

## Names of choices

choice-default = { $name } (default)
layout-auto = Auto
layout-columns = Columns
layout-rows = Rows
appearance-system = System
appearance-light = Light
appearance-dark = Dark

## Dictionaries

dictionaries-title = Dictionaries of { $profile }
dictionaries-loading = Loading the dictionaries of { $profile }…
dictionaries-order = The first one with the longest outline wins
dictionaries-none = No dictionaries
# Why a button is disabled.
dictionaries-busy = Wait until the files are read
dictionaries-new = New user dictionary
dictionaries-new-hint = Create an empty dictionary for your own translations
dictionaries-folder = Open dictionary folder
# Takes the place of dictionaries-folder where there is little room.
dictionaries-folder-short = Folder
dictionaries-folder-hint = Show the folder of your dictionaries in the file manager
dictionaries-add = Add
dictionaries-add-hint = Add existing dictionaries to this profile
dictionaries-open = Open…
dictionaries-open-hint = Pick dictionary files
dictionary-read-only = Read-only
dictionary-read-only-hint = Read-only: its entries cannot be added, changed or removed here
dictionary-name = Dictionary name
dictionary-empty = Empty
dictionary-remove = Remove
dictionary-remove-label = Remove { $name }
dictionary-remove-hint = Remove, keeping the file
dictionary-view = View
dictionary-view-hint = List its entries
dictionary-view-entries = View entries
dictionary-rename = Rename…
dictionary-rename-label = Rename { $name }
dictionary-rename-hint = Rename its file
dictionary-insert-above = Insert above
dictionary-insert-below = Insert below
dictionary-enable = Enable
dictionary-disable = Disable
dictionary-move-up = Move up
dictionary-move-down = Move down
dictionary-at-end = It is at the end already
edit-last = Last edit: { $edit }
edit-none = No dictionary edits to undo
edit-undo = Undo
# $edit is the change that is undone.
edit-undo-hint = Undo ({ $shortcut }): { $edit }
edit-undo-none = Nothing to undo
edit-redo = Redo
edit-redo-hint = Redo ({ $shortcut }): { $edit }
edit-redo-none = Nothing to redo

## Lookup and entries

lookup-start = Type how a text or an outline starts
lookup-no-dictionaries = This profile has no dictionaries to look in
# $shown is fewer than $count.
lookup-first = First { $shown } of { $count } entries
lookup-text = Text starts with
lookup-outline = Outline starts with
entries-count =
    { $count ->
        [one] { $count } entry
       *[other] { $count } entries
    }
entries-of = Entries of
entries-of-dictionary = Entries of { $name }
entries-reading = Reading…
entries-none = No entries to list
entry-text = Text
entry-outline = Outline
entry-in = In { $name }
entry-back = Back
entry-save = Save
entry-read-only = { $name } is read-only
entry-remove-label = Remove { $outline } → { $text }
entry-remove-hint = Remove from the file
entry-edit = Edit…
# Stands before the name of a dictionary that is disabled.
entry-off = Off:
translation-add = Add translation…
translation-title = Add translation
translation-target = Add to
translation-confirm = Add
translation-read-only = Builtin dictionaries and those of the system are read-only: add or enable a file
translation-no-target = No dictionary takes entries

## Dialogs

dialog-cancel = Cancel
dialog-close = Close window
dialog-close-hint = Close (Esc)
dialog-final = This cannot be undone.

## Dialogs of the system that pick files

pick-filter = Dictionaries
pick-dictionaries = Add dictionaries
pick-dictionary = Pick a dictionary
pick-folder = Pick a configuration folder

## Settings of a profile

page-profiles = Profiles
page-keymaps = Keymaps
page-plugins = Plugins
page-application = Application
page-feedback = Feedback
section-devices = Devices
section-system = System
section-dictionaries = Dictionaries
section-output = Output
section-log-files = Log files
group-repeat = Repeat
group-first-word = First word
group-typing = Typing
setting-not-for-serial = Plover HID and ordinary keyboards only
setting-system = System
setting-protocol = Use { $protocol } keyboards
setting-keyboard = Use ordinary keyboards
setting-baud-rate = Serial port speed (baud)
setting-board = Keyboard display
# Takes the place of setting-board where there is little room.
setting-board-short = Keyboard
setting-chord-mode = Chord mode
setting-space-placement = Spaces go
setting-start-capitalized = Capitalize the first word
setting-start-attached = Attach the first word
setting-double-tap-repeat = Repeat a chord tapped and held
setting-repeat-delay = Delay before repeating (ms)
setting-repeat-interval = Time between repeats (ms)
setting-undo-levels = Strokes to undo
setting-key-delay = Delay after each key (ms)
setting-keyboard-layout = Keyboard layout
setting-unicode-input = Unicode input by Ctrl+Shift+U
setting-log-strokes = Log strokes to a file
setting-log-translations = Log translations to a file
setting-layout-of-session = Of the session
setting-speed-of-protocol = Of the protocol
setting-board-steno-machine = Steno machine
setting-before-words = Before words
setting-after-words = After words
setting-first-up = First-up
setting-first-up-hint = The stroke ends as soon as you release any key
setting-all-keys-up = All-keys-up
setting-all-keys-up-hint = The stroke ends once you release all keys
setting-arpeggiate = Arpeggiate (ordinary keyboards)
setting-arpeggiate-hint = Press keys one by one, and space to end the stroke
setting-reset = Reset to { $value }
setting-reset-label = Reset { $setting }
dictionaries-count =
    { $count ->
        [one] { $count } dictionary
       *[other] { $count } dictionaries
    }
# $off is how many of them are disabled.
dictionaries-count-off =
    { $count ->
        [one] { $count } dictionary, { $off } off
       *[other] { $count } dictionaries, { $off } off
    }
dictionaries-edit = Edit dictionaries
dictionaries-edit-hint = Show them in their tab
log-file = Log file

## Settings of the application

app-language = Language
app-appearance = Appearance
app-layout = Layout
app-window = Window
app-always-on-top = Keep above other windows
app-start-minimized = Start minimized
app-keep-running = Keep running when the window closes
app-keep-running-menu-bar = Look for this icon in the menu bar, at the top right of the screen
app-keep-running-tray = Look for this icon in the system tray, beside the clock
app-check-updates = Look for new versions at start and once a day
app-start-at-login = Start at login
config-folder = Configuration folder
config-in-use = In use
config-reload = Reload
config-reload-label = Reload the configuration
config-reload-hint = Read the configuration and the dictionaries again
config-portable = Portable: settings are kept next to Qlover in { $folder }/
config-other = Other folder path
config-path = Path of the configuration folder
config-choose = Choose…
config-choose-hint = Pick another folder to use
config-load = Load
config-path-first = Enter a path first
folder-open = Open folder
folder-open-hint = Show it in the file manager

## Keymaps

keymap-protocol = Protocol
keymap-system = System
keymap-in-use = { $system } (in use)
# $status is why the system cannot be read, in a few words.
keymap-in-use-problem = { $system } (in use, { $status })
keymap-no-system = Needs the system of the profile
keymap-title = Keymap of { $machine } for { $system }
keymap-reset = Reset keymap…
keymap-reset-hint = Go back to the keys of the system
keymap-unchanged = You changed no key of this protocol
keymap-nothing = nothing
keymap-key = { $name } presses { $pressed }
# $default is the steno key that the system maps the key to.
keymap-key-changed = { $name } presses { $pressed } instead of { $default }
keymap-pick = { $machine } key { $name } presses
keymap-pick-nothing = Nothing
keymap-pick-default = Default
keymap-reset-title = Reset the { $machine } keymap?
keymap-reset-text = Your changes are lost, in every profile with the system { $system }.
keymap-reset-confirm = Reset

## Welcome

welcome-title = Welcome to Qlover!
welcome-dismiss = Dismiss
welcome-dismiss-hint = Settings > Plugins can install it later
welcome-text = It needs a steno system to translate strokes. { $plugin } has some to get started.
welcome-source = from { $source }
welcome-place = Install { $plugin }
welcome-user = In my user folder
welcome-user-hint = Each user of the computer has their own. Your settings are kept there too.
welcome-portable = Next to Qlover (portable)
welcome-portable-hint = In { $folder } beside the program, to carry them together. Your settings are kept there too.
place-new-settings = Starts with new settings
place-in-portable = Your settings are in the portable folder
place-other-config = Qlover was started with another configuration
place-not-writable = Qlover cannot write next to its program
# Joins the folders of a place.
welcome-folders-and = { $first } and { $second }
welcome-done = { $plugin } is installed
welcome-done-text = Qlover is ready for your strokes. The settings have the other systems.
welcome-close = Close

## Plugins

plugins-title = Installed
plugins-reload = Reload
plugins-reload-hint = Read the plugins again
plugins-update = Update all
plugins-update-hint = Update the plugins in the default folder
plugins-update-none = No plugins to update, or busy with some
plugins-none = No plugins
plugins-busy = Busy with a plugin
plugin-uninstall = Uninstall…
plugin-uninstall-label = Uninstall { $name }
plugin-reinstall = Reinstall…
plugin-reinstall-hint = Replace it with a new copy
plugin-update = Update
plugin-update-hint = Update this plugin by `qlover plugin update { $name }`
plugin-loaded-from = Loaded from { $folder }
plugin-sources = { $count } optional, { $fetched } downloaded
plugin-source-remove = Remove its files
plugin-source-fetch = Download it
plugin-source-fixed = Only plugins in the default folder can change
plugin-source-fetching = Downloading…
plugin-source-removing = Removing…
plugin-folders = Plugin folders
plugin-folder-variable = Set by the environment variable
plugin-folder-user = Default
plugin-folder-user-hint = `qlover plugin install` puts plugins here
plugin-folder-program = Built in
plugin-folder-program-hint = Comes with Qlover
plugin-folder-missing = It does not exist
plugin-install-title = Install a plugin
plugin-install-url = Git repository URL
plugin-install-url-label = Plugin URL
plugin-install = Install
plugin-installing = Installing…
plugin-updating = Updating…
plugin-install-hint = Install it into the default folder by `qlover plugin install`
plugin-install-url-first = Enter a URL first
plugin-install-defaults = Fill in { $plugin }
plugin-install-defaults-note = Systems to get started
plugin-replace-title = Replace { $name }?
plugin-replace-text = A new copy replaces the one there, and changes in its folder are lost:
plugin-replace-confirm = Replace
plugin-uninstall-title = Uninstall { $name }?
plugin-uninstall-system = The system in use, { $system }, comes from it.
plugin-uninstall-text = Its folder is deleted, and changes in it are lost:
plugin-uninstall-confirm = Uninstall
plugin-updated = Updated { $name }
plugin-uninstalled = Uninstalled { $name }
plugin-downloaded = Downloaded { $name }
plugin-removed = Removed { $name }
plugin-installed = Installed { $name }
plugin-all = all plugins
plugin-failed = Not { $done }: { $error }
# $what is the name of a source, or a plugin.
plugin-failed-source = { $what } not { $done }: { $error }
plugin-reload-failed = { $name } { $done }, but the plugins do not load: { $problem }
plugin-git-missing = This needs git, which is missing.
plugin-git-command = Run this in a terminal, then try again:
plugin-git-download = Get it here, then start Qlover again:
plugin-git-package = Install the package git of your system, then try again.
# What is done to a plugin, for $done above.
done-updated = updated
done-uninstalled = uninstalled
done-downloaded = downloaded
done-removed = removed
done-installed = installed

## Messages

log-started = { $name } started
# The reason of each failure follows it, after a colon.
log-profile-problem = profile not fully loaded
log-settings-not-opened = settings not opened: { $error }
log-crashed = { $what } not loaded: it crashed
# $what is what the user asked for, as the messages below call it.
log-not-in-use = not done, { $what }: profile { $profile } is not in use
log-connected = connected to { $device }
log-disconnected = disconnected { $device }
log-cannot-type = Qlover cannot type: { $reason }
log-can-type = Qlover can type now
log-steno-enabled = steno enabled
log-steno-disabled = steno disabled
log-not-updated = Qlover not updated: { $reason }
log-state-not-saved = state not saved
log-engine-stopped = engine stopped: { $reason }
log-settings-not-changed = settings not changed
log-not-changed = not changed
log-not-changed-setting = not changed, { $what }
log-not-removed = not removed
log-not-added = not added
log-place-not-changed = place of the settings not changed
log-not-saved = { $what }, but not saved
log-setting = { $setting }: { $value }
log-system-not-read = cannot read the system { $system }
log-in-system = { $what } in { $system }
log-key = { $machine } key { $name } presses { $pressed }
log-keymap-reset = { $machine } keymap reset
log-login-on = Qlover starts at login
log-login-off = Qlover does not start at login
log-login-not-changed = start at login not changed
log-cloning = cloning
log-removing = removing
log-making-default = making it the default
log-adding = adding { $path }
log-profile-added = added profile { $name }
log-profile-not-added = not added, profile { $name }
log-profile-renamed = renamed profile { $old } to { $new }
log-profile-not-moved = not moved, profile { $name }
log-profile-removed = removed profile { $name }
log-profile-not-removed = not removed, profile { $name }
log-profile-default = default profile: { $name }
log-profile-default-not-saved = default profile not saved
log-strokes-not-saved = strokes not saved
log-rename-failed = failed to rename { $old } to { $new }
log-rename-empty = failed to rename { $old }
log-dictionary-enabled = enabled { $name }
log-dictionary-disabled = disabled { $name }
log-dictionary-removed = removed { $name }
log-dictionary-moved = moved { $name }
log-dictionary-renamed = renamed { $old } to { $new }
log-dictionary-added = added { $name }
log-dictionary-not-added = not added { $path }
log-dictionary-not-created = dictionary not created
log-undone = undone: { $edit }
log-not-undone = not undone: { $edit }
log-redone = redone: { $edit }
log-not-redone = not redone: { $edit }
log-dictionary-folder-not-opened = dictionary folder not opened
log-config-folder-not-opened = configuration folder not opened
log-plugin-folder-not-opened = plugin folder not opened
log-log-folder-not-opened = log folder not opened
log-loaded = { $what } loaded
log-not-loaded = { $what } not loaded
# What is loaded.
reading-profile = profile { $name }
reading-other-profile = another profile
reading-config = configuration
reading-dictionaries = dictionaries
reading-plugins = plugins
reading-plugin = plugin

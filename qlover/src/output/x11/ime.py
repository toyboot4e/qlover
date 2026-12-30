"""Shows a text field, and prints its text and what an input method composes in it."""

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk  # noqa: E402

preedit = ""


def show(*_):
    print(f"{entry.get_text()}|{preedit}", flush=True)


def compose(_, text):
    global preedit
    preedit = text
    show()


# No window manager gives it the focus.
window = Gtk.Window(type=Gtk.WindowType.POPUP)
entry = Gtk.Entry()
entry.connect("preedit-changed", compose)
entry.connect("changed", show)
entry.connect("focus-in-event", show)
window.add(entry)
window.show_all()
print(window.get_window().get_xid(), flush=True)
Gtk.main()

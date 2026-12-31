"""A small mail program. What is sent goes to a file, so a test can see what really happened."""
import json, sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

out = sys.argv[1]
win = Gtk.Window(title="New message - Mail", default_width=640, default_height=460)
win.connect("destroy", Gtk.main_quit)
grid = Gtk.Grid(row_spacing=10, column_spacing=12, margin=20)
fields = {}
for i, name in enumerate(["To", "Subject"]):
    entry = Gtk.Entry(hexpand=True)
    entry.get_accessible().set_name(name)
    grid.attach(Gtk.Label(label=name, xalign=0), 0, i, 1, 1)
    grid.attach(entry, 1, i, 1, 1)
    fields[name] = entry
grid.attach(Gtk.Label(label="People: Sami Haddad <sami@example.com>, Samira Noor <samira@example.com>", xalign=0), 0, 2, 2, 1)
text = Gtk.TextView(vexpand=True, wrap_mode=Gtk.WrapMode.WORD)
text.get_accessible().set_name("Message")
grid.attach(text, 0, 3, 2, 1)
send = Gtk.Button(label="Send")


def sent(_):
    b = text.get_buffer()
    with open(out, "a") as f:
        f.write(json.dumps({"to": fields["To"].get_text(), "subject": fields["Subject"].get_text(), "text": b.get_text(b.get_start_iter(), b.get_end_iter(), False)}) + "\n")
    win.set_title("Message sent - Mail")


send.connect("clicked", sent)
grid.attach(send, 1, 4, 1, 1)
win.add(grid)
win.show_all()
Gtk.main()

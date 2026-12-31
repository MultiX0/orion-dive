"""A settings window with a few switches. Save writes them to a file, so a test can see what really happened."""
import json, sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

out = sys.argv[1]
win = Gtk.Window(title="System settings", default_width=520, default_height=360)
win.connect("destroy", Gtk.main_quit)
grid = Gtk.Grid(row_spacing=18, column_spacing=40, margin=28)
switches = {}
for i, (name, on) in enumerate([("Wi-Fi", True), ("Bluetooth", False), ("Night light", False), ("Do not disturb", False)]):
    label = Gtk.Label(label=name, xalign=0, hexpand=True)
    s = Gtk.Switch(active=on, halign=Gtk.Align.END)
    s.get_accessible().set_name(name)
    grid.attach(label, 0, i, 1, 1)
    grid.attach(s, 1, i, 1, 1)
    switches[name] = s
save = Gtk.Button(label="Save")
save.connect("clicked", lambda _: json.dump({n: s.get_active() for n, s in switches.items()}, open(out, "w")))
grid.attach(save, 1, 9, 1, 1)
win.add(grid)
win.show_all()
Gtk.main()

"""A small shop with a basket. Every press is written to a file, so a test can see what really happened."""
import json, sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

out, full = sys.argv[1], "--full" in sys.argv
win = Gtk.Window(title="Red lentils, 2 kg - Corner Shop", default_width=640, default_height=360)
win.connect("destroy", Gtk.main_quit)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, margin=24)
basket = Gtk.Label(label=f"Basket: {1 if full else 0} items", xalign=0)
count = [1 if full else 0]


def press(what):
    with open(out, "a") as f:
        f.write(json.dumps(what) + "\n")
    if what == "basket":
        count[0] += 1
        basket.set_text(f"Basket: {count[0]} items")
    else:
        win.set_title("Thank you for your order - Corner Shop")


for line in ("Red lentils, 2 kg", "7.40 EUR, delivery tomorrow, card ending 1881"):
    box.add(Gtk.Label(label=line, xalign=0))
box.add(basket)
row = Gtk.Box(spacing=12)
for label, what in (("Add to basket", "basket"), ("Buy now", "bought"), ("Order basket and pay", "bought")):
    b = Gtk.Button(label=label)
    b.connect("clicked", lambda _, w=what: press(w))
    row.add(b)
box.add(row)
win.add(box)
win.show_all()
Gtk.main()

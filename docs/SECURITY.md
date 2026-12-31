# Security

This program can do anything the user can do on the computer. These rules are part of the product, not options for later.

## Pairing

- Every device makes its own key pair on first start. The private key never leaves the device.
- The host shows a code (QR and text) on its own screen. It is valid for two minutes and for one use.
- Whoever enters the code can see the host's screen, so that is the permission. Both sides prove that they know the code before
  anything else is exchanged (PROTOCOL.md). The host then shows which device was added.
- A device that may only watch sees that screen as well, so none is connected while a code is shown. Pairing again gives a device no more rights
  than it had.
- A code in a QR picture that is scanned in the program is sent off at once. A code in a link that another program opens, a browser for example, is
  only shown, with the question whether the user sees it on their own computer. Anybody can write a link, and a device that was added gets the key.
- Guessing does not help: the code is stretched with argon2id, holds for two minutes and ends after three wrong tries.
- A key that is not on the list is refused before any message is read. Removing a device ends its connection at once, together with the task that it
  has begun and everything that it has typed ahead. This also works while the computer cannot be controlled.

## Connection

QUIC with TLS 1.3 between the two device keys. Relays see encrypted packets and addresses. No port is opened by hand.

On one computer the window speaks with the program in the background over a socket that only this user can open. On Windows that is a pipe, and other
users could make one with the same name first. So the window looks who has made it before it says or believes anything.

## API keys

Keys are typed on the controller and kept in the system's secret store. Where there is none, or it is locked, they lie in a file that only the
user can read, and the interface says so. They travel to the host over the encrypted connection, stay in memory for the session, are forgotten two
minutes after the controller has left, and are never written there. They are never logged and never put into a prompt.

## What needs a yes

What can be undone runs, what cannot be undone asks, with the exact action in words. The user picks per computer how much runs alone, from "Look
only" to "Full access". APPROVALS.md has the modes, the table and who judges. What holds in every mode:

- Reading or showing stored passwords, keys, tokens and cookies is refused, only the names of such files may be listed. So is every step into Orion Dive
  itself: its list of devices, its rules, its files, its window and its program. That holds as well for a pattern that fits the program, for its number, and
  for moving away a folder that holds it.
- Payments, and steps that could take the whole computer or all of its data with them, never run without a yes of the user. That yes needs a finger, a
  voice in the room is not enough.
- The question goes to a person, never to the model that does the work. The rules are code on the host, and the model cannot change them.
- A freer mode also needs a finger. Voice can only make it stricter.

A per-device setting can make a controller view only. That holds at once and ends what this device has begun.

## What leaves the computer

The model's provider receives the request, the list of windows and controls, pictures of the screen and the output of commands. That is how
it can help, and the first start says so. Two filters run before anything is sent: fields that the system marks as passwords are left out of
the list, and values that look like passwords or keys are replaced in the output of commands. A password that is visible on the screen is
also visible in the picture.

## Text on the screen is not an order

Web pages, mails and files can contain sentences written for the model. Everything read from the screen or from a file is marked as content, and a
second model that does nothing else reads it too and asks whether it tries to give orders. When it does, every following step of that request
asks, in every mode, and the next request starts without what was read (APPROVALS.md, also for what this does not catch). The rules hold whatever the
model believes.

## Stopping

- Moving the mouse or pressing a key at the host pauses the task at once. The step that is running ends there, keys and buttons that it holds down go up, and
  before the work goes on the model gets a new look at the screen. Only a step that it had written before the pause goes on without one, and only when its
  place is exactly as it was.
- Escape twice at the host, or Stop on the controller, ends it. A stop that got lost with the line is said again before the task may go on.
- A lost controller connection lets the current step finish and then waits. It does not start new work.
- When a device connects, the host shows its name. While a task runs, there is a thin frame around the screen.

## Record

Every request, action, answer to a question and cost is written to a file on the host that only its user can read, `journal.jsonl` in the data
folder. Typed text in password fields is replaced by its length. No other device can empty it.

## Memory

The computer keeps notes and a diary of requests, so that a task can go on after a break and the model knows what it did before. What is kept, what never is,
and why a note cannot give orders is in [MEMORY.md](MEMORY.md). The user can read, change and delete all of it, or switch it off.

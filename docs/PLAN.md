# Plan

Orion Dive lets you control your own computers from anywhere by talking to them. You see the screen live, you see what the
model is about to touch, and you can take over at any moment.

It is one app. Install it on two devices, scan a code, and either one can control the other.

## Who it is for

Someone who is away from home and needs their own machine: check why it is hot, find a file, start a render, close what was
left open, shut it down. The first controllers are the Orion Deck (5 inch, 800x480, Raspberry Pi 5) and an Android phone.

## What it must do

1. Pair two devices with a code, then connect from any network. No account, no server of ours, no open port.
2. Show the remote screen live, with the model's target, pointer, typing and progress drawn on top.
3. Take a request by voice or text and carry it out with the system's own functions.
4. Show the words while you speak, and the answer while it is spoken.
5. Ask before anything that cannot be undone. Stop at once when told to, or when somebody touches the mouse.
6. Let the user pick the model and the voice provider, with their own keys. Fish Audio is the default voice.
7. Run natively on Android, Linux (x86-64 and ARM) and Windows.

## What it does not do

- No plugins, skills or MCP servers in version 1. The tools are built in and few.
- No accounts, analytics or cloud storage.
- No control of a device that has not been paired by hand on that device.

## How it compares

| | OpenAI Skydive | Orion Dive |
|---|---|---|
| Control from a phone, away from the computer | no official way | the main use |
| Systems | macOS, Windows | Windows, Linux, Android |
| How it sees | live video into OpenAI's own model | system calls first, then the list of controls, then the picture |
| Model | OpenAI only | chosen by the user, Claude first |
| Price | subscription with weekly limits | the user's own key, cost shown for every request |
| Source | closed | open |

Skydive reacts to moving targets faster than any request-based model can, because its model never stops watching. We do not
claim to beat that. We aim to finish everyday jobs sooner, by not looking at pixels when the system can answer directly.
Every speed figure we publish is measured by the tests in this repository, with the method next to it.

## Milestones

Each one ends with something that runs and is tested.

| | Result | Done when |
|---|---|---|
| M0 | Documents, repository, spending log | this folder is complete |
| M1 | Brain and hands on Linux: requests are carried out on a virtual screen | the task set in TESTING.md passes with a real model |
| M2 | Link: pairing, encrypted connection, live screen, remote mouse and keyboard | two machines on different networks, picture and input work |
| M3 | Voice: live captions, spoken answers, interruption | a spoken request is carried out and answered |
| M4 | The app: phone, deck and desktop layouts | every screen reviewed at 800x480, phone and desktop size |
| M5 | Windows host | the task set passes on a Windows machine that is not the owner's desk |
| M6 | Android as a controlled device | open an app, type, scroll, go back |
| M7 | Landing page, installers, release | every package is built by the scripts in `packaging`, installed on a clean system and used there; the secret scan is clean |

M1 comes first because it carries the risk. If the model cannot do the work quickly, the rest does not matter.

## Spending limits during development

Claude: 20 USD in total. Fish Audio: 5 USD in total. Every call writes its cost to a log before the next one starts, and the
harness refuses to make a call that would pass the limit. The same limit is a setting in the finished app.

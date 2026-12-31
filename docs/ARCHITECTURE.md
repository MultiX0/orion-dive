# Architecture

## Pieces

```
controller (phone, deck, laptop)                     host (the computer being controlled)
  Flutter app                                          same app, or orion-dived without a window
    |  small C interface                                 |
  dive-core (Rust)  <==== QUIC, end to end =====>      dive-core (Rust)
    voice, video decoding, pairing                       brain, hands, eyes, video encoding, rules
```

The same Rust core runs on every device. Flutter only draws.

On a desktop the controlled side runs in its own process, `orion-dived`, so it goes on when the window is closed and after a restart. The
app starts it, finds it over a local socket that only the same user can open, and passes on what it says. It also works alone, for a computer
where nobody opens the app: `orion-dived on`, `off`, `pair` and `state`. On Android the controlled side runs inside the app's own service.

The computer has to stay within reach while nobody is there. So `orion-dived serve` is only a guard that starts the program itself and starts
it again when it has broken down, after one second at first and after a minute at most. A panic in any part ends the whole program, because
a program that has lost one part looks healthy and is not. The devices come back by themselves, five seconds later. When the user signs out,
the program ends with the desktop, and signing in starts it for the new one.

| Crate | Job |
|---|---|
| `dive-proto` | messages between devices, versioned |
| `dive-link` | identity, pairing, connection, streams |
| `dive-video` | compressing and unpacking the live picture, its pace |
| `dive-host` | screen, mouse, keyboard, list of controls, system functions, one module per system |
| `dive-brain` | the model loop, tools, approvals, cost |
| `dive-voice` | microphone, speaker, speech providers |
| `dive-core` | settings, devices, sessions; puts the other parts together (CORE.md) |
| `dive-ffi` | the C interface used by Flutter |
| `orion-dived` | the host in the background, with or without the app |

## Why these choices

**Rust for the core.** One language reaches the native functions of all three systems, and the result is a single file with
no runtime to install.

**The model loop runs on the host.** A step is: look, decide, act, look again. If the loop ran on the phone, every look and
every action would cross the mobile network. On the host only the model call leaves the house. A task also survives a lost
phone connection.

**iroh for the connection.** Devices are addressed by public key. It finds a direct path through home routers and uses a
relay when there is none. The traffic is encrypted between the two devices, and the relay cannot read it.

**H.264 for the picture.** It keeps a desktop readable at a small fraction of the data that single pictures need. OpenH264 is
used on both ends in version 1. Hardware encoders can come later behind the same interface.

## The windows come first

Whoever holds the phone watches the screen, and should see their own programs being used. So what a person would do in a program is done in
that program: a note in the editor, a search in the browser, a setting on its page, pause in the player, a folder in the file manager. The
window comes up in front and stays open with the result.

1. **The list of controls.** Windows UI Automation, AT-SPI on Linux, the accessibility service on Android. Each control has a
   number, a name, a role and a place. The model says "press 14".
2. **The picture.** For what the list does not show: screenshots and coordinates, with Claude's own computer tools.
3. **Out of sight.** Commands, file steps and figures of the system are for what is clearly faster there or has no window: finding files,
   work on many files, temperature and storage, logs, git, or a command that the user asks for. The answer says in a few words what was done,
   and a folder that was found is opened.

The model sees all three from the start, with this order in its instructions. `sight.rs` holds it to them: a command that only opens something or
changes how the desktop looks is sent back once with the way through the window. After two steps in the windows that did not
help the command may come again. It then passes the same checks as every other step.

## Linux desktops

An X server lets every program see and touch everything. A Wayland desktop allows it only through protocols of its own. Which ones there
are is found out at the start.

**Raspberry Pi OS, sway, Hyprland** and others that build on wlroots, or speak its protocols, need no permission. Pictures come only when
something was drawn. Mouse and keyboard are devices of our own, so the user's layout stays as it is and every character can be typed. Some
things are not told by such a desktop, and then they are not guessed either:

- Where the pointer is. It is where it was sent last, and every click goes there once more.
- Where a window stands. Programs count the places of their controls from the corner of their window, so the window is looked for in the
  picture, by its own picture or by its outline. Where it is not certain, no controls are listed.
- Whether the screen is locked. An invisible point says so, because a lock covers it.
- Who is at the computer. Members of the group `input` read the devices, and the first user of Raspberry Pi OS is one. For others the
  desktop only tells that somebody is active, so pressing Escape twice cannot be told from any other key.

A screen that has gone dark has no picture on these desktops. So it is lit when somebody looks from elsewhere, and stays lit until nobody
does any more.

## One request, step by step

1. The controller sends the words. On the host, the front window, its controls and a screenshot are already fresh, because
   the host refreshes them whenever the picture changes.
2. The brain calls the model with streaming on. The instructions and tools are cached.
3. While the reply is arriving, the host shows the target and moves the pointer towards it. Nothing is pressed yet.
4. When the reply is complete, its actions pass the rules (SECURITY.md) and run in order. The first failure stops the rest.
5. The host waits until the screen is quiet, measured from the picture itself, not a fixed pause.
6. The new state goes back with the results, so the model does not have to ask for it.
7. The last text is spoken sentence by sentence as it is written.

## Conversation history

The history is only ever added to. Thinking blocks are returned unchanged. When it gets long, also in the middle of a task, a new
conversation begins with a written record instead of cutting old pictures out, because an edited history is refused by current models
and also throws away the cache. What this record holds, and what is known after a restart or on the next day, is in [MEMORY.md](MEMORY.md).

## Models

| Setting | Model | Use |
|---|---|---|
| Quick | Claude Haiku 5.5 | short, clear jobs |
| Standard (default) | Claude Opus 5.6, low effort | everything |
| Careful | Claude Opus 5.6, high effort | long jobs |

`Provider` is a trait, so others can be added. The app shows the exact model name next to the setting.

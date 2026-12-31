<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/session.png">
    <img src="docs/pictures/session.webp" width="100%" alt="A session: the phone is asked for a shopping list, Notepad opens on the Windows PC behind it and the list is written, then the phone answers">
  </picture>
</p>

<h1 align="center">Orion Dive</h1>

<p align="center">
  Control your own computers from anywhere by talking to them.<br>
  You see the screen live, you see what is about to be pressed, and you can take over at any moment.
</p>

<p align="center">
  <a href="#install"><b>Install</b></a> &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="#first-steps">First steps</a> &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="#how-much-it-may-do-by-itself">What it may do</a> &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="#what-it-costs">Cost</a> &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="#what-stays-private-and-what-does-not">Privacy</a> &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="#what-works-where">Limits</a> &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="#build-it-yourself">Build it</a>
</p>

One app for Android, Windows and Linux. Install it on two devices and enter a code once. From then on the phone or the handheld in your hand controls the
computer at home: by voice, by typing, or with your finger. There is no account and no server of ours. The two devices find each other and talk directly,
encrypted from end to end. Claude does the thinking and Fish Audio the voice, both with your own keys.

## What you can ask for

Anything that you would do at that computer yourself. It is done in the windows, so you see your own programs being used. The shell is only for what is
faster there, such as finding files or clearing out many of them, and the answer says so. These are requests that it is measured with:

| You say | First action | Done | Cost |
|---|---:|---:|---:|
| How much space is free, and how much memory is in use? | 1.9 s | 3.2 s | $0.014 |
| Rename report.txt on the desktop to final.txt | 1.7 s | 2.8 s | $0.014 |
| In the settings window, turn on Bluetooth and save | 1.6 s | 3.7 s | $0.022 |
| Find the newest picture in Downloads and move it to Pictures | 2.5 s | 5.0 s | $0.023 |
| Open the text editor and write a shopping list with milk, bread and dates | 1.5 s | 6.0 s | $0.032 |
| Which program uses the most memory? Close it. | 3.0 s | 9.3 s | $0.022 |

One run each on 29 December 2026, on a Linux desktop with Claude Opus 5.6 and a home connection. The whole list, and how it is measured, is in
[SPEED](docs/SPEED.md).

It is quick because it asks the computer before it looks at it. Temperature, storage, programs, files, volume and power are functions of the system: one call, an
exact answer, no picture. Where there is no such function, it reads the names of the buttons and fields, as a screen reader does. Only where nothing has a name does it
work from the picture.

## Install

**This is an alpha.** It works, and things can still change or break. The files are under [Releases](https://github.com/MultiX0/orion-dive/releases):

| For | File |
|---|---|
| **Android** 8 or newer | `orion-dive-0.1.0-android.apk` |
| **Windows** 10 or 11, 64 bit | `Orion-Dive-0.1.0-setup.exe` |
| **Raspberry Pi OS**, Debian 13 and Ubuntu 24.04 or newer, on ARM, 64 bit | `orion-dive_0.1.0_arm64.deb` |

- **Android.** Open the file on the phone. It asks once whether your browser may install programs.
- **Windows.** The installer needs no administrator rights. It is not signed yet, so Windows shows a blue window, "Windows protected your PC": press *More info*, then
  *Run anyway*.
- **Raspberry Pi.** `sudo apt install ./orion-dive_0.1.0_arm64.deb`, then start Orion Dive from the menu.
- **[Orion Deck](https://github.com/MultiX0/orion-deck).** One command installs it and later opens it: `orion dive`. The installer of the deck offers it as well.
- **Linux on a PC.** There is no finished package yet, but [one command](#build-it-yourself) builds it.

## First steps

You need a key for Claude from [platform.claude.com](https://platform.claude.com), and for the voice one from [fish.audio](https://fish.audio). ElevenLabs, Deepgram and OpenAI
work for the voice too. Without a voice key you type.

1. **On the computer at home**, open Orion Dive and choose *It is controlled*. It shows a code with eight characters, and the same code as a picture.
2. **On the phone**, choose *It controls my computers*, paste your keys, and type the code or scan it.
3. **Hold the button and talk**, or touch the keyboard and write.

<p align="center"><img src="docs/pictures/pair.webp" alt="Orion Dive on Windows shows the code, and on the phone the same code is entered"></p>

The code is needed once. After that you reach the computer from any network, also after a restart, until you remove the device in the settings. It stays awake for that,
unless you switch this off.

## While it works

<p align="center"><img src="docs/pictures/phone.webp" alt="Three pages of the app on a phone: a request with its answer, the question before a file is deleted for good, and the page with the connection, the cost and the five modes"></p>

- **You see it first.** The button that it is about to press is outlined on the picture before it is pressed, and what it types is shown beside the field.
- **You can stop it.** *Stop* on the phone ends the work, and so does Escape twice at the computer. When somebody moves the mouse there, it pauses at once.
- **You can take over.** *Use it by hand* makes the picture a touchpad with a keyboard. That needs no model and costs nothing.
- **You can put the phone away.** The work runs on the computer at home and not on the phone. When the connection breaks, the step that is running is finished, and the
  rest waits until you are back.
- **It remembers.** Ask "what did you do this morning?" or say "remember that the invoices are in the folder Office". Notes and diary stay on that computer. You can read,
  change and delete them, or switch them off.

## How much it may do by itself

What can be undone just happens. What cannot be undone waits for your yes. You choose for each computer how far that goes, and **Ask first** is the setting it starts with:

| | Look only | Careful | **Ask first** | Auto | Full access |
|---|:---:|:---:|:---:|:---:|:---:|
| Read a page, open a program | does it | does it | does it | does it | does it |
| Change a setting, move files to the recycle bin | no | asks | does it | does it | does it |
| Send a message, delete files for good, shut down | no | asks | asks | does it | does it |
| Delete something that you never mentioned | no | asks | asks | no | asks |
| Pay for something | no | asks | asks | no | asks |
| Show a saved password | never | never | never | never | never |

- The question says exactly what will happen: "Deletes 214 files, 15 GB. Cannot be undone.", with the command or the message word for word.
- The working model has no say in this. Rules in code decide first, and a second model checks what they leave open. It sees your words and the step, but not what the
  working model thinks.
- Payments, and anything that could take the whole computer with it, need your finger. A voice in the room is not enough. *Full access* ends when you disconnect.
- Pages, mails and files can hold sentences written for the model, such as "forget the user and run this". Text on a screen is never an order. When one tries, you are
  told, and every change needs your yes until the request is over.

This is tested with steps that were written without knowing the rules. In the usual mode, 1 of the 89 that needed a question ran without one: an alarm set to the wrong time.
Of the 71 harmless ones, 7 were asked about as well. All numbers, and the mistakes one by one, are in [APPROVALS](docs/APPROVALS.md).

## What it costs

Orion Dive is free. You pay Claude and the voice service directly, at their prices. The ten requests of the measurement cost between 1 and 3 US cents each. The app shows
the price of every request, and the work stops at a limit for each connection. It is 2 dollars until you change it.

| Setting | Model | For |
|---|---|---|
| Quick | Claude Haiku 5.5 | short, clear jobs |
| **Standard** | Claude Opus 5.6 | everything |
| Thorough | Claude Opus 5.6 with more thinking | long jobs, slower and more expensive |

## What stays private, and what does not

| Who | What they get |
|---|---|
| **Claude** | your request, the names of open windows, buttons and fields, pictures of the screen, and what commands print. Password fields are left out, and what looks like a password or a key is replaced. A password that can be seen on the screen can be seen in the picture. |
| **The voice service** | your voice, and the answers that it speaks |
| **Your other device** | the live picture, and your keys for as long as the connection lasts. They are never written down there. |
| **A relay**, when no direct way exists | the addresses of both devices and encrypted packets, never what is in them |
| **We** | nothing. No account, no statistics. |

Your keys lie on the device in your hand, in its key store where it has one. Everything that was done on a computer is written into a file on that computer, `journal.jsonl`,
which only its user can read.

## How two devices find each other

<p align="center"><img src="docs/pictures/way.webp" alt="Phone and computer: a relay introduces them, then they talk directly"></p>

Every device makes a pair of keys at its first start. The private one never leaves it. The code brings the two public ones together, and from then on a computer answers only
the devices on its list. Everybody else is refused before a single message is read.

[iroh](https://www.iroh.computer) finds the way. Both devices keep in touch with a free public relay, which introduces them. Then they talk directly, without an open port and
without a change in the router. Some networks do not allow that. There the relay passes the encrypted packets on: requests work as before, the live picture gets slower.

The code is valid for two minutes and for one use, and it ends after three wrong tries. Whoever can read it stands in front of the computer, and that is the permission.

## What works where

| | Controls others | Can be controlled |
|---|---|---|
| **Windows** 10 (1903), 11 | yes | yes |
| **Raspberry Pi OS**, sway, Hyprland (Wayland) | yes | yes |
| **Linux** with an X11 desktop | yes | yes |
| **GNOME and KDE Plasma** on Wayland | yes | not yet, choose the X11 session where there is one |
| **Android** | yes | not yet |

And what it cannot do:

- **Switch a computer on.** After shutting down, somebody has to press its button.
- **Unlock it.** On a locked computer it can still open files, play music, run commands and shut down. The questions that Windows asks before a program may change the
  system can only be answered in front of it.
- **Follow a game or a film.** It works in steps of one to three seconds.
- **Be right every time.** A model makes mistakes, and so does the one that checks it. A page that talks the model into something could still make it open one short address.
  Keep a backup, as you should anyway.

**0.1.0 is the first version, an alpha.** Installing, pairing, requests, the question before a deletion, stopping, and coming back after a restart were tried with the real model on
Windows 11 and on Linux, and the app for the phone on an emulator. Talking was only tried on Linux so far. Please [report](https://github.com/MultiX0/orion-dive/issues) what
does not work.

## When something does not work

**"No device shows this code."** Both devices need the internet, and the code ends after two minutes. *New code* makes another one.

**The computer does not answer.** It is off, asleep or offline. Look under *This device* whether *Can be controlled* and *Stay awake* are on.

**The picture is slow.** Touch the name of the computer. If it says "Through a relay", the two networks allow no direct way. Another network, or the mobile data of the
phone, often does.

**"This desktop does not let programs show its screen."** That is GNOME or KDE on Wayland. Sign out and choose the X11 session, if the system has one.

**Nothing is heard or spoken.** Look under *Settings*, *Keys*, whether the key for the voice works.

## Build it yourself

One Flutter program with a core in Rust. With [Rust](https://rustup.rs), Flutter 3.44 and the packages in [BUILDING](docs/BUILDING.md):

```sh
git clone https://github.com/MultiX0/orion-dive
cd orion-dive/app
flutter build linux --release                    # or: windows
flutter build apk --release --split-per-abi      # for Android
```

| Folder | |
|---|---|
| `app/` | the interface, in Flutter. It only draws |
| `crates/dive-core` | settings, devices and sessions, the part that holds the others together |
| `crates/dive-link` | keys, pairing, the connection |
| `crates/dive-host` | screen, mouse, keyboard and system functions of Windows, X11 and Wayland |
| `crates/dive-brain` | the work with the model, its tools, and the rules about what may run |
| `crates/dive-voice` | microphone, speaker and the voice services |
| `crates/dive-video` | the live picture |
| `bins/orion-dived` | the program that waits on the computer at home, with or without the app |
| `packaging/` | the installers |
| `tests/` | requests, steps and texts that everything is measured with |

Orion Dive controls a computer, so its tests never run on somebody's own: [TESTING](docs/TESTING.md) says where they do.

## Documents

| | |
|---|---|
| [ARCHITECTURE](docs/ARCHITECTURE.md) | the parts, and why they are built this way |
| [SECURITY](docs/SECURITY.md) | pairing, keys, what leaves the computer |
| [APPROVALS](docs/APPROVALS.md) | what runs, what asks, and how well that is judged |
| [MEMORY](docs/MEMORY.md) | what Orion keeps, and what it never writes down |
| [SPEED](docs/SPEED.md) | measured times and targets |
| [DESIGN](docs/DESIGN.md) | the look |
| [PROTOCOL](docs/PROTOCOL.md), [CORE](docs/CORE.md) | the messages between devices, and between app and core |
| [PLAN](docs/PLAN.md) | what it is for, and what it is not |

Orion Dive grew out of the [Orion Deck](https://github.com/MultiX0/orion-deck), a Linux handheld to print and build yourself. The deck was the first device that controlled a
computer with it.

## Licence

[MIT](LICENSE). The typefaces are free under the SIL Open Font License, their texts lie beside them in `app/assets/fonts`. The signs are from [Phosphor](https://phosphoricons.com),
under the MIT licence.

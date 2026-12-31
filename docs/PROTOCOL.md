# Protocol, version 1

ALPN `orion-dive/1`. Messages are MessagePack maps with a `t` field, each with its length in front (4 bytes, big endian, at most 1 MiB).
Unknown fields are ignored and unknown messages are skipped, so a newer device can talk to an older one.
The definitions are in `crates/dive-proto/src/lib.rs`.

## Channels of one connection

| Channel | Direction | Content |
|---|---|---|
| Control, the first two-way stream, opened by the controller | both | messages below |
| Video, one-way streams | host to controller | pictures, each with a small header |
| Datagrams | both | `Quick`: pointer positions, newest wins |

The controller begins the control stream with a message of length 0. It says nothing and only shows the stream to the host, so that the host can
speak first too. A quick message is dropped when its `n` is less than 64 behind the newest one of its kind. A larger step back is a new count.

A host that does not allow a device closes the connection with the word `refused` before it reads anything. Other words are up to the program,
and what was sent before them still arrives. Both sides ask a quiet line for a sign of life every second. When nothing at all has come
for 4 to 4.5 seconds, the line is dead. A message whose lists and maps lie more than 32 deep in each other counts as unreadable and is skipped.

## Controller to host

| `t` | Fields | |
|---|---|---|
| `hello` | `v, name, os, epoch, seen, look?` | first message, within five seconds; `epoch` and `seen` as below. With `look` the user only sees this computer among others and has not opened it. He has with the first message that is not `view`, `got`, `stop`, `drop` or a `memory` that only asks for the `list`, so the controller holds back `mode` and `keys` until then |
| `keys` | `claude?, model, effort, limit_usd` | kept in memory only. A task that has waited for this controller goes on after them, and without a key it ends |
| `ask` | `id, text, early` | a request in words; with `early` the host may think but not act. What comes during a task is given to that task, always the oldest first |
| `go` | `id` | the early request is certain. `ask` with the same `id` and the whole text says the same, also to a host that has dropped the early one meanwhile. The app does that |
| `drop` | `id` | the request is withdrawn, or ended when it runs already. A task that was given it hears that it no longer counts |
| `answer` | `id, yes, session` | reply to `confirm` |
| `mode` | `mode` | `look, careful, ask, auto, full`; the host begins with `ask`. After a short break the last one still holds, except `full`, which ends with the connection |
| `soon` | | the user begins to speak or type, the host gets ready |
| `stop` | | ends the task and everything that waits |
| `resume` | | goes on after `paused`, as a new `ask` does too |
| `view` | `on, max_w, max_h, fps` | starts, changes or stops the video |
| `got` | `n` | newest picture that arrived, for the pace |
| `memory` | `what, n?, text?, on?` | reads or changes what this computer remembers, see [MEMORY.md](MEMORY.md): `list, write, delete, switch, clear` |
| `input` | `kind, …` | the user's own hands: `move, down, up, scroll, text, key`; coordinates from 0 to 1 |

## Host to controller

| `t` | Fields | |
|---|---|---|
| `welcome` | `v, name, os, w, h, view_only, epoch` | |
| `heard` | `id` | the request has arrived and is certain |
| `state` | `id, phase` | the request that is being carried out and what it is at: idle, looking, thinking, acting, asking, paused, done, failed |
| `taken` | `id, into` | a request that came while another one was running was given to that one, or has ended with it |
| `say` | `id, text, end` | the answer, in pieces |
| `mark` | `kind, x, y, w, h, text` | target, move, press, type, scroll |
| `blind` | `n, why` | there are no pictures after the one with this number: `locked`, `asks` (a protected question of the system) or `other`. The next picture ends it. It is not repeated after a break |
| `did` | `id, deed, name, detail, ok, refused` | a step and its result; the controller puts it into words. `refused` when it was not allowed and did not happen |
| `job` | `id, parts [{what, state}]` | the parts of a longer request and how far each is: open, doing, done. Always the whole list |
| `value` | `label, number, unit, part` | a figure to show large |
| `confirm` | `id, deed, name, detail, at?, effect?, undo?, critical, unasked, tricked?, files?, session` | needs a yes, the fields are explained in CORE.md |
| `settled` | `id, yes` | the question is over |
| `cost` | `usd_task, usd_total, limit_usd` | |
| `memory` | `on, notes [{n, at, text, by}], requests, since?, refused?` | after `memory`, and when a note comes, changes or goes. `refused` says why a note was not written: `secret, long, full`. Never to a device that may only watch |
| `forgotten` | | everything that this computer remembered is gone, by the order of this device. So the device deletes its own list of earlier requests here too |
| `trouble` | `id, what, detail` | the request failed |

## Pictures

H.264, constrained baseline, one access unit per message. The header is 13 bytes: number (4), flags (1, bit 0 = can be decoded without
earlier pictures), width (2), height (2), length (4), all big endian. A picture has at most 8 MiB.

All one-way streams, read in the order in which they were opened, are one row of bytes with picture after picture. The host may begin a new stream
anywhere in this row, and it does so often, because the transport confirms whole streams: the host then knows without a message how much is under way.
At most 64 streams are open at a time and none is longer than 56 KiB. That is less than the 4 MiB that a device takes in unread, so control messages
get through when nobody reads the pictures. The host gives the next bytes to the transport when they fit into the congestion window. When everything
has come more than 60 ms late for a while, data is waiting somewhere on the way, and the host keeps only as much under way as the line carries in the
shortest round trip and 40 ms. When doing so twice does not help, it lets everything arrive and sends one small piece alone. If that is as fast as
ever, the pictures themselves were in the way and the host keeps to the smaller amount. Otherwise somebody else fills the line or the way has become
longer: the time of the piece is the new shortest round trip, the host sends as much as before, and only the delay that the pictures add themselves is
kept small.

What this gives in the simulation (`crates/dive-link/src/tests/pace.rs`, pictures every 33 ms or as fast as the line takes them; round trips without
load; the age counts from the taking of the picture to its arrival, "at best" is a picture that has the line for itself):

| Line | Size of a picture | Age, middle | At best | Part of the line used |
|---|---|---|---|---|
| 50 Mbit/s, 20 ms, more than enough | 40 kB | 16 ms | 16 ms | 19%, all that is needed |
| 50 Mbit/s, 20 ms, full | 400 kB | 127 ms | 74 ms | 100% |
| 1 Mbit/s, 120 ms, any amount waits in front of it | 5 kB | 159 ms | 100 ms | 100% |
| the same | 20 kB | 282 ms | 220 ms | 100% |
| 10 Mbit/s, 40 ms, breaks down to 0.5: the first 5 s | 40 kB | 1272 ms | 660 ms | all |
| the same, afterwards | 40 kB | 703 ms | 660 ms | 100% |
| the same, 2 s after it came back | 40 kB | 52 ms | 52 ms | 97%, all that is needed |
| 10 Mbit/s, 40 ms, a download keeps 50 ms waiting | 40 kB | 207 ms | 52 ms | 42% |
| 10 Mbit/s, 40 ms, a download keeps 200 ms waiting | 40 kB | 434 ms | 52 ms | 38% |
| the same, 3 s after the download | 40 kB | 52 ms | 52 ms | 97%, all that is needed |
| 10 Mbit/s, 40 ms, radio adds up to 30 ms | 40 kB | 69 ms | 52 ms | 97%, all that is needed |

The host never sends a picture that it has already compressed late. It looks at the newest `got` before it takes the next picture and
waits when too many are on the way, so a slow line lowers the rate and not the freshness. After a loss it starts with a full picture.

## Pairing

ALPN `orion-dive-pair/1`. The code has 8 characters from `23456789ABCDEFGHJKLMNPQRSTUVWXYZ` (40 bits), written as `K7QF-2MXD`.

1. Both sides compute `argon2id(code, "orion-dive pair 1")`, version 0x13, with 19456 KiB, 2 rounds and 1 lane, 64 bytes long. The first 32 are
   the secret key of the pairing, the last 32 the proof key.
2. The host listens under that key pair for two minutes. The controller derives the same public key and connects to it, so it knows that the
   other end holds the code.
3. The controller opens a two-way stream and sends one message in the form of the control messages, at most 4 KiB: `card` (`id, name, os`) and
   `proof`, which is `blake3(proof key, "controller", own id, public key of the pairing)`, keyed, with ids as 32 bytes. The host checks it, which
   shows that the controller knows the code and not only the public key. The id in the card must be the one that the connection has proven. The host
   answers in the same form with `blake3(proof key, "host", id of the controller, own id)`.
4. Both store the other's card. The code is used up. Three wrong proofs also end it. The host closes with `wrong code`, or with `expired` when the
   code is used, withdrawn or older than two minutes. It keeps saying so for a minute and then goes away. In this time the device
   that has used the code may ask again if the answer was lost on its way. When it has the answer it closes with `done`.

The lookup service sees the public key of a pairing, and whoever has it can try codes against it at home. Every try writes 38 MiB of memory and reads
twice as much, so a graphics card that moves 1 TB per second makes fewer than 10,000 in a second, and half of all codes within the two minutes would
take about 500,000 such cards. Later the code is worth nothing.

The same code is in the QR picture as `orion-dive://pair/K7QF2MXD`. When such a link is opened from outside, the program shows the code and waits for
a press before it sends anything.

## Order and loss

Control messages arrive in order. A break in the connection loses nothing: both sides count the messages from host to controller, without
`welcome`, `mark` and `blind`. The controller tells its count in `hello`, and the host, which keeps the last 400 for each device, sends the rest again,
also when another one was there meanwhile. The count belongs to an `epoch`, which the host gives with `welcome`. When the controller comes with another
one, or has missed more than the host has kept, a new epoch begins with everything that was kept, the current `state` and an open `confirm`.

A controller that opens the host has no epoch yet. It says how many milliseconds ago the user has opened it, or has asked it for something, and as `seen`
a number of this opening. Then it hears only the `state` and an open `confirm`, and nothing of the past. When it comes with the same number again,
the line broke before the first `welcome` got through, and everything since then is sent again. A real epoch is a time in milliseconds since 1970, so
the two cannot be mixed up.

The controller repeats every request for which it has not seen `heard`. The host carries out each one once and only says `heard` again. When it no longer
has what came after that, the `state` follows. A request that has waited 20 seconds without a connection is dropped and never sent any more, because
by then the user has done something else.

A line can be dead for some seconds before anybody knows, and what is said in that time is lost. So the controller says `stop`, `resume` and `answer`
once more at the beginning of the next connection, when they were given without a line or in the last 15 seconds of the old one. A `stop` comes back
as a `drop` for every request that it was meant for, and as itself only when there is no newer request that it could hit. After a request that waited
too long comes a `drop` as well, because the host may have got it.

The order at the beginning is `hello`, `mode`, these orders, `keys`, `view`, requests. All of this was said before the user could see what has happened
in the break. So in the first second neither `resume` nor a request lifts a pause that the controller had not heard of, and a request does not answer
such a `confirm`. When the connection is lost, a task finishes its current step, waits up to two minutes for the same controller, and then ends. What
was to come after it waits as well. It goes on when the `keys` arrive, and not before, so that an order from the break still finds it waiting. A
controller that comes back later hears the end of a task that was done by then. Otherwise the last word is the `state` `idle`. This tells it that what
it had asked for has ended without a result.

The number of a `confirm` never comes twice, also not after a restart of the host, so an `answer` that is late cannot reach another question.

One device controls a host at a time. A second one that opens it takes over and the first is told so, except that a device that may only watch never
pushes out one that works, nor one that the host still waits for: it hears `busy`. Neither does a device that comes back by itself, nor one that gets
through only after the user has turned to the other one, by opening it or with a request: both hear `taken over`. The host closes a connection with one
of these words, after which the controller does not try again: `taken over`, `busy`, `removed`, `refused`. After other words it does: `again` when its
rights have changed, and `later` when it may only watch and a pairing code is on the screen that it would see.

A device that said `look` pushes out nobody and hears `busy` when somebody is there. Every other one takes its place, also one that comes back by itself,
and finds everything as it was: the host waits for the last device just as long as if nobody had looked. When the one that looks finds a task of its own
there, its user has turned to this computer.

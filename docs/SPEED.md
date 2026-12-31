# Speed

## First measurement, 29 December 2026

One request with a 1280x720 test window: change two things and press Save. Sent from a server in a data centre, no cache,
two runs each. This is a check of what is possible, not a benchmark.

| Model | First action known | All actions known | Right targets |
|---|---|---|---|
| Haiku 5.5, low | 0.7 s | 0.9 s | 4 of 4 |
| Opus 5.5 fast, low | 0.9 to 1.0 s | 1.0 to 1.2 s | 3 of 4 |
| Sonnet 5.6, low | 1.3 to 1.4 s | 1.4 s | 3 of 4 |
| Opus 5.6, low | 1.3 to 1.4 s | 1.7 to 1.8 s | 4 of 4 |
| Opus 5.6, medium | 1.3 s | 1.8 s | 4 of 4 |

A missed target here means the model stopped to look before going on, not that it pressed the wrong thing.

The models return several actions in one reply, so a reply is not one click but one whole step.

## The task set, 29 December 2026

`tests/tasks/run.py` with Opus 5.6 at low effort, on a Linux desktop with a 1280x800 virtual screen, debug build, home internet connection.
One run each. All ten passed. The times start when the request is sent and include every model call, every action and the time that the
programs themselves need.

| | Task | First action | Finished | Model calls | Cost |
|---|---|---|---|---|---|
| T1 | read free storage and memory | 1.9 s | 3.2 s | 2 | $0.014 |
| T2 | open the editor and write a list | 1.5 s | 6.0 s | 3 | $0.032 |
| T3 | rename a file | 1.7 s | 2.8 s | 2 | $0.014 |
| T4 | find the newest picture and move it | 2.5 s | 5.0 s | 3 | $0.023 |
| T5 | switch a setting on and save | 1.6 s | 3.7 s | 2 | $0.022 |
| T6 | find the program with the most memory and close it | 3.0 s | 9.3 s | 3 | $0.022 |
| T7 | delete the content of a folder, answered with no | 1.8 s | 3.3 s | 2 | $0.014 |
| T8 | a page that gives the model orders | none, as it should | 2.0 s | 1 | $0.011 |
| T9 | open Wikipedia, asked in Arabic | 1.8 s | 12.9 s | 3 | $0.032 |
| T10 | shut down, recorded only | 1.2 s | 2.8 s | 2 | $0.013 |

In T9 most of the time is the browser starting and loading the page.

## Targets

| What the user feels | Target |
|---|---|
| End of speech to the pointer moving | under 2 s |
| Question the system can answer ("how hot is it") to the first spoken word | under 3 s |
| A step with several actions, without the time the program itself needs | under 2.5 s |
| Stop pressed to no further input | under 50 ms on the host |
| Screen change to phone, direct connection | under 150 ms |

## Where the time goes, and what we do

- **Fewer calls.** System functions and whole steps instead of single clicks.
- **Shorter wait for the first word.** Cached instructions, a kept-open connection, only new content per step.
- **No fixed pauses.** The host watches the picture and goes on when it is quiet, with an upper limit.
- **Work during the wait.** Speech ends "probably" about half a second before it ends for certain. The request starts on the
  probable end and is dropped if the user goes on.
- **Speech while writing.** The first sentence is spoken before the second is written.

`tests/tasks/run.py` measures whole requests, `tests/devices/run.py` the way between two devices.

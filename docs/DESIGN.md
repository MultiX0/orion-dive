# Design

The app looks like the Orion desktop: near black, starlight blue, the four-point star, and the Bow, the layered waves along
the bottom. The voice is drawn with those waves.

## Principles

1. **The computer is the picture.** The remote screen is the largest thing in every layout. Nothing covers what the model is
   working on.
2. **What is being said now is the largest text.** On the handheld it is the only one, the earlier requests are one swipe away. A phone held
   upright has the room for the whole conversation, so it stays there, and the newest answer is the large one.
3. **Quiet controls.** Talk, type, stop. Everything else is behind the device's name.
4. **Plain type first.** Values are large numerals on the background with a thin line under them. Only rows that can be pressed stand together on a
   surface.

## Tokens

| | |
|---|---|
| Background | `#09090B`, with a soft blue light `#345678` at 34 percent, upper right |
| Text | `#F4F4F5` |
| Second text | `#A3A3AD` |
| Accent, the user's words, the model's marks | `#A8CCD8` |
| Good | `#9DD6B0` |
| Waves, back to front | `#13233A` to `#3D648A`, `#1D3957` to `#6496B6`, `#2F5B80` to `#A8CCD8` |
| Display and numerals | Orion Display |
| Interface | Orion Sans 500 and 600 |
| Arabic | IBM Plex Sans Arabic 500, 600, 700 |
| Commands | Orion Mono |

Spacing in steps of 4. Touch targets at least 44 points. Corners 14 on the remote screen, nothing else is boxed. The upright phone has a few
values of its own, they are below.

## Motion

Entrances ease out with `cubic(0.16, 1, 0.3, 1)`, moves use `cubic(0.65, 0, 0.35, 1)`, dragged things use springs. A change of colour takes 180 ms,
something small that comes 280, something that goes from one place to another 460. Words rise 9 points as they are spoken. The waves start in the middle and run outwards with the sound. With reduced motion on, the waves
stay still and words only fade.

## What the model is doing, drawn on the remote screen

- **Target:** the outline of the control it will press, in the accent colour, before it is pressed. The rest dims slightly.
- **Pointer:** a second pointer in the accent colour that travels to the target. The real pointer is not hidden.
- **Press:** one ring, 300 ms.
- **Typing:** the text appears beside the field as it is typed, dots for passwords.
- **System functions:** they have no place on the screen, so the command and its result appear in the line under the picture.

These marks are drawn by the controller from messages, not burnt into the video. They stay sharp and can be turned off.

## Questions

A question takes the place of the values and of the spoken line, never of the picture: the user has to see what it is about.

- **The first line is the step itself** in plain words with its object, "Delete these 214 files?", not "Are you sure?".
- **Then the reasons, the worst first:** a text that tried to give orders, what is at stake, how much is lost and whether it can come back, what
  goes beyond the request. The worst ones stand in the text colour, the others in the second one. There is no warning colour and no sign: a colour
  that is seen every day stops meaning something. The upright phone has one for what cannot be undone, and uses it for nothing else.
- **Then what would run or go out, word for word:** the command, the message, the paths.
- **"No" is the easier answer.** It is under the thumb, has the focus, and is what Escape and closing the window mean. The answers take no key and no
  finger in the first moment, so that nothing is confirmed by accident.
- The yes says what it does: "Send", "Shut down", "Delete". "Yes, and don't ask again" appears only where it is offered.
- When a spoken yes is not enough, the button to press pulses slowly.

## Modes

The mode stands beside the state of the computer, in the second text colour, on every layout. Full access stands in the accent colour as long as it lasts.
One tap opens the five modes with one sentence each. Giving full access is a question of its own, and so is a freer mode that was asked for aloud.

## Layouts

- **Deck, 800x480:** picture on the left, device name, state and values on the right, the spoken line under both, waves at the
  bottom. This is the screen from the film.
- **Phone, upright:** picture on top, the conversation below it, one bar for the thumb. The next chapter is about it.
- **Phone, on its side:** picture fills the screen, the spoken line lies over the lower edge, controls hide.
- **Desktop:** picture in the middle, history on one side when opened.

Right-to-left is a full layout, not only the text. The language of the line decides its direction. The picture of the computer, the water and the
logo are never mirrored.

## The upright phone

A computer screen is wide and a phone is tall. The whole picture across a phone makes the text of a window 3 points high, and going close enough to
read the switch pushes its label off the screen. But most of a window is empty between the word on the left and the switch on the right. So the phone
**folds that emptiness away**.

**The fold.** At rest the whole picture is shown. When Orion works on a control, the picture comes close, the columns around the control that hold
nothing are taken out, and both halves slide together in one movement of 460 ms. The label, the switch and Orion's mark can then be read at 13 points,
at arm's length. A soft shadow with a fine line shows where something is folded. The small map in the header shows which parts of the screen are
visible, and one touch on it brings the whole picture back.

- The columns are found in the pixels: a column is empty when no pixel in the visible rows differs from its left neighbour. Nothing is squeezed and
  nothing is covered, so a finger on the picture lands on the pixel that is seen there.
- The picture rests at least 1.2 seconds and does not move when the next control is already visible. When something new appears in a folded place, it opens.
- Text over the full width, a web page or code, cannot be folded. There the picture only comes closer. Turning the phone gives the full screen.
- The row that Orion works on stays bright, the rest of the window goes into the shade.

**The computer is the lamp in the room.** Its picture throws its own colours on the dark wall behind it. The light goes down while the user talks, and it
turns warm before something that cannot be undone. That is the only warning colour there is.

**The conversation.** The user's words stand in a bubble, Orion's without one, with the star. What was done is one quiet line, "3 steps, 11 seconds",
which opens into the steps. Where a result can be seen, a cut from the picture stays in the conversation as proof. These cuts are kept in memory only
and are gone with the session. While Orion works, the header says which step of how many it is, as far as that is known.

**The bar.** Hold to talk, let go to send, slide to the cross to throw it away. A short touch keeps the microphone open. While the user talks his words are the
largest thing on the screen, and the water rises under them.

**A white button always means that nothing more happens.** "Stop" and "No" are the only white ones, and they lie in the same place, under the thumb. Stop works
when the finger touches it, not when it leaves.

**Deleting is a slide.** Holding already means talking, so what cannot be undone, pays or needs a finger is confirmed by a slide with its own verb. The sheet
takes no touch in its first 600 ms, and pulling it down means no.

| | |
|---|---|
| Surfaces: group, bubble, switch that is off, line between rows | `#BED8E8` at 7.5, 12, 17 and 11 percent |
| Sheet, bar | `#15181B`, `#1B1F23` |
| Third text, words that are still to be spoken | `#9696A1`, `#868C93` |
| Warm, only before something final | `#F0A184` |
| Sizes and lines | 36/44, 25/32, 19/24, 17/24, 15/20, 14/19, 13/18 |
| Corners of what belongs to the computer | picture 10, cut 8, row 7, small screens 5 |
| Corners of what a finger touches | half of its height; sheets 28, groups and bubbles 22 |
| Edges | surfaces 12, text 20 |

The larger Latin letters are, the closer they stand: 1 percent at 17, 2 at 25, 3 at 36. Arabic letters are joined and never moved. The signs are Phosphor icons,
made into a font by `app/tool/icons.py`.

## Landing page

One page, and the page is a dive: words, phone and computer stand above the water, the rest lies below it. The first view
plays a session once, on the phone and on the computer at the same moment, and the water moves with the voices. Going down, the
water rises over both devices and gets darker. Without motion the page shows the end of every session.

Then one request second by second, moved by the scrolling, the computer by hand, the questions with the five modes, pairing, the
same picture as the phone and as the relay sees it (encrypted in the browser of the visitor), the Orion Deck, what leaves the house
and what it costs, and the downloads. Each section has one movement. The pictures come from the running program, the numbers from our own measurements, with
a link to the method.

English and Arabic come from one template and are plain files. Nothing on the page comes from another server.

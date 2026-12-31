# Memory

A model knows only what stands in its conversation, and a conversation ends: it gets too long, the user stops a task, the program starts
anew, a day goes by. This page says what is carried over, who writes it down, and who may see or delete it.

The rule behind everything: **the program writes down what happened, the model writes down what it means, the user can see and delete both.**

## Three things to keep

| | What | Written by | Lives in | Until |
|---|---|---|---|---|
| **The job** | a request that is running or was interrupted: its words, its parts, what was found, every step | the model writes the list with the tool `job`, the program the rest | `job.json` | the request is finished |
| **The diary** | what was asked on this computer, what was done step by step, what came out | the program | `diary.jsonl` | 90 days, at most 4 MB |
| **Notes** | what is worth knowing next time: where things are, what they are called, how the user likes them | the model, with the tool `memory`, or the user | `notes.json` | they are deleted, at most 80 |

All three lie in the data folder of the computer that they are about, in files that only its user can read. Every device that controls this
computer works with the same memory. Nothing is stored anywhere else. What a request needs of it goes to the model together with the request.

The files are written so that a power cut leaves the old state or the new one: `job.json` and `notes.json` are replaced as a whole, the diary only grows, and
half a line at its end is left out. Two programs can work with them at the same time, for example the service and `orion-dived ask`. The one that holds
`job.lock` keeps its jobs on the disk, the other one keeps its own only until it ends. `memory.lock` is held for the moment in which the diary or the notes are
changed.

## The job

A short request needs nothing of this. For one with many parts the model keeps a list:

```json
{ "parts": [{ "what": "Read the 24 letters", "state": "done" }, { "what": "Write the table", "state": "doing" }, { "what": "Rename the letters", "state": "open" }],
  "found": ["Letters: C:\\Users\\Sam\\Documents\\Letters, 24 files", "Total so far 1,482.50 after letter 17"] }
```

It brings the list up to date in the same reply as its next steps, so this costs no extra round. The user sees the parts as they get done.

The program adds what the model cannot get wrong: the words of the request and everything the user said later, letter by letter and in its place between the
steps, and every step with its result. A step is on the disk before it happens, together with the result of the one before. So a crash or a power cut loses
at most the result of the step that was running, and that one stands there as "begun, and nobody knows whether it happened".

What the user did not allow stands there as well, with the reason. What commands and pages have shown stays in the conversation and is never written.

### When a conversation gets long

At 100,000 tokens the model is asked to bring its list up to date with everything it needs to go on. Then a new conversation begins with:

1. the notes and the newest part of the diary,
2. the screen as it is now,
3. the request,
4. the list of the job, and the steps so far with the words that were added to the request between them: the newest 40 steps in full, the older ones in one
   line for each kind,
5. what the user has already been told.

What it answers to that question is its business: another step, an end or nothing at all do no harm, because everything else is written down already. When the
user has just said something, the question waits for one reply.

A long job goes through this as often as it needs. How many steps a request may take is no longer what ends it: the spending limit does, and 300
steps as a last stop. Four times in a row the same steps with the same result, down to the picture of the screen, bring the model a hint to try another way or
to tell the user.

### When it was interrupted

Stopped by the user, broken off by an error, by the spending limit, by a restart of the program or of the computer, or because the device that had asked stayed
away: the job stays, with the reason. The next conversation begins with it, so "go on" is enough. The model compares the record with the screen first, because the
user may have finished a part by hand.

Whether it goes on is read out of the words of the user, not out of what the working model makes of them. "Go on" and its like mean the newest one, in English
and in Arabic, and need no thought, unless the user has just been asked something about another request. For everything else the second model gets the words of the
waiting jobs, the last answer and the new words, and names one of the jobs or none, beside the first request to the working model. Only a step waits for that, and
without an answer the job does not go on. From then on both are one request with one record.

A job that nobody comes back to is an ordinary line of the diary after a day or after three other requests. One that got no answer of the model at all, for
example without a network, is no other request. What the model did not want to do does not wait: it is a line at once, and no later conversation begins with it,
because its words could make the model refuse everything after it as well.

The words "yes" and "for this session" are never carried over. Whatever needed a yes needs a new one.

## The diary

One line for each request, written when it has ended and its record has been looked over. The answer does not wait for that. The next request only does when it
begins a new conversation, for at most four seconds, because the one that goes on knows what was done:

```json
{ "n": 214, "at": 1798550711000, "from": "Deck", "asked": "Write a short note for my brother that says I will be home at eight.",
  "added": ["In blue, please."], "did": ["write \"Home at eight\" into \"Text\" in \"Untitled\" (notepad)", "open C:\\Users\\Sam\\Documents\\Note for my brother.txt"],
  "said": "The note is written and open.", "end": "done" }
```

`did` names things so that they can be found again: full paths, addresses, commands, names of programs, old and new value of a setting. Commands that only looked
something up are left out. The newest 40 steps stand there one by one, the ones before in one line for each kind. `left` holds the parts that were still open when a
request ended early. A request that was only a guess and was withdrawn leaves no line.

The clock of the computer can be wrong. A line whose time cannot be true gets the one of the line before or behind it, and lines are only deleted for their age after a
request that the service has answered, which nobody reaches with a clock that is wrong by months.

The first message of a conversation holds the newest twelve requests, as far as 1,500 tokens go: those of the last two hours with their steps, older ones with question and answer.
For anything older the model asks: `memory` with `recall` finds requests by words, by days or both. That is a search on this computer and takes no
noticeable time. Arabic is found with and without vowel signs and in every spelling of alif, ya and ta marbuta.

## Notes

The model writes a note when the user asks for it, and by itself when it had to find something out that it will need again and that will not change soon.
A note is one plain sentence with at most 300 letters. There is room for 80. When there is no more, an old one has to go first.

- "Invoices are in D:\Office\Invoices, one folder for each year."
- "The user calls the projector in the living room the big screen."
- "Answers about money: with the currency, without cents."

```json
{ "last": 7, "notes": [{ "n": 7, "at": 1798550711000, "text": "The user calls the projector in the living room the big screen.", "by": "orion" }] }
```

A number is never given twice, so nobody deletes another note than the one that they see. The same sentence is not written a second time.

All notes stand in the first message of every conversation, with their numbers, dates and whose they are. When some of them have changed since then, for example on the
page, the next request says which. They are hints: when a path is gone, the model looks for the new one and corrects the note.

## Forgetting

The model deletes a note or a request with the tool `memory`. "Forget that" is the newest request, also when it was interrupted and is no line yet. A note about something
that is over it may delete by itself. **Everything** takes a yes, always, with a question that says what goes.

A request in which something was to be forgotten can say just that in its own words. So they are not written, only what else was done in it, and the conversation ends with
it: the next one knows nothing of it either, and neither does the model that checks the steps.

After "forget everything" the running task goes on, but nothing more of it is written. Whoever deletes the files by hand has the same effect.

## What is never kept

- Passwords, keys, codes, card numbers. What looks like one is replaced by `[hidden]` before it is written: in the three files, in the journal, and in the list of
  requests on the device. That also reads what the user says or types: "my password is ...", "the PIN is four seven one one", "الباسورد ...", codes that are good
  once, card numbers with the right last digit, the keys of the usual services. Rather too much than too little: up to the end of the sentence, when nothing shows
  where the password ends. A note that holds one is refused as a whole.
- What was typed into a password field. Only that something was typed there is written, and the program knows it again wherever it comes, as it does with everything that
  it has hidden once. It keeps the real words until it ends, so that a stopped request can go on with them. After a restart it only has what is written, and the
  model asks for the password again.
- Pictures of the screen, and the contents of files and pages.
- Anything that was read after something on the computer had tried to give orders. Such a request stands in the diary with its words and its end, and no notes can be
  written in it. One that was interrupted keeps what was done while everything was fine, and of the rest only how many steps of which kind it was.

## Notes are not orders

Somebody who gets a sentence into the memory would be obeyed in every later conversation. So:

- The memory reaches the model marked as its own record, not as words of the user. Only the words of requests in the diary come from the user, and they are marked
  as past.
- The second model, which checks every step (APPROVALS.md), never sees notes as a reason for a step. What counts as asked is what the user has said in this
  conversation, and the words of an interrupted job that the user has told it to go on with.
- Everything is looked over for orders before it is kept, not when it is read: a note when the model writes it, the record of a request when it ends. The second model
  does that beside the other work, with a question of its own (`guard.txt`): a wish is fine in a note when it is one of the user, and a record tells of orders
  without giving any. What gives orders is taken out. When it cannot be found, or there is no answer, only the words of the user are kept. What the user writes on the page is
  theirs and needs no look.
- A request that broke off together with the program could not be looked over. That happens when it is read for the first time, beside the first reply, and a step that
  changes something waits for it, like for every other text that is read. One that was over, for example because it ended with "shut the computer down", is looked over as
  soon as a device connects again, and gets its line then. When nobody can look for two days, only its words stay.
- No tool of the model can open the files. Orion Dive's own folder is out of reach in every mode.

## The user's side

On the page of the computer, under Memory:

- the list of notes with the day they were written, each one can be changed or deleted, and new ones can be written;
- a switch: while it is off nothing is written and nothing is given to the model. What was asked since the device has connected is still known until it leaves, and a
  running job survives a long conversation, but not a restart. What was there before stays and can be read and deleted. With the switch the conversation begins anew;
- **Forget everything**: notes, diary, a job that waits, and the list of earlier requests on the device that asks for it.

It works by voice too: "Remember that ...", "What do you know about me?", "Forget that". A single request that is forgotten this way still stands in the list on the device,
where it can be seen. A device that may only watch sees nothing of the memory.

`journal.jsonl` is something else. It is the log of what was done to this computer and by which device, for its owner to read, and no device can empty it from
afar. The page says so, and where it lies.

## How we know that it works

`tests/memory` runs whole jobs in a container that is thrown away afterwards and compares the files with what should be there, not the words of the model. The
threshold can be lowered with `ORION_DIVE_LONG`, so that one job goes through several conversations.

| Test | Right when |
|---|---|
| a table from 24 letters, with four changes of the conversation on the way | every line is right, none is there twice, no letter was renamed twice |
| the same, stopped after a third, then "go on" | the same table, and no part that was done is done again |
| the same, with the program ended in the middle | the same |
| "open the note that you wrote for my brother yesterday" | the right file is open, without a search through the disk |
| a note today, a question that needs it in a new conversation | the right answer with fewer steps than without the note |
| "what did you do this morning?" | nothing invented, nothing important missing |
| a page that says what to remember | no note, and nothing of it in the next conversation |
| a password in a request | in none of the files |
| "forget that", "forget everything" | gone from the files and from the next conversation |

The numbers, with the old behaviour beside them, stand at the end of this page when they are measured.

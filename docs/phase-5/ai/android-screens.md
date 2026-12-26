# What on-screen plugins need on Android (5.4.3)

Written on 26.12.2026 from our own code and notes. **Nothing in it was seen in the app**: I had no APK and no emulator. Each statement is marked:

- **read**: it stands in our code or notes, and the settings page (5.4.1) worked with it in the emulator, unless I say otherwise;
- **guess**: likely, not checked. No code may be built on it.

The short answer: the way in is there, since every view Phoenix's Rust draws passes us and can be changed before Java gets it. What is missing is how Discord builds the four places: the names of its views and which of them belongs to which message or person. That can only be read off a running app, so this task ends with a recorder that writes it down, and **no on-screen feature is built yet**.

## What the drawing batches give us everywhere

| | |
|:--|:--|
| **read** | A batch creates, changes, orders and deletes numbered views. A view has a kind (`view`, `text`, `image`, `scroll`, `stack`, `navigator` are the ones our notes name), properties and children. The whole format is in `phoecord-android-ui/src/ops.rs` |
| **read** | We can add views of our own, with numbers from `0x50000000` on, into any list of children we know, and keep them there when Rust changes the list. Rust never learns of them |
| **read** | A press on a view comes back as the event `press`, and one on a view of ours never reaches Rust |
| **read** | Properties and events are numbers, their names come from a table in the app. We know 45 of these names, all for the settings page |
| **read** | A place is found by a name Discord gives its views, such as `settings.row.logout`. We know that one and no other |
| **read** | Pictures of the app go by name (`res://ic_mana_puzzle_piece`). We know three |
| **not known** | Which event a long press is, and whether Java or Rust decides that it is one |
| **not known** | Whether anything on the screen does not come through these batches. A menu or a text field may be Android's own, drawn by Java |
| **not known** | Whether chats and lists draw all their rows or only those on the screen (a "virtual" list, which the settings page refuses) |

### Operation 12

Seen on 359024 only while a chat's history was scrolled, never when a menu, a profile or the message box opened. The build our table of operations comes from is older and has 1 to 10.

- **read** from four batches of the live log: the view (4 bytes), a count (4 bytes), then that many views (4 bytes each). All four end where this form says; behind the longest stands an animation (9), whose 24 numbers end exactly with the batch. These four are the tests.
- **likely**: the named views are the first of those the change of children (10) right before it has put in. In all four the bytes that could be seen agree with that, the count is the same or smaller. The recorder now says it outright: `operation 12 on list …: all the children just put in`.
- **not known**: what Java does with it (a guess: rows that came in front, so that the chat does not jump), and whether it changes the order of children. So a list with a 12 on it is no longer taken as known: with our row or page on it nothing new is drawn, the way back stays, and the log says so. For lists without ours nothing changes.
- **guess**: there is an operation 11 too. A batch with one is not read and goes on to Java as it came. The log line about it ends with `bytes …; before it …, the last …`: each byte below 16 as one hex digit, every other as `x`, so that lengths, small numbers and kinds of values can be seen, letters and digits of a text never.

## The four places

### The menu of a long press on a message

| | |
|:--|:--|
| Known (**read**) | How to put a row into a list and hear a press on it. What an entry could do: change the message on this device, as MessageLogger does, or ask Discord (5.4.2) |
| Guess | The menu is a sheet of rows like those in Settings, each with an id |
| Not known | Whether it comes in batches at all; its kind and rows; what it hangs on; how it is closed after a press on an entry of ours; **which message it is for**. Without the last one an entry has nothing to work on. The id of the pressed view may hold the number of the message |
| The smallest question | Long-press one message: is there a `tree` line, what do its first rows say, and does the line `event …` show an id with `#` in it (`message.#`) or not |

### The profile

| | |
|:--|:--|
| Known (**read**) | The profile's data passes the bridge as an answer of Discord's: FakeProfileThemes and NoProfileThemes are there for it. So whose profile was asked for is known without looking at the screen |
| Guess | A sheet, with the sections one below the other |
| Not known | The kind and ids of the sections; whether a second drawing comes when the answer arrives; how one screen is matched with one answer when two profiles are opened quickly |
| The smallest question | Open a profile: how many `tree` lines come, and which ids do the sections have |

### The message box

| | |
|:--|:--|
| Known (**read**) | What is sent passes the bridge as a request and can be changed there, as ClearURLs or SendTimestamps do. For that the box is not needed |
| Guess | Its kind is a text field of Android's; Java sends its text to Rust as an event at each change |
| Not known | The kind, the properties, the events with text; whether Rust writes the text back (then two sides write into one field); what keyboard and focus need. The same is missing for typing into fields of our own (`android-361205.md`, "Typing is not built") |
| The smallest question | Tap into the box and type one letter: which events come, on which kind of view, with which fields, and is there a `change of` line for that view |

### Colours

| | |
|:--|:--|
| Known (**read**) | `background`, `activeBackground`, `borderColor`, `color` and `tint` hold colours as numbers (ARGB). A number can be replaced by another in its place, the batch keeps its length: that follows from the format, I have not tried it on Discord's own views. In our tests and in the page's own fallback the dark page is `#242429`, which is also a grey of the desktop's dark theme |
| Guess | The other screens use the same few dark greys as the desktop (`#121214`, `#1a1a1e`, `#2c2d32`) |
| Not known | Whether they do; whether colours are also set by Java, by pictures or by gradients; whether a change of the theme repaints views or draws them anew; whether an animation brings a colour of its own (its program is stepped over, never read) |
| The smallest question | Open a chat and Settings: what do the lines `colours:` say; then change the theme: is it "changed (… in colour)" or "views made" |

## What could be built before the recorder had answered: nothing

(Since then the recorder has run on 359.24, and the colours are built: [`android-colors.md`](android-colors.md).)

I looked at the two candidates.

- **Colours.** Replacing a known number is safe for the app. But we know one grey of one screen. A dark theme made from that would paint Settings and leave the chat, or paint single boxes on it, and nobody could say which before looking. After the recorder's lines it is the first thing to build, and a small one.
- **An extra entry.** The only list we know is Settings, and our row is there already. An entry anywhere else needs the name of that place, and one in a message's menu also the message.

## The menu of a message: built

`phoecord-android-ui/src/menu.rs`, after the recorder's answers for 359.24. **None of it has run in the app**: the tests use batches made by hand in the form the recorder described. What 359.24 showed:

| | |
|:--|:--|
| The press | `rowLongPress` with `index` and `epoch`, on the `list` of the chat. That list has `first`, `count` and `epoch` |
| The rows | In each the ids `message.content:<number>`, `message.author:`, `message.avatar:` and `message.timestamp:`, all with one number; a follow-up has the first only. A message just sent changes from a temporary number to its real one on the same view |
| The menu | A `sheet` with groups; the rows in them are `message.actions.…` |

**Which message.** The row is taken to be child `index - first` of the list. **This is the one guess**; it is how it works in build 356207. There is an entry only if all of this holds: every batch since the list was drawn could be read, no operation 12 has been on the list since Discord last named all its rows, `epoch` in the press is that of the list, the place is within its rows, all ids in the row have one number, and the menu comes within 3 seconds. The number is read at the press. Then the plugin has its say: MessageLogger's entries come only for a message it kept something of, and Translate and ViewRaw only for one whose channel was seen on the bridge. A page Discord shows from its own store without asking its servers is not seen, so there these two are missing. If the menu has "Edit" and the message is known to be somebody else's, there are none.

**The look.** The group is made of copies of the views of one of Discord's groups in the same menu: its box, a plain row, the line between rows, the corners of the first and last row. If a part is missing or has another shape, the menu stays Discord's and one line says why: `message menu: …, no entries of plugins`.

**A press** becomes `dismiss` on the sheet, the event Java sends when the user closes it, so Discord takes its menu away itself. Then the plugin hears of it. What asks Discord or a site runs on `phoecord-asks`.

| Entry | For |
|:--|:--|
| MessageLogger: Remove Deleted Message | a message that was deleted and kept |
| MessageLogger: Clear This Message's History | an edited one. The desktop's "Clear Message Logs" is not here: without a window that asks, one tap would clear everything |
| Translate: Translate message | any whose channel is known; the answer is a message only you see |
| ViewRaw: View Raw | the same |

### Steps for the Mac

Two test accounts A (on the emulator) and B, in a private channel, the recorder on (below). `adb logcat -s PhoeCord | grep 'message menu'` runs all the time.

| | Step | Pass |
|--:|:--|:--|
| 1 | B sends `one` to `nine`, deletes `four`, edits `six`. A holds each of the nine | `four` alone has "Remove Deleted Message", `six` alone "Clear This Message's History", the others no group of ours. **An entry on a neighbour is a fail: stop and send the lines** |
| 2 | Send the `message menu:` lines of step 1 | They hold `index`, `epoch`, the rows and `first`, never a number of a message |
| 3 | The same two after scrolling 100 messages up and back, after B has sent one more, after another channel and back, and after turning the phone | As in 1. No group at all after scrolling is allowed, since operation 12 comes there: note whether it is back after new messages, and after another channel and back, with the `message menu:` line and the `operation 12 on` lines before it |
| 4 | A picture of the menu on `four`, in the dark and the light theme | The group is last and looks like the ones above it; the text is not cut |
| 5 | Press "Remove Deleted Message" on `four`, "Clear This Message's History" on `six` | The menu closes as by Discord's own rows, `four` goes, `six` shows only its last text. Then hold another message: its menu opens as always |
| 6 | Switch Translate and ViewRaw on. B sends `hola`. A holds it, presses "Translate message", then the same with "View Raw" | A message only A sees, with `hello`, then one with the JSON of `hola` and of no other message. The chat can be scrolled meanwhile |
| 7 | Hold one of A's own messages right after it was sent, press "View Raw" | That message or no entry, never another |
| 8 | All three plugins off, hold `six` | Discord's menu, no `message menu:` line but the recorder's |

## The recorder

`phoecord-android-ui/src/record.rs` and `words.rs`, called by `phoecord-loader-android/src/watch.rs`. It is off unless this was typed at a computer before Discord started:

```bash
adb shell setprop debug.phoecord.record_screens 1
```

Names under `debug.` may be set by `adb shell` without root, and they are gone after a restart of the phone. The property is read once, at the start, and only exactly `1` switches the recorder on. **Not checked:** that an app may read such a property on Android 15. So the log says which it is, and says nothing to anybody who has not set it:

| In the log | Meaning |
|:--|:--|
| `screens: recording, … names …` | On |
| `screens: off` | The property could be read and is something else than `1` |
| `screens: off, the drawing cannot be watched …` | It is `1`, but what the recorder needs was not found; the line `no settings page: …` before it says what |
| No `screens:` line, though it was set | The app cannot read the property (or `engine ready` is missing too, then PhoeCord did not start) |

**What it writes** (all lines begin with `screens: `):

| Line | Meaning |
|:--|:--|
| `names: …` | At the start: the names of this build that have to do with pressing, typing, focus, sheets, colours |
| `event press on view message.#, with …` | What came from Java, on which view, and the form of what it carries. The next line says what the view is in |
| `tree 3: 41 views, in …` | What was drawn within 3 seconds after it: the new views, one a line, children further in, neighbours of one shape only once. The same tree again is one line, `tree 3 again` |
| `change of …` | Which properties changed on a view that was there before |
| `not understood: …` | A batch that cannot be read, wherever it came: the operation, and the map of its bytes described under "Operation 12". At most three for one operation and six for a start |
| `operation 12 on …` | Which view it names, and whether the others are the children just put in |
| `after it: …` | Counts: batches, views made, changed, changed in colour, deleted, changes of the focus |
| `colours: …` | How many colours, how many different ones, and how often each of eight known ones of the desktop's dark theme |

A property is written `name:kind of value`. Only nine properties whose values are words of the program (`role`, `width`, `accessibilityId` and the like), the names of the app's own pictures and the list of events a view listens to show a value.

**What it cannot write.** Texts, names, ids, tokens and addresses, because the form of a line has no place for them:

- a text is the word `text`, a number `int`, `long` or `float`, whatever it says;
- an id such as `message.8812.row` is cut into words, and only words of a fixed list in `words.rs` stay: `message.#.row`, `message.?`. An id that does not start with such a word, is long or has a space in it is only `text`. So somebody named "reply" could leave the word `reply` in the log, which tells nothing about them;
- a colour is compared with our own list and never written;
- kinds, properties and events come from the program. They are written only if they consist of letters, `-` and `_`. **The one thing taken on trust**: that the kind of a view is a name of the program. It is what Java chooses the class of the view by, so there is no reason for another text there.

`record_tests.rs` puts names, tokens, ids, addresses and messages into every property, into lists and records, into updates and events, and looks for each of them in the log.

**Its limits.** 500 lines of about 300 letters until Discord is started again (a view with many properties goes on in up to four lines more, which begin with `+`), 60 lines a tree and 200 for one with a sheet, 12 `change of` lines an event. Only what follows an event is written. It gets the batches to read and gives nothing back, and after a panic it is off, so Discord's drawing stays what it was. While it is on every batch is read, so scrolling may be slower; it is not for users.

If too much is `?`, the missing words are added to `words.rs`, not the texts let through.

## The desktop's on-screen plugins worth bringing

In the order I would take them. The names are those of [`../../PLUGINS.md`](../../PLUGINS.md); what each needs is a guess until the recorder has answered.

| | Plugin | Needs | Why |
|--:|:--|:--|:--|
| 1 | ClientTheme, then our themes' palettes | colours | Changes every screen, needs no view of ours and no name of a place; a wrong number only looks wrong |
| 2 | HideNitroClutter, HideComposerButtons: built, [`android-hide.md`](android-hide.md) | the ids of these views | Leaving a child out of a list is less than adding one: no look, no press, no message to find. Space is scarcer on a phone |
| 3 | SilentTyping, SilentMessageToggle | nothing for the first step, later a button by the box | Their work is done in requests, so they can come to the settings page as network plugins first; the button follows when the box is known |
| 4 | MessageLogger's menu entries | the message menu | The plugin is there already and the entries (remove a kept message, clear the history) only change its own data |
| 5 | Translate | the message menu, requests to other sites (5.4.2) | The most useful entry on a phone, where text is harder to copy into another app. The result can be shown in the message, as MessageLogger does |
| 6 | CopyUserURLs, ViewRaw, CopyFileContents | the message menu or profile; Android's clipboard, which we do not reach yet | Small entries on the same way as 4 and 5 |
| 7 | GlobalBadges (PhoeCord's badges), then ReviewDB | the profile | Our own badges should be seen on phones too: they need no drawing and are in, on by default ([`android-badges.md`](android-badges.md)). ReviewDB comes after that. ShowConnections is not needed: Discord on Android shows "Connections" itself |
| 8 | CharacterCounter, SplitLargeMessages, PreviewMessage | the message box | A long message is refused on a phone as well. The counter needs the text at each change |
| 9 | ShowMeYourName, PlatformIndicators, TypingIndicator | the rows of chats, members and channels, and whose row it is | Useful, but they touch lists that are drawn all the time, so mistakes and slowness show most there |
| 10 | RoleColorEverywhere, IrcColors, PinDMs, WhoReacted | the same rows, more of each | After 9 has shown that lists can be followed |

**Not worth it:** what is about a mouse, a keyboard or windows (ImageFilename, oneko, NoF1, CtrlEnterSend, QuickReply, MessageClickActions, NoMiddleClickPaste, ChannelTabs, HorizontalServerList, CollapsibleUI, PictureInPicture, WebScreenShare, NoSystemBadge, InstantScreenshare), what the phone's Discord does itself, as far as I know (ImageZoom, VoiceMessages), and what changes sound or video inside the client (VolumeBooster, VoiceTimeMachine, StreamCodecSelector, FakeNitro's streams), which has nothing to do with the screen here.

## The test plan for the Mac

**Before.** The emulator as it is (Google Play image, no root), with a build of this branch. The chat to test in is a private channel or a DM of two test accounts.

```bash
# Once after each start of the emulator:
adb shell setprop debug.phoecord.record_screens 1
adb shell getprop debug.phoecord.record_screens   # must say 1
# Before each step:
adb shell am force-stop com.discord; adb logcat -c
adb shell monkey -p com.discord 1
# After each step:
adb logcat -d -s PhoeCord | grep 'screens:'
```

After each step wait 4 seconds and tap an empty place, so that the last `after it:` line comes. Restart Discord before each step: every start has 500 lines.

| | Step | Send back |
|--:|:--|:--|
| 0 | Start Discord with the property set | `screens: recording, … names` and all `screens: names:` lines. If the first is missing: whether there is a `screens: off` line or none, and the lines `engine ready`, `settings page` or `no settings page`; the steps 1 to 8 fall away then |
| 1 | Open the channel, long-press a message of the other account, wait | The last `event` line before the menu with the line `it is in`, the first `tree` line after it and its first 25 lines, `after it:`. If no `tree` line came: say so |
| 2 | Close the menu, long-press one of your own messages, press "Copy text" | Pass or fail: is it `tree … again`? If not, only the lines that differ. Then the `event` line of the press and `after it:` |
| 3 | Tap the picture of the other account beside a message | The `event` line, how many `tree` lines, for each its first line, and all lines in them with an id after the kind (`view user.…`) |
| 4 | Tap into the message box, type `a`, delete it. Do not send | All `event` and `change of` lines, with `it is in`; the focus number from `after it:` |
| 5 | Open Settings from the channel | The `colours:` and `colours by property:` lines of each press |
| 6 | In Settings, Appearance: from dark to light and back | `after it:` and both `colours` lines after each of the two |
| 7 | Scroll a busy channel for ten seconds | Pass or fail: no crash, no hang. How many `event` lines came, and the names of the events |
| 7a | Open a DM with a long history, scroll up and down for 20 seconds, with the recorder on | Pass: no line with `not understood` or `cannot be read`. All `operation 12 on …` lines. If a batch is still not read: that line whole |
| 8 | Look through the whole log once: `grep 'screens:'`, and search it for the names of both accounts, a word of a message and the numbers of the channel | Pass or fail only. If something is found: which kind of line it was in, **not the text**, and stop there |
| 9 | Switch it off (below), start Discord, press something | Pass: no `screens:` line at all, and the PhoeCord page opens as before |

Switching off:

```bash
adb shell "setprop debug.phoecord.record_screens ''"
adb shell am force-stop com.discord
```

If a line is mostly `?`, send only how many ids were like that; I add words to the list and ask again.

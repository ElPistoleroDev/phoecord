# ClientTheme on Android (5.4.3)

The first plugin that changes what Discord draws. **It works in the emulator on Discord's theme "Dark"** ([what was seen](#seen-in-the-emulator-2026-12-26)); what was changed after that run is tested on a desktop only, with batches made by hand. What the recorder saw in the emulator on 359.24 ([`android-screens.md`](android-screens.md)) is marked **seen**, what I read in the app's own colour tables, through another project's list for 359204 and 361204, **read**, and the rest **guess**.

## What it does

ClientTheme is off by default. It is switched on PhoeCord's page or with `/phoecord toggle client_theme`. Its page has nine dark colours and the palettes of seven themes of ours. `/phoecord clienttheme color:1b2a4a` takes any colour or the name of a theme; without `color:` it says what is set.

In each batch on its way to Java, eight greys of Discord's theme "Dark" get another red, green and blue, written over in their place:

| Discord's | What it is for (**read**) | Of a theme's `[colors]` | |
|:--|:--|:--|:--|
| `#121214` | the lowest page: Settings, the server list | `background-base-lowest` | **seen** |
| `#1a1a1e` | the chat | `background-base-lower` | **seen** |
| `#202024` | bars over the chat | `background-base-low` | **read** only |
| `#242429` | cards, sheets, the message box | `background-surface-high` | **seen** |
| `#fbfbfb` | headings, bright signs | `text-strong` | **seen** |
| `#abacb2` | quieter texts and signs | `text-subtle`, lightened if it is hard to read | **seen** |
| `#0f1014` | the bar at the lower edge, behind the phone's buttons | as the chat | **seen** |
| `#96979e` | the hint in the message box, times, muted names | as `#abacb2` | **seen** |

- The first four are changed in `background`, `activeBackground`, `borderColor`, `scrimColor`, `navScrimColor`, `color`, `tint`, `placeholderColor` and `handleColor`, `#fbfbfb` and `#abacb2` only in the last four of these: `#fbfbfb` is also the page of the light theme.
- `#0f1014` is changed in `navScrimColor` only, `#96979e` in `color`, `tint` and `placeholderColor` only. Neither is in a table of the light theme (**read**). The bar gets the chat's colour, not that of `#242429`: the message box itself is `#242429`, and the chat is what lies behind it and around it.
- **Quieter texts can be read.** What `#abacb2` and `#96979e` become has a contrast of at least 4.5:1 (WCAG's for texts of a usual size) to the new chat and to the new lowest page. A colour with less is lightened just enough, with its hue and saturation. Of the themes only Midnight needs it: `#576175` with 2.85:1 becomes `#758199`. On its cards that is a little under 4.5:1. With a light colour in ClientTheme even white may have less; then it is white.
- `int` and `long` are both changed and keep their kind. The opacity is not touched.
- With a colour the rule is the desktop's (`theme/tint.rs`, from Vencord): the chat gets the colour itself, each other grey its hue and saturation and its own distance in lightness from the chat.
- With a theme each grey gets the theme's colour from the table. Themes with a see-through background (ClearVision, Dark Matter, Discord+, NotAnotherAnimeTheme) or see-through texts (Cyberpunk) and the light ones are left out.

## What stays as it is, and why

| | |
|:--|:--|
| Discord's light theme | None of the first four greys is in its table, and its texts are not on the list (**read**) |
| Its themes "Ash" and "Onyx" | Other greys, not on the list. Only `#abacb2` is in "Ash" too, for muted texts, and `#0f1014` and `#96979e` are in "Onyx", for the bar and for quieter texts and signs. These change there (**read**, not seen) |
| `#97979f` in texts | Seen as well, but the light theme has it for its texts too |
| `#97979f`, the thin veil of rows, lines and buttons | The light theme has it in the same places, and which theme is on is not known. It is see-through, so the new colour shows under it. The desktop changes it |
| `#5865f2`, Discord's blue | The same in the light theme. ClientTheme leaves it on the desktop as well; a theme of ours would change it |
| `#2c2d32` | The highest surface of "Dark", but the page of "Ash" |
| `#efeff1`, `#ffffff` and other texts | Not seen by the recorder, or used on coloured buttons |
| Colours inside something: gradients, shadows, blur, pieces of a text (`spans`) | The recorder does not count them. That they hold colours is **read** in another project's code, not seen |
| Animations, pictures, what Java paints | Not known |

## When it changes

What is drawn from then on has the new colours. PhoeCord's own page changes at once. Discord's views that are on the screen keep their colours until Discord draws them anew, so the page, `/phoecord toggle` and `/phoecord clienttheme` say to close Discord and open it again.

Repainting Discord's views too would take remembering each of them and its colour. It is safe only if Discord names every view it deletes. Step 8 does not show that it does: opening the bot's profile made 75 views, closing it sent `dismiss`, and no line with 75 deleted views was seen. For a view Java no longer has we would send a change, and what Java does then is not known. So I leave it.

## Safety and cost

- A batch never gets another length. The test `damaged_batches_never_get_another_length_or_other_bytes` damages a batch 20,000 times and compares every byte.
- Operations are read one by one. Operation 12, which comes while a chat is scrolled, is stepped over. From the first that cannot be read the batch goes on as it came, and what stands before it is changed.
- After a panic it is off until the next start, and Discord draws as before. After two bad starts in a row it goes off with the other plugins.
- A batch of 2,000 new views with ten properties each (384 KB) takes about 1.1 ms on my PC, half a microsecond a view. The largest screen the recorder saw has 220 views. Switched off it takes some 20 ns a batch, and one look at the config after each `nativeDispatch`. A phone is slower; not measured there.

## Seen in the emulator, 2026-12-26

Discord's theme "Dark", steps 1 to 5, 7, 8 and 9 of the plan below.

| Step | |
|:--|:--|
| 1 to 5, 7, 9 | Passed, no crash |
| 4, Midnight | Section headings in Settings, the names of read chats and "Double tap a message to" were "readable, but hard". Lightened since |
| 3, the lines `colours:` | `#0f1014` in `navScrimColor`: the bar behind the message box faded into black at its top. Texts in `#96979e` and `#97979f`. The first two are changed since, `#97979f` stays |
| 5 | With `color:` typed by hand Discord sent `color:color:...`, and the answer was how the command is used. `/phoecord` now takes the name off once, for every command |
| 7 | 670 frames with ClientTheme, 669 without, the same times |
| 8 | 75 views made, `dismiss` at closing, no 75 deleted: see "When it changes" |

Open: a look at Midnight's quieter texts, the bar and the hint in the message box after these changes; step 6 (the themes "Light", "Ash" and "Onyx"); a real phone.

## The test plan for the Mac

The account's Nitro theme must be off: Settings, Appearance, "Dark". Take a picture after each step: `adb exec-out screencap -p > stepN.png`.

```bash
adb shell setprop debug.phoecord.record_screens 1
adb shell am force-stop com.discord; adb logcat -c
adb shell monkey -p com.discord 1
# What Discord drew in greys we do not change, each once:
adb logcat -d -s PhoeCord | grep 'colours:'
```

| | Step | Send back |
|--:|:--|:--|
| 1 | PhoeCord's page, ClientTheme: switch it on, open its settings, choose "Blue" | Does the page itself turn blue at once, header and background? Is every text readable? |
| 2 | Close Discord as above and open it. Look at: the server and channel list, a chat, the menu of a long press, a profile, Settings, the message box with the keyboard open | For each: blue, or which part is still grey. No crash |
| 3 | The lines `colours:` after step 2 | All of them. `left #2c2d32 in background` names a grey and the property it stands in; `left a grey not on the list` one I do not know |
| 4 | "Midnight (theme)", Discord closed and opened, the same screens | As step 2, and whether the quieter texts can be read |
| 5 | `/phoecord clienttheme color:ffe0f0`, then `color:nonsense`, then without `color:` | The three answers. The first must say that the colour is light |
| 6 | Appearance: "Light", then "Ash", then "Onyx", ClientTheme still on | "Light" must look exactly as with ClientTheme off. For the other two: what is different |
| 7 | Scroll a busy channel for ten seconds, with it on and with it off | Pass or fail: no crash, no difference in smoothness |
| 8 | Without `colours:`: open a profile and close it, wait 4 seconds, tap an empty place | The two lines `screens: after it:`. Does closing delete as many views as opening made? |
| 9 | Switch ClientTheme off, close Discord and open it | Everything grey as before, no `colours:` line |

Afterwards: `adb shell "setprop debug.phoecord.record_screens ''"`.

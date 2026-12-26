# PhoeCord's badges on Android (5.4.3)

Written on 26.12.2026. **Not seen on Android yet**: what is proved is proved with made-up frames on a desktop, and what I assume is marked so.

## The way: no drawing

On Android a profile comes as Discord's answer to `GET /users/{id}/profile`, over the bridge, as FakeProfileThemes has it. That answer has a list `badges`, each with `id`, `description`, `icon` and `link`, and Discord draws the row itself. The desktop puts PhoeCord's badges into that same list since 1.6.1, so Android runs the same plugin.

| Question | Answer | How I know |
|:--|:--|:--|
| Does Discord drop an `id` it does not know | No, on Windows | Seen on Stable 2.0.102170 with ids of ours (`phoecord_user`) |
| What does `icon` become | `https://cdn.discordapp.com/badge-icons/{icon}.png` | The same check. So a picture on another site cannot be named |
| How does ours load then | `icon` is `../emojis/{id}`, an emoji of our bot on the same CDN | The same check |
| Who takes the `..` out | On Windows the client. **On Android not known** | The CDN itself does not: asked with `curl --path-as-is` for the raw address it says 400, for the resolved one 200 and a PNG |

**Assumed:** that Android's Phoenix builds the row from this list as Windows does, since the Rust is largely the same, and that what loads its pictures resolves the `..`. Common HTTP clients do (OkHttp, Cronet). If it does not, the badge is there without its picture. Then the address of that `image` view can be replaced in the drawing batch; I did not build it before knowing that it is needed.

## What is different from the desktop

`GlobalBadges::on_android()`:

- **Off** at first, on the desktop on. Whether it is on by default here is still to be decided. It should be decided before the release: the first start writes `enabled = false` into `config.toml`, and a later default does not change that.
- **The list is kept** in the plugin's store and is asked for again when it is an hour old. The desktop fetches it at each start; Android ends apps so often that this would be many times an hour. After a failure it is tried again five minutes later, as on the desktop.
- **No badges of other mods.** Their pictures are not on Discord's CDN, so somebody would have to draw them. The two settings for them are not on the page, and written into `config.toml` by hand they do nothing.
- **No card** that asks whether you want a badge: there is nothing to show it with.

Off means no request. The server of the list sees the phone's address and never whose profile is opened: the whole list is downloaded and matched on the phone.

**Known gap:** switched on while Discord runs, the first profile only starts the download, so it has no badge yet; the next one has.

## What the tests show

`phoecord-android-bridge/src/tests/badges.rs`: the list is fetched on the thread that may wait, a profile answer in the bridge's own format comes out with our badges behind Discord's and nothing else changed, a profile of somebody not listed is untouched, and switched off nothing is asked. `global_badges.rs`: the kept list, a clock that was set back, no card. `phoecord-loader-android/src/engine.rs`: off after a first start and with an older file that says nothing about it.

## Steps for the Mac

Send structure only, no names or texts of people. A profile with a PhoeCord badge is needed: any account that took one in #badges on our server.

| | Step | Send back |
|--:|:--|:--|
| 1 | `/phoecord plugins` | Is `global_badges` there and off. In an emulator that had an older test build it may be on, since those wrote the desktop's defaults into the file: then switch it off |
| 2 | Open the profile with the badge while the plugin is off | How many badges the row has |
| 3 | `/phoecord toggle id:global_badges`, open that profile, close it, wait 5 seconds, open it again | How many badges now. **Ours: picture, empty place, or nothing** |
| 4 | Only if it is an empty place: `adb logcat -d \| grep -E 'badge-icons\|1586160'` | The lines, without anything about users: the address and the error or status |
| 5 | Tap our badge | What opens: a name, a sheet, `phoecord.dev/badge`, or nothing |
| 6 | Open a profile without a PhoeCord badge | Pass: nothing of ours |
| 7 | End Discord, start it within the hour, wait until chats are loaded, open the first profile again | Pass: the badge is there at the first opening |
| 8 | Switch it off, open the profile again | Pass: gone. If not: is it gone after a restart |
| 9 | With the recorder on (`android-screens.md`), open the profile | The lines of the tree with `badge` in an id and the lines right below them |

## ReviewDB and ShowConnections

Not built. Each needs a section of its own in the profile, so views of ours at a known place. Known is the list `profile-scroll`; what is missing:

1. The direct children of `profile-scroll` in their order, with kind and properties, and which of them holds the badges. The recorder cut its tree at 60 lines of 75 views. The `tree` lines after `profile-scroll`, with the limit raised for that one run, answer it.
2. Whether `profile-scroll` is a virtual list, which the code of the settings page refuses.
3. Whether the profile already shows connected accounts on Android. If it does, ShowConnections is not needed.
4. Whether the profile's answer comes before or after its first drawing, and whether any view has the user's number in its id. Without one of the two, two profiles opened quickly could get each other's section.

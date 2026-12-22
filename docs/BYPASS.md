# Reaching Discord on blocked networks (experimental)

Owner's rulings, 2026-12-22: built on [Flowseal's zapret-discord-youtube](https://github.com/Flowseal/zapret-discord-youtube) (MIT) and what it uses; Discord's traffic only, because a system-wide zapret keeps people out of Valorant; PhoeCord finds out by itself what works and climbs the ladder; a full off switch; a tab of its own in the setup window, marked as an experimental feature; no servers of our own and nothing paid. Off by default.

## The ladder

1. **Direct.** Discord answers: nothing is started.
2. **Light.** No driver, no administrator. TCP (sign-in, chat, media) goes through PhoeCord's proxy anyway: the proxy splits and reorders the start of a TLS connection (ByeDPI's methods, MIT). Voice: the loader sends Flowseal's fake packets from Discord's own UDP socket right before the voice server's discovery packet.
3. **Flow.** Flowseal's `winws2.exe`, WinDivert, fakes and strategies, cut down to Discord: its domains, `discord.media` and the voice ports. No YouTube, no game filter, no general IP lists. Only with the user's leave (`driver = true`).

Voice and the rest climb separately: chat may work directly while voice needs Flow.

## Rules

- **Off means off:** nothing runs, nothing is checked, no service and no driver are left behind once the driver switch is turned off.
- **Nothing outside Discord changes.** No hosts file, DNS, `netsh` or proxy settings of Windows.
- **A check fails fast** (a few seconds) and tells "blocked" from "no internet" and "Discord is down": a neutral host is asked too. Only "blocked" climbs.
- **Memory per network.** The step that worked is tried first next time; after failures while running, the ladder starts over, with growing pauses, never in a tight loop.
- **Another tool runs** (winws, winws2, GoodbyeDPI, a foreign WinDivert user): PhoeCord starts no Flow and stops nothing that is not its own.
- **Games:** Flow stops when Valorant or FACEIT starts and comes back after. Whether an anti-cheat accepts the driver is not promised.
- **An `upstream` proxy in the config wins:** the ladder stays off then.

## The flow service (Windows)

`PhoeCordFlow` runs as SYSTEM, started on demand, never at boot. It is a way to administrator rights, so:

- Its files live in `%ProgramFiles%\PhoeCord Flow`, writable by administrators only, and are checked by hash before each start. Nothing in a user-writable folder is ever run or loaded.
- It takes a strategy's name, never a path or an argument (`phoecord_bypass::FlowRequest`). The pipe is for the signed-in user of this computer only, not for the network.
- When PhoeCord's connection closes (it quit or crashed), Flow stops and the driver is unloaded.
- Switching it on: one administrator question. Switching it off removes the service, the driver and the folder.

How to talk to it, what the driver sees, the strategies (also for Turkey) and the threat model: [`BYPASS-FLOW.md`](BYPASS-FLOW.md).

## Files and updates

Flow is not inside the installer, so that an antivirus that dislikes WinDivert never blocks PhoeCord itself. It is a file of its own in PhoeCord's release (`phoecord-flow-<version>.zip`), listed in the signed `SHA256SUMS`, fetched only when the user turns the driver on. The elevated part verifies signature and hashes again. PhoeCord never downloads anything from Flowseal's repository. The version in use is pinned in `packaging/flow/`, with the source, hashes and licences; the release build fetches it from there and stops when a file is gone or differs.

## Settings (`[bypass]`)

| Key | Default | Meaning |
|:---|:---|:---|
| `mode` | `"off"` | `off`, `light` (no driver), `auto` (all the way up) |
| `driver` | `false` | Flow and its driver are allowed |
| `pause_for_games` | `true` | stop Flow while Valorant or FACEIT runs |
| `pick` | `0` | raised by "Pick again" |

The proxy writes `bypass-status.json` for the setup window, and `bypass-networks.json` as its memory. No addresses and no network names in logs.

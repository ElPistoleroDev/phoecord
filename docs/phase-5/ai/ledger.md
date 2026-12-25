# Phase 5 ledger

date | task | status | by | note

2026-12-25 | 5 | plan-created | Nanda (owner) | 8 tasks: the Android trial
Ruling: Phase 5 is a trial of PhoeCord on Android with our own code, in the same repository (owner Nanda, 2026-12-25, "сделаем фазу 5 где будет тестировать android с нашим кодом phoecord / phoenix. Репозиторий думаю будем использовать тот же" (translated: "we make phase 5, where we test Android with our phoecord / phoenix code. I think we use the same repository")) — why: users ask for it and the network plugins are shared — risk: a second platform to repair after each Discord update
Ruling: Phase 5 runs beside Phase 4, not after 1.6.0; ken starts it after 3.5.2 (owner Nanda, 2026-12-25, "Ок делай новые доки и в фазе" (translated: "OK, make the new docs and the phase")) — why: the two touch different files — risk: shared code changed from two sides, so it is agreed with Nanda first
2026-12-25 09:29 | 5.1.2 | complete | ken | go on: NoTrack at the bridge, MessageLogger through the event table in `libapp.so` (found by `android_events` on 361205 and 359024). Static reading, nothing run on a phone. Found in `ai/android-361205.md`
2026-12-25 09:29 | 5.1.1 | paused | ken | libraries, processors, loading and the bridge are written down; open: how the app chooses and starts Phoenix, and how Discord's own update of `libapp.so` is loaded
Ruling: `desktop_locators` in `phoecord-sigs/build.rs` may be on for Android arm64; `arm64_desktop` stays as it is, and the event table search is a file of its own (owner Nanda, 2026-12-25, "газуйте" (translated: "go ahead"), to the question about the line in `build.rs`) — why: the crate did not build for Android — risk: none for the desktop builds

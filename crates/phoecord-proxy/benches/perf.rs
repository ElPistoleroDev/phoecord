//! One piece of PhoeCord's work, counted instead of timed: the numbers hardly depend on the machine,
//! so `scripts/perf.sh` can compare two commits on a busy one (`.github/workflows/perf.yml`).
//!
//! `perf <case> <inputs>` prints `<case> allocations <n>`, `peak <bytes>` (the most memory held at
//! once, above what was held before) and `kept <bytes>` (what stays held after); `session` also
//! prints `held <bytes>`, all that a proxy holds after 50 000 messages. `<inputs>` is a
//! folder with the theme and the element paths, the same for both commits. Under callgrind with
//! `--toggle-collect=phoecord_perf_measured` only the case itself is counted, not its preparation.
//!
//! Only what goes through Rust's allocator on any thread is counted; zstd's own C memory is not.

mod payloads;

use payloads::{Rng, frame, message_create, proxy, ready, rest_messages};
use phoecord_loader::theme::Theme;
use phoecord_loader::theme::elements::Elements;
use phoecord_loader::theme::elements::selector::{Level, NameSet, Target};
use phoecord_proxy::codec::Codec;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering::Relaxed};

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);

fn grew(by: isize) {
    let live = LIVE.fetch_add(by, Relaxed) + by;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every call goes to the system's allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        grew(layout.size() as isize);
        // SAFETY: the caller's contract.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        grew(layout.size() as isize);
        // SAFETY: the caller's contract.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        grew(size as isize - layout.size() as isize);
        // SAFETY: the caller's contract.
        unsafe { System.realloc(at, layout, size) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Relaxed);
        // SAFETY: the caller's contract.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// What callgrind counts: its name is the script's `--toggle-collect`.
#[unsafe(no_mangle)]
#[inline(never)]
fn phoecord_perf_measured(work: &mut dyn FnMut()) {
    work();
}

/// Runs `work` once and prints what it took.
fn measure(case: &str, mut work: impl FnMut()) {
    let (allocations, live) = (ALLOCATIONS.load(Relaxed), LIVE.load(Relaxed));
    PEAK.store(live, Relaxed);
    phoecord_perf_measured(&mut work);
    // All read before the first line is printed, which allocates too.
    let (allocated, peak, now) = (
        ALLOCATIONS.load(Relaxed) - allocations,
        PEAK.load(Relaxed) - live,
        LIVE.load(Relaxed) - live,
    );
    println!("{case} allocations {allocated}");
    println!("{case} peak {peak}");
    println!("{case} kept {}", now.max(0));
}

/// Each path's names from the window's root down, `div` for a container without an ID, as in
/// `midnight/element-paths.txt`.
fn paths(text: &str) -> Vec<Vec<Level<'_>>> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split(" > ")
                .map(|name| match name.split(':').next() {
                    Some("div") if !name.contains("::") => Level::EMPTY,
                    _ => Level {
                        name: name.as_bytes(),
                        container: !name.contains("::"),
                        ..Level::EMPTY
                    },
                })
                .collect()
        })
        .collect()
}

/// The rules of every element on `paths`, found as the hooks find them: the candidates by the
/// element's own name, those whose names are all on the path, then the selectors. What it paints
/// (text) is looked for too.
fn matched(elements: &Elements, paths: &[Vec<Level<'_>>]) -> usize {
    let sheet = &elements.dark;
    let mut hits = 0;
    for path in paths {
        let mut names = NameSet::default();
        for level in path.iter().filter(|level| !level.name.is_empty()) {
            names.insert_name(level.name);
        }
        let mut count = |numbers: &mut dyn Iterator<Item = u32>, path: &[Level<'_>]| {
            hits += numbers
                .map(|number| &sheet.rules[number as usize])
                .filter(|rule| names.contains(&rule.required) && rule.selector.matches(path))
                .count();
        };
        if let Some(last) = path.last() {
            count(&mut sheet.index.candidates(last.name), path);
        }
        let mut painted = path.clone();
        painted.push(Level {
            target: Target::Text,
            container: false,
            ..Level::EMPTY
        });
        count(&mut sheet.index.ending_in(Target::Text), &painted);
    }
    hits
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `cargo bench` and `cargo test --benches` start every bench with arguments of their own.
    let [case, inputs] = args.as_slice() else {
        eprintln!("usage: perf <case> <inputs>, see scripts/perf.sh");
        return;
    };
    let read = |name: &str| std::fs::read_to_string(Path::new(inputs).join(name)).unwrap();
    let codec = Codec::from_query("v=10&encoding=json").unwrap();
    let dir = std::env::temp_dir().join(format!("phoecord-perf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let (work, plugins) = case.split_once('/').unwrap_or((case, ""));
    let all = plugins == "all";
    match work {
        // The first READY of a start.
        "ready" => {
            let bytes = ready(5 * 1024 * 1024);
            let app = proxy(all, &dir);
            measure(case, || {
                black_box(frame(&app, &codec, &bytes));
            });
        }
        "messages" | "rest" | "session" => {
            let before = LIVE.load(Relaxed);
            let app = proxy(all, &dir);
            // The account's state is filled as in a session, and lazy parts are warm.
            frame(&app, &codec, &ready(256 * 1024));
            let mut r = Rng(42);
            let mut burst =
                |n: usize| -> Vec<Vec<u8>> { (0..n).map(|i| message_create(&mut r, i)).collect() };
            let run = |frames: &[Vec<u8>]| {
                for bytes in frames {
                    black_box(frame(&app, &codec, bytes));
                }
            };
            match work {
                "messages" => {
                    run(&burst(200));
                    let frames = burst(200);
                    measure(case, || run(&frames));
                }
                // Whether the proxy grows with every message for as long as Discord runs (#1183):
                // every message is from someone new. With all plugins the last list is full after
                // some 45 000 messages, and nothing moves again before 65 000.
                "session" => {
                    let mut someone = Rng(43);
                    let mut strangers = |n: usize| -> Vec<Vec<u8>> {
                        burst(n)
                            .into_iter()
                            .map(|bytes| {
                                let text = String::from_utf8(bytes).unwrap();
                                text.replace("1300000000000000004", &someone.id()).into()
                            })
                            .collect()
                    };
                    for _ in 0..25 {
                        run(&strangers(2000));
                    }
                    println!("{case} held {}", LIVE.load(Relaxed) - before);
                    let frames = strangers(10_000);
                    measure(case, || run(&frames));
                }
                _ => {
                    let page = rest_messages();
                    let path = "/channels/1100000000000000002/messages";
                    app.on_response("GET", path, 200, &mut page.clone());
                    let mut page = page.clone();
                    measure(case, || {
                        black_box(app.on_response("GET", path, 200, &mut page));
                    });
                }
            }
        }
        "theme-read" => {
            let text = read("theme.toml");
            measure(case, || {
                black_box(Theme::from_toml(&text, "perf").unwrap());
            });
        }
        "theme-match" => {
            let (theme, _) = Theme::from_toml(&read("theme.toml"), "perf").unwrap();
            let elements = theme.elements.expect("a theme with element rules");
            let text = read("element-paths.txt");
            let paths = paths(&text);
            assert!(matched(&elements, &paths) > 0, "no rule matched");
            measure(case, || {
                for _ in 0..20 {
                    black_box(matched(&elements, &paths));
                }
            });
        }
        other => panic!("no case {other}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

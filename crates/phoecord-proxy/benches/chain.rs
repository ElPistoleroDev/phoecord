//! Cost of the plugin chain per gateway frame: decode → `Proxy::on_dispatch` (account tracking and
//! every built-in plugin) → encode, plus one REST response. Task 1.1.10, goal: p99 ≤ 1 ms per
//! MESSAGE_CREATE. Run: `cargo bench -p phoecord-proxy --bench chain` (criterion means, then a
//! p50/p99 table). All payloads are generated here; nothing is real Discord data.
//!
//! `cargo bench -p phoecord-proxy --bench chain -- --test` runs every case once (smoke test).

use criterion::{Criterion, Throughput};
use phoecord_core::Val;
use phoecord_proxy::Proxy;
use phoecord_proxy::codec::Codec;
use std::hint::black_box;
use std::time::Instant;

mod payloads;
use payloads::{Rng, frame, message_create, proxy, ready, rest_messages};

/// (p50, p99, max) in milliseconds over `rounds` passes of `frames`.
fn percentiles(app: &Proxy, codec: &Codec, frames: &[Vec<u8>], rounds: usize) -> (f64, f64, f64) {
    let mut t = Vec::with_capacity(frames.len() * rounds);
    for _ in 0..rounds {
        for f in frames {
            let s = Instant::now();
            black_box(frame(app, codec, black_box(f)));
            t.push(s.elapsed().as_secs_f64() * 1e3);
        }
    }
    t.sort_by(f64::total_cmp);
    let at = |q: f64| t[((t.len() - 1) as f64 * q) as usize];
    (at(0.5), at(0.99), t[t.len() - 1])
}

fn main() {
    let quick = std::env::args().any(|a| a == "--test");
    let codec = Codec::from_query("v=10&encoding=json").unwrap();
    let dir = std::env::temp_dir().join(format!("phoecord-chain-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ready_bytes = ready(5 * 1024 * 1024);
    let mut rng = Rng(42);
    let burst: Vec<Vec<u8>> = (0..200).map(|n| message_create(&mut rng, n)).collect();
    let body = rest_messages();

    let mut c = Criterion::default().configure_from_args();
    let mut rows = Vec::new();
    for (label, all) in [("defaults", false), ("all_on", true)] {
        let app = proxy(all, &dir);
        // READY first, so account state (self id, guilds, channels) is filled like in a session.
        frame(&app, &codec, &ready_bytes);
        let mut g = c.benchmark_group(format!("chain/{label}"));
        g.sample_size(10);
        g.throughput(Throughput::Bytes(ready_bytes.len() as u64));
        g.bench_function("ready_5mb", |b| {
            b.iter(|| frame(&app, &codec, &ready_bytes))
        });
        g.sample_size(100);
        g.throughput(Throughput::Elements(burst.len() as u64));
        g.bench_function("message_create_burst200", |b| {
            b.iter(|| burst.iter().map(|f| frame(&app, &codec, f)).sum::<usize>())
        });
        g.bench_function("rest_messages50", |b| {
            b.iter(|| {
                let mut v = body.clone();
                app.on_response("GET", "/channels/1100000000000000002/messages", 200, &mut v)
            })
        });
        g.finish();
        if !quick {
            let (a, b, m) = percentiles(&app, &codec, &burst, 100);
            rows.push(format!(
                "{label:9} MESSAGE_CREATE  p50 {a:.3} ms  p99 {b:.3} ms  max {m:.3} ms"
            ));
            let (a, b, m) = percentiles(&app, &codec, std::slice::from_ref(&ready_bytes), 30);
            rows.push(format!(
                "{label:9} READY 5 MB      p50 {a:.1} ms  p99 {b:.1} ms  max {m:.1} ms"
            ));
        }
    }
    c.final_summary();
    if !quick {
        // Where a READY goes: decode, chain, encode (best of 5, all plugins on).
        let app = proxy(true, &dir);
        let best = |mut f: Box<dyn FnMut()>| {
            (0..5)
                .map(|_| {
                    let s = Instant::now();
                    f();
                    s.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::MAX, f64::min)
        };
        let dec = best(Box::new(|| {
            drop(black_box(codec.decode(&ready_bytes).unwrap()))
        }));
        // What the codec did before: a `serde_json` tree between the text and the `Val`.
        let old_dec = best(Box::new(|| {
            let tree = serde_json::from_slice(&ready_bytes).unwrap();
            drop(black_box(Val::from_json(tree)))
        }));
        let v = codec.decode(&ready_bytes).unwrap();
        let old_enc = best(Box::new(|| {
            drop(black_box(serde_json::to_vec(&v.to_json()).unwrap()))
        }));
        let chain = best(Box::new(|| drop(black_box(app.on_dispatch(v.clone())))));
        let clone = best(Box::new(|| drop(black_box(v.clone()))));
        let enc = best(Box::new(|| drop(black_box(codec.encode(&v)))));
        rows.push(format!(
            "READY 5 MB split (best of 5, all on): decode {dec:.1} ms, chain {chain:.1} ms (incl. a {clone:.1} ms clone made by the bench), encode {enc:.1} ms"
        ));
        rows.push(format!(
            "READY 5 MB through a serde_json tree, as the codec was: decode {old_dec:.1} ms, encode {old_enc:.1} ms"
        ));
        // The first MESSAGE_CREATE on a fresh proxy, before any lazy state is warm.
        let fresh = proxy(true, &dir);
        let s = Instant::now();
        black_box(frame(&fresh, &codec, &burst[0]));
        rows.push(format!(
            "first MESSAGE_CREATE on a fresh proxy: {:.3} ms",
            s.elapsed().as_secs_f64() * 1e3
        ));
    }
    for r in rows {
        println!("{r}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

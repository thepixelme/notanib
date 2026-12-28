//! Measures typing in the real window. Built only with the `profiler`
//! feature, and run by `scripts/measure.py`.

use gpui::{AnyWindowHandle, AsyncApp, Keystroke};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Writes, opens, makes and renames notes while watching for anything that holds
/// up the window, then prints the longest hold, and quits. With
/// `NOTANIB_SLOW_DISK` set, that shows what waits for the disk.
pub async fn walk(window: AnyWindowHandle, cx: &mut AsyncApp) {
    const BEAT: Duration = Duration::from_millis(2);
    let longest = Rc::new(Cell::new(Duration::ZERO));
    cx.background_executor().timer(Duration::from_secs(3)).await;
    cx.spawn({
        let longest = longest.clone();
        async move |cx| {
            loop {
                let started = Instant::now();
                cx.background_executor().timer(BEAT).await;
                longest.set(longest.get().max(started.elapsed()));
            }
        }
    })
    .detach();
    let mut handled = Duration::ZERO;
    for key in [
        "a",
        "cmd-alt-down",
        "b",
        "cmd-alt-up",
        "c",
        "cmd-n",
        "d",
        "f2",
        "e",
        "enter",
        "f",
        "cmd-s",
        "g",
    ] {
        let started = Instant::now();
        let key = Keystroke::parse(key).expect("a key");
        let _ = window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
        handled = handled.max(started.elapsed());
        cx.background_executor().timer(Duration::from_secs(2)).await;
    }
    println!(
        "walk longest key={:.1} longest hold={:.1} ms",
        handled.as_secs_f64() * 1e3,
        longest.get().as_secs_f64() * 1e3,
    );
    // Quitting does wait: it has to know the words are safe.
    cx.update(crate::quit);
}

/// Types a keystroke every 25 ms into the open note, then prints how long
/// each took to reach the screen, and quits. With `NOTANIB_BENCH_PAGES` set it
/// turns pages instead, so that every frame draws lines not seen before.
pub async fn type_into(window: AnyWindowHandle, keys: usize, cx: &mut AsyncApp) {
    cx.background_executor().timer(Duration::from_secs(1)).await;
    if keys == 0 {
        return;
    }
    let echo = std::env::var_os("NOTANIB_BENCH_ECHO").is_some();
    let pages = std::env::var_os("NOTANIB_BENCH_PAGES").is_some();
    let mut handled = Vec::with_capacity(keys);
    for index in 0..keys {
        let key = if pages {
            "pagedown"
        } else {
            ["n", "o", "t", "a", "space"][index % 5]
        };
        let key = Keystroke::parse(key).expect("a plain key");
        let started = Instant::now();
        let sent = window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
        handled.push(started.elapsed());
        if sent.is_err() {
            return;
        }
        if echo {
            // For scripts/crash.py, which kills the app and counts what it kept.
            println!("key {}", index + 1);
        }
        cx.background_executor()
            .timer(Duration::from_millis(25))
            .await;
    }
    handled.sort();
    let _ = window.update(cx, |_, window, _| {
        // GPUI's own input latency leaves out keys that insert text, so this
        // is the time to handle a key, and from there to handing over a frame.
        let frames = window.frame_duration_snapshot();
        let ms = |nanos: u64| nanos as f64 / 1e6;
        let shown = &frames.dirty_to_present_histogram;
        let draw = &frames.draw_duration_histogram;
        let handled_at = |part: usize| handled[(handled.len() - 1) * part / 100].as_secs_f64() * 1e3;
        println!(
            "typing keys={} handle p50={:.2} p99={:.2} | frames={} present p50={:.2} p95={:.2} p99={:.2} max={:.2} | draw p50={:.2} p99={:.2} ms",
            handled.len(),
            handled_at(50),
            handled_at(99),
            shown.len(),
            ms(shown.value_at_quantile(0.5)),
            ms(shown.value_at_quantile(0.95)),
            ms(shown.value_at_quantile(0.99)),
            ms(shown.max()),
            ms(draw.value_at_quantile(0.5)),
            ms(draw.value_at_quantile(0.99)),
        );
    });
    cx.update(crate::quit);
}

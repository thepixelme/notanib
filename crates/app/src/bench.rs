//! Measures typing in the real window. Built only with the `profiler`
//! feature, and run by `scripts/measure.py`.

use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, PlatformInput, ScrollDelta, ScrollEvent, point, px,
};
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

/// Brings a Quick Note with the window open and then without it, writes on it
/// and saves, and prints how long it took to be drawn and what is left open.
pub async fn quick_note(cx: &mut AsyncApp) {
    let wait = |ms: u64, cx: &AsyncApp| cx.background_executor().timer(Duration::from_millis(ms));
    wait(3000, cx).await;
    for round in ["open", "closed"] {
        let started = Instant::now();
        cx.update(crate::ready::quick_note);
        let slip = loop {
            let slip = cx.update(|cx| {
                let mut all = cx.windows().into_iter();
                all.find(|window| window.downcast::<crate::workspace::slip::Slip>().is_some())
            });
            if let Some(slip) = slip {
                break slip;
            }
            wait(1, cx).await;
        };
        let drawn = Rc::new(Cell::new(None));
        let _ = slip.update(cx, |_, window, _| {
            let drawn = drawn.clone();
            window.on_next_frame(move |_, _| drawn.set(Some(started.elapsed())));
        });
        // Nothing is drawn while the screen is off or locked.
        while drawn.get().is_none() && started.elapsed() < Duration::from_secs(3) {
            wait(1, cx).await;
        }
        wait(1000, cx).await;
        let press = |key: &'static str, cx: &mut AsyncApp| {
            let key = Keystroke::parse(key).expect("a key");
            let _ = slip.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
        };
        let active = slip.update(cx, |_, window, _| window.is_window_active());
        for key in ["o", "n", "e", "cmd-enter"] {
            press(key, cx);
            wait(100, cx).await;
        }
        wait(1500, cx).await;
        let left = cx.update(|cx| cx.windows().len());
        println!(
            "quick note, window {round}: drawn after {:.0} ms, has the keyboard {:?}, windows left {left}",
            drawn.get().unwrap_or_default().as_secs_f64() * 1e3,
            active.unwrap_or(false),
        );
        let desk = cx.update(|cx| crate::ready::desk(cx));
        if let Some(desk) = desk {
            let _ = desk.update(cx, |desk, window, cx| {
                if desk.closing(window, cx) {
                    window.remove_window();
                }
            });
        }
        wait(9000, cx).await;
        let left = cx.update(|cx| cx.windows().len());
        println!("quick note, later: windows {left}");
    }
    cx.update(|cx| crate::ready::open(None, cx));
    wait(1500, cx).await;
    let back = cx.update(|cx| crate::ready::desk(cx).is_some());
    println!("quick note, opened again: {back}");
    cx.update(crate::quit);
}

/// Looks for a phrase in all the notes, as `NOTANIB_BENCH_FIND` has it, and
/// prints how long each letter took to find what it finds.
pub async fn find(
    workspace: gpui::Entity<crate::workspace::Workspace>,
    window: AnyWindowHandle,
    phrase: &str,
    cx: &mut AsyncApp,
) {
    cx.background_executor().timer(Duration::from_secs(3)).await;
    let press = |key: &str, cx: &mut AsyncApp| {
        // GPUI wants names that live forever.
        let key = Keystroke::parse(key.to_owned().leak()).expect("a key");
        let _ = window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
    };
    press("cmd-p", cx);
    cx.background_executor()
        .timer(Duration::from_millis(300))
        .await;
    let mut took = Vec::new();
    for letter in phrase.chars() {
        let key = if letter == ' ' {
            "space".into()
        } else {
            letter.to_string()
        };
        let started = Instant::now();
        press(&key, cx);
        while workspace.read_with(cx, |workspace, cx| workspace.is_looking(cx)) {
            cx.background_executor()
                .timer(Duration::from_micros(200))
                .await;
        }
        took.push(started.elapsed());
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
    }
    took.sort();
    let at = |part: usize| took[(took.len() - 1) * part / 100].as_secs_f64() * 1e3;
    let _ = window.update(cx, |_, window, _| {
        let frames = window.frame_duration_snapshot();
        let shown = &frames.dirty_to_present_histogram;
        println!(
            "find letters={} found p50={:.1} max={:.1} | frames={} present p50={:.1} p99={:.1} ms",
            took.len(),
            at(50),
            at(100),
            shown.len(),
            shown.value_at_quantile(0.5) as f64 / 1e6,
            shown.value_at_quantile(0.99) as f64 / 1e6,
        );
    });
    press("enter", cx);
    cx.background_executor().timer(Duration::from_secs(1)).await;
    println!(
        "opened {:?}",
        workspace.read_with(cx, |workspace, cx| workspace.selected(cx))
    );
    cx.update(crate::quit);
}

/// Presses these shortcuts two seconds apart, for trying the app where nobody
/// can press them. `NOTANIB_BENCH_PRESS` has them, with spaces between.
pub async fn press(window: AnyWindowHandle, keys: &str, cx: &mut AsyncApp) {
    for key in keys.split_whitespace() {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        let key = Keystroke::parse(key.to_owned().leak()).expect("a key");
        let _ = window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
    }
    cx.background_executor().timer(Duration::from_secs(2)).await;
    cx.update(crate::quit);
}

/// Types a keystroke every 25 ms into the open note, then prints how long
/// each took to reach the screen, and quits. `NOTANIB_BENCH_DO` picks something
/// else to do: `pages` turns pages, so that every frame draws lines not seen
/// before, `arrows` holds the down arrow, and `scroll` is a fast swipe on a
/// trackpad.
pub async fn type_into(window: AnyWindowHandle, keys: usize, cx: &mut AsyncApp) {
    cx.background_executor().timer(Duration::from_secs(1)).await;
    if keys == 0 {
        return;
    }
    let echo = std::env::var_os("NOTANIB_BENCH_ECHO").is_some();
    let what = std::env::var("NOTANIB_BENCH_DO").unwrap_or_default();
    let pause = match what.as_str() {
        "scroll" | "arrows" => Duration::from_millis(8),
        _ => Duration::from_millis(25),
    };
    let mut handled = Vec::with_capacity(keys);
    for index in 0..keys {
        let key = match what.as_str() {
            "pages" => "alt-pagedown",
            "arrows" => "down",
            _ => ["n", "o", "t", "a", "space"][index % 5],
        };
        let key = Keystroke::parse(key).expect("a plain key");
        let started = Instant::now();
        let sent = window.update(cx, |_, window, cx| {
            if what == "scroll" {
                let middle = window.viewport_size() / 2.;
                let swipe = ScrollEvent {
                    position: point(middle.width, middle.height),
                    delta: ScrollDelta::Pixels(point(px(0.), px(-37.5))),
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::Scroll(swipe), cx);
            } else {
                window.dispatch_keystroke(key, cx);
            }
        });
        handled.push(started.elapsed());
        if sent.is_err() {
            return;
        }
        if echo {
            // For scripts/crash.py, which kills the app and counts what it kept.
            println!("key {}", index + 1);
        }
        cx.background_executor().timer(pause).await;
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

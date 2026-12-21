#![cfg(windows)]
#[test]
fn join() {
    let pool = windows_threading::Pool::new();
    let counter = std::sync::RwLock::<usize>::new(0);

    pool.scope(|pool| {
        for _ in 0..10 {
            pool.submit(|| {
                let mut writer = counter.write().unwrap();
                *writer += 1;
            });
        }

        pool.join();
        assert_eq!(*counter.read().unwrap(), 10);

        for _ in 0..10 {
            pool.submit(|| {
                let mut writer = counter.write().unwrap();
                *writer += 1;
            });
        }
    });
    drop(pool);
    assert_eq!(*counter.read().unwrap(), 20);
}

#[test]
fn for_each() {
    let counter = std::sync::RwLock::<usize>::new(0);

    windows_threading::for_each(0..10, |value| {
        let mut writer = counter.write().unwrap();
        *writer += value;
    });

    assert_eq!(*counter.read().unwrap(), 45);
}

#[test]
fn multi() {
    let set = std::sync::RwLock::<std::collections::HashSet<u32>>::default();

    let pool = windows_threading::Pool::new();
    pool.set_thread_limits(2, 10);
    pool.scope(|pool| {
        for _ in 0..10 {
            pool.submit(|| {
                windows_threading::sleep(10);
                let mut writer = set.write().unwrap();
                writer.insert(windows_threading::thread_id());
            });
        }
    });
    assert!(set.read().unwrap().len() > 1);
}

#[test]
fn single() {
    let set = std::sync::RwLock::<std::collections::HashSet<u32>>::default();

    let pool = windows_threading::Pool::new();
    pool.set_thread_limits(1, 1);
    pool.scope(|pool| {
        for _ in 0..10 {
            pool.submit(|| {
                let mut writer = set.write().unwrap();
                writer.insert(windows_threading::thread_id());
            });
        }
    });
    assert_eq!(set.read().unwrap().len(), 1);
}

#[test]
fn send_sync() {
    fn send<T: Send>(_: T) {}
    fn sync<T: Sync>(_: T) {}

    send(windows_threading::Pool::new());
    sync(windows_threading::Pool::new());
}

#[test]
fn priority_order() {
    use windows_threading::Priority;
    let (gate_send, gate_recv) = std::sync::mpsc::channel::<()>();
    let order = std::sync::Mutex::new(Vec::new());

    let pool = windows_threading::Pool::new();
    pool.set_thread_limits(1, 1);
    pool.scope(|pool| {
        // Occupy the only thread so the other callbacks queue up behind it.
        pool.submit(move || gate_recv.recv().unwrap());
        pool.submit_with_priority(Priority::Low, || {
            order.lock().unwrap().push(Priority::Low);
        });
        pool.submit_with_priority(Priority::Normal, || {
            order.lock().unwrap().push(Priority::Normal);
        });
        pool.submit_with_priority(Priority::High, || {
            order.lock().unwrap().push(Priority::High);
        });
        gate_send.send(()).unwrap();
    });

    assert_eq!(
        *order.lock().unwrap(),
        [Priority::High, Priority::Normal, Priority::Low]
    );
}

#[test]
fn submit_with_priority() {
    let (send, recv) = std::sync::mpsc::channel();

    for priority in [
        windows_threading::Priority::High,
        windows_threading::Priority::Normal,
        windows_threading::Priority::Low,
    ] {
        let send = send.clone();
        windows_threading::submit_with_priority(priority, move || send.send(priority).unwrap());
    }

    let mut received: Vec<_> = (0..3).map(|_| recv.recv().unwrap()).collect();
    received.sort_by_key(|priority| *priority as u8);
    assert_eq!(
        received,
        [
            windows_threading::Priority::High,
            windows_threading::Priority::Normal,
            windows_threading::Priority::Low
        ]
    );
}

#[test]
fn submit_after() {
    use std::time::{Duration, Instant};
    let (send, recv) = std::sync::mpsc::channel();
    let start = Instant::now();

    for millis in [100, 0, 30] {
        let send = send.clone();
        windows_threading::submit_after(Duration::from_millis(millis), move || {
            send.send((millis, start.elapsed())).unwrap();
        });
    }

    let mut received: Vec<_> = (0..3).map(|_| recv.recv().unwrap()).collect();
    received.sort_by_key(|(millis, _)| *millis);
    assert_eq!(
        received
            .iter()
            .map(|(millis, _)| *millis)
            .collect::<Vec<_>>(),
        [0, 30, 100]
    );

    // Each closure was submitted after `start`, so its elapsed time is at least its delay.
    for (millis, elapsed) in received {
        assert!(elapsed >= Duration::from_millis(millis));
    }
}

#[test]
fn submit_after_never_early_and_once() {
    use std::time::{Duration, Instant};
    let (send, recv) = std::sync::mpsc::channel();

    // Delays that are not multiples of the system timer resolution are the ones that expire early.
    for millis in 1..=40 {
        let send = send.clone();
        let delay = Duration::from_millis(millis);
        let start = Instant::now();
        windows_threading::submit_after(delay, move || {
            send.send((millis, delay, start.elapsed())).unwrap();
        });
    }
    drop(send);

    let mut received: Vec<_> = recv.iter().collect();
    received.sort_by_key(|(millis, _, _)| *millis);
    assert_eq!(
        received
            .iter()
            .map(|(millis, _, _)| *millis)
            .collect::<Vec<_>>(),
        (1..=40).collect::<Vec<_>>()
    );
    for (millis, delay, elapsed) in received {
        assert!(elapsed >= delay, "{millis} ms ran after {elapsed:?}");
    }
}

#[test]
fn submit_after_drops_closure_once_after_running() {
    use std::sync::mpsc::Sender;
    use std::time::{Duration, Instant};

    struct Guard(Sender<(&'static str, Duration)>, Instant);

    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.send(("dropped", self.1.elapsed())).unwrap();
        }
    }

    let (send, recv) = std::sync::mpsc::channel();
    let delay = Duration::from_millis(30);
    let guard = Guard(send, Instant::now());
    windows_threading::submit_after(delay, move || {
        guard.0.send(("ran", guard.1.elapsed())).unwrap();
    });

    // The sender lives in the guard, so the channel closes once the closure is dropped.
    let received: Vec<_> = recv.iter().collect();
    assert_eq!(
        received.iter().map(|(event, _)| *event).collect::<Vec<_>>(),
        ["ran", "dropped"]
    );
    assert!(received[0].1 >= delay);
}

struct Tracked<'a>(usize, &'a std::sync::atomic::AtomicUsize);

impl Drop for Tracked<'_> {
    fn drop(&mut self) {
        self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

#[test]
fn for_each_moves_each_item_once() {
    let drops = std::sync::atomic::AtomicUsize::new(0);
    let mut slots = vec![0; 1000];
    let items: Vec<_> = slots
        .iter_mut()
        .enumerate()
        .map(|(index, slot)| (Tracked(index, &drops), slot))
        .collect();

    windows_threading::for_each(items, |(item, slot)| *slot += item.0 + 1);

    assert!(
        slots
            .iter()
            .enumerate()
            .all(|(index, slot)| *slot == index + 1)
    );
    assert_eq!(drops.load(std::sync::atomic::Ordering::Relaxed), 1000);
}

#[test]
fn for_each_slices_and_ranges() {
    let mut values: Vec<usize> = (0..1000).collect();
    windows_threading::for_each(&mut values[..], |value| *value *= 2);

    let total = std::sync::atomic::AtomicUsize::new(0);
    windows_threading::for_each(&values[..], |value| {
        total.fetch_add(*value, std::sync::atomic::Ordering::Relaxed);
    });
    assert_eq!(total.into_inner(), (0..1000).sum::<usize>() * 2);

    let total = std::sync::atomic::AtomicUsize::new(0);
    windows_threading::for_each(500..1000, |value| {
        total.fetch_add(value, std::sync::atomic::Ordering::Relaxed);
    });
    assert_eq!(total.into_inner(), (500..1000).sum());
}

#[test]
fn for_each_runs_items_concurrently() {
    if std::thread::available_parallelism().unwrap().get() < 2 {
        return;
    }

    // Each item holds its thread until the other has started, so with two processors a pool
    // thread takes the second item while the caller holds the first.
    let started = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::sync::Mutex::new(std::collections::HashSet::new());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);

    windows_threading::for_each(0..2, |_| {
        started.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        while started.load(std::sync::atomic::Ordering::Relaxed) < 2
            && std::time::Instant::now() < deadline
        {
            std::thread::yield_now();
        }
        threads
            .lock()
            .unwrap()
            .insert(windows_threading::thread_id());
    });

    let threads = threads.into_inner().unwrap();
    assert_eq!(threads.len(), 2);
    assert!(threads.contains(&windows_threading::thread_id()));
}

#[test]
fn for_each_nested() {
    let total = std::sync::atomic::AtomicUsize::new(0);

    windows_threading::for_each(0..16, |outer| {
        windows_threading::for_each(0..16, |inner| {
            total.fetch_add(outer * 16 + inner, std::sync::atomic::Ordering::Relaxed);
        });
    });

    assert_eq!(total.into_inner(), (0..256).sum());
}

#[test]
fn for_each_panic_on_caller_aborts() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetErrorMode(mode: u32) -> u32;
    }

    // The test runs itself in a child process, which panics on the calling thread. Without error
    // reporting dialogs, Windows ends the child in a fraction of a second rather than several.
    if std::env::var_os("FOR_EACH_PANIC").is_some() {
        unsafe { SetErrorMode(0x8003) };
        let caller = windows_threading::thread_id();
        windows_threading::for_each(0..1, |_| {
            assert_ne!(windows_threading::thread_id(), caller);
        });
        return;
    }

    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "for_each_panic_on_caller_aborts",
            "--test-threads=1",
        ])
        .env("FOR_EACH_PANIC", "1")
        .stderr(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();

    // An unwinding panic fails the test with exit code 101 instead.
    assert_eq!(status.code().map(|code| code as u32), Some(0xC000_0409));
}

use super::*;
use std::sync::mpsc::{Receiver, channel};

/// Doubles values on another thread and logs the results.
#[derive(Default)]
struct Doubler {
    task: Option<Task>,
    log: Vec<u64>,
}

enum Work {
    /// Doubles the value on another thread once the receiver gets a message.
    Start(u64, Receiver<()>),
    Done(u64),
}

impl Component for Doubler {
    type Message = Work;

    fn update(&mut self, message: Work, cx: &mut Context<Self>) {
        match message {
            Work::Start(value, gate) => {
                let work = background(move || {
                    gate.recv().unwrap();
                    value * 2
                });
                self.task = Some(cx.spawn(async move { Work::Done(work.await) }));
            }
            Work::Done(value) => self.log.push(value),
        }
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        label("clock").into()
    }
}

#[test]
fn background_results_wake_the_host_and_arrive_as_messages() {
    let mut harness = Harness::new(Doubler::default());
    let (open, gate) = channel();
    harness.send(Work::Start(21, gate));
    assert!(harness.component().log.is_empty());
    open.send(()).unwrap();
    // The task is waiting for the result, so finishing the work must wake the host: the harness
    // polls the task again only when it is woken.
    harness.wait_until(Duration::from_secs(10), |doubler| doubler.log == [42]);
}

/// Ten items, a view 100 high of five more items, and ten more items, in a view 200 high at the
/// top of the window. Each item is 40 high.
fn nested(_: &mut ViewContext<App>) -> Element {
    let items = |range: std::ops::Range<usize>| {
        column().children(range.map(|item| {
            button(format!("Item {item}"))
                .key(item as u64)
                .height(Length::Fixed(40.0))
        }))
    };
    let content = column()
        .child(items(0..10))
        .child(scroll_view(items(100..105)).height(Length::Fixed(100.0)))
        .child(items(10..20));
    column()
        .child(scroll_view(content).height(Length::Fixed(200.0)))
        .into()
}

/// How far the outer and the inner view have scrolled.
fn offsets<C: Component>(harness: &Harness<C>) -> [f32; 2] {
    let bounds = |name| harness.find(Query::name(name)).bounds();
    // The outer view's content starts at the window's top, and the inner view's where the
    // tenth item ends.
    let inner = bounds("Item 9").bottom - bounds("Item 100").top;
    [-bounds("Item 0").top, inner]
}

#[test]
fn wheel_chains_from_the_inner_target_during_a_glide() {
    let mut harness = app(nested);
    harness.wheel(Query::name("Item 3"), -25.0 / 3.0);
    assert_eq!(offsets(&harness), [400.0, 0.0]);
    harness.set_animate(true);

    // The inner view is short of its end, but heading for it, so the next notch goes to the
    // outer view. The harness draws a frame after each input, which starts the glide.
    harness.wheel(Query::name("Item 101"), -10.0 / 3.0);
    let [outer, inner] = offsets(&harness);
    assert!(outer == 400.0 && inner < 100.0, "{outer} {inner}");
    harness.wheel(Query::name("Item 101"), -1.0 / 3.0);
    harness.advance(Duration::from_millis(200));
    assert_eq!(offsets(&harness), [416.0, 100.0]);
}

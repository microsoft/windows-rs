//! Delivers the latest value a worker thread reports to a component, one message at a time.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

struct State<T> {
    value: Option<T>,
    waker: Option<Waker>,
    closed: bool,
}

/// The worker's end. Each value replaces one not yet received; dropping it closes the channel.
pub struct Reporter<T>(Arc<Mutex<State<T>>>);

/// The component's end.
pub struct Reports<T>(Arc<Mutex<State<T>>>);

/// Creates a channel that keeps only the latest value.
pub fn latest<T>() -> (Reporter<T>, Reports<T>) {
    let state = Arc::new(Mutex::new(State {
        value: None,
        waker: None,
        closed: false,
    }));
    (Reporter(Arc::clone(&state)), Reports(state))
}

impl<T> Reporter<T> {
    pub fn set(&self, value: T) {
        let waker = {
            let mut state = self.0.lock().unwrap();
            state.value = Some(value);
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Drop for Reporter<T> {
    fn drop(&mut self) {
        let waker = {
            let mut state = self.0.lock().unwrap();
            state.closed = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Reports<T> {
    /// Completes with the latest value once there is one, or `None` once the reporter is dropped
    /// and every value has been received.
    pub fn next(&self) -> Next<T> {
        Next(Arc::clone(&self.0))
    }
}

pub struct Next<T>(Arc<Mutex<State<T>>>);

impl<T> Future for Next<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context) -> Poll<Option<T>> {
        let mut state = self.0.lock().unwrap();
        if let Some(value) = state.value.take() {
            return Poll::Ready(Some(value));
        }
        if state.closed {
            return Poll::Ready(None);
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Wake;

    struct Count(Mutex<usize>);

    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            *self.0.lock().unwrap() += 1;
        }
    }

    fn poll<T>(next: &mut Next<T>, waker: &Waker) -> Poll<Option<T>> {
        Pin::new(next).poll(&mut Context::from_waker(waker))
    }

    #[test]
    fn keeps_the_latest_value_and_wakes_once_per_wait() {
        let (reporter, reports) = latest();
        let count = Arc::new(Count(Mutex::new(0)));
        let waker = Waker::from(Arc::clone(&count));
        let mut next = reports.next();
        assert_eq!(poll(&mut next, &waker), Poll::Pending);
        reporter.set(1);
        reporter.set(2);
        assert_eq!(*count.0.lock().unwrap(), 1);
        assert_eq!(poll(&mut next, &waker), Poll::Ready(Some(2)));
        let mut next = reports.next();
        assert_eq!(poll(&mut next, &waker), Poll::Pending);
    }

    #[test]
    fn delivers_the_last_value_before_closing() {
        let (reporter, reports) = latest();
        let waker = Waker::from(Arc::new(Count(Mutex::new(0))));
        reporter.set(3);
        drop(reporter);
        assert_eq!(poll(&mut reports.next(), &waker), Poll::Ready(Some(3)));
        assert_eq!(poll(&mut reports.next(), &waker), Poll::Ready(None));
    }

    #[test]
    fn closing_wakes_a_waiting_receiver() {
        let (reporter, reports) = latest::<i32>();
        let count = Arc::new(Count(Mutex::new(0)));
        let waker = Waker::from(Arc::clone(&count));
        let mut next = reports.next();
        assert_eq!(poll(&mut next, &waker), Poll::Pending);
        drop(reporter);
        assert_eq!(*count.0.lock().unwrap(), 1);
        assert_eq!(poll(&mut next, &waker), Poll::Ready(None));
    }
}

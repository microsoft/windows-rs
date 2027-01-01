//! An offline source with a fixed delivery schedule on the window's clock.

use super::*;

pub type Outcome = std::result::Result<(), &'static str>;

pub enum Source {
    Reliable,
    FailOnce,
}

impl Source {
    pub fn download(
        &mut self,
        cx: &Context<Downloads>,
        report: impl Fn(u32) + 'static,
    ) -> impl Future<Output = Outcome> + 'static {
        let fail = matches!(std::mem::replace(self, Self::Reliable), Self::FailOnce);
        // Deadlines are relative to the start, not to when the UI last painted.
        const CHUNKS: usize = 40;
        let arrivals: [Timer; CHUNKS] =
            std::array::from_fn(|i| cx.timer(Duration::from_millis(200 * (i as u64 + 1))));
        async move {
            for (i, arrival) in arrivals.into_iter().enumerate() {
                arrival.await;
                let percent = ((i + 1) * 100 / CHUNKS) as u32;
                if fail && percent == 50 {
                    return Err("Connection lost");
                }
                report(percent);
            }
            Ok(())
        }
    }
}

use crate::load_slots::{LoadSlots, Slot};

const LARGE_PIXELS: u64 = 16_000_000;
const HUGE_PIXELS: u64 = 32_000_000;
const MOST_LARGE_AT_ONCE: usize = 2;

pub struct ConversionTurns {
    large: LoadSlots,
    huge: LoadSlots,
}

impl Default for ConversionTurns {
    fn default() -> Self {
        Self {
            large: LoadSlots::new(MOST_LARGE_AT_ONCE),
            huge: LoadSlots::new(1),
        }
    }
}

impl ConversionTurns {
    pub async fn wait(&self, natural: (u32, u32), target: (u32, u32)) -> Vec<Slot> {
        let pixels = |(width, height): (u32, u32)| u64::from(width) * u64::from(height);
        match pixels(natural).max(pixels(target)) {
            0..LARGE_PIXELS => Vec::new(),
            LARGE_PIXELS..HUGE_PIXELS => vec![self.large.acquire().await],
            _ => {
                let mut turns = vec![self.huge.acquire().await];
                for _ in 0..MOST_LARGE_AT_ONCE {
                    turns.push(self.large.acquire().await);
                }
                turns
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::ConversionTurns;
    use crate::load_slots::Slot;

    fn asked(turn: impl Future<Output = Vec<Slot>>) -> Poll<Vec<Slot>> {
        pin!(turn).poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn the_larger_the_images_the_fewer_are_converted_at_once() {
        let turns = ConversionTurns::default();
        let small = (4000, 3000);
        let large = (6000, 4000);
        let huge = (10_000, 8000);
        assert!(matches!(asked(turns.wait(small, small)), Poll::Ready(turns) if turns.is_empty()));

        let first = asked(turns.wait(large, small));
        let second = asked(turns.wait(small, large));
        assert!(first.is_ready() && second.is_ready());
        assert!(asked(turns.wait(large, large)).is_pending());
        drop(first);
        assert!(asked(turns.wait(large, large)).is_ready());

        drop(second);
        let alone = asked(turns.wait(huge, small));
        assert!(alone.is_ready());
        assert!(asked(turns.wait(small, huge)).is_pending());
        assert!(asked(turns.wait(large, small)).is_pending());
        assert!(asked(turns.wait(small, small)).is_ready());
        drop(alone);
        assert!(asked(turns.wait(large, small)).is_ready());
    }
}

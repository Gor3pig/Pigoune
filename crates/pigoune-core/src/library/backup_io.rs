use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

const CHUNK_BYTES: usize = 1 << 20;
const REPORT_EVERY: Duration = Duration::from_millis(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupPhase {
    Writing,
    Verifying,
    Restoring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupProgress {
    pub phase: BackupPhase,
    pub done: u64,
    pub total: u64,
}

pub struct Meter<F> {
    phase: BackupPhase,
    done: u64,
    total: u64,
    last_report: Option<Instant>,
    buffer: Vec<u8>,
    progress: F,
}

impl<F: FnMut(BackupProgress) -> ControlFlow<()>> Meter<F> {
    pub fn new(phase: BackupPhase, total: u64, progress: F) -> Self {
        Self {
            phase,
            done: 0,
            total,
            last_report: None,
            buffer: Vec::new(),
            progress,
        }
    }

    pub fn advance(&mut self, bytes: u64) -> ControlFlow<()> {
        self.done += bytes;
        let due = self
            .last_report
            .is_none_or(|moment| moment.elapsed() >= REPORT_EVERY);
        if due || self.done >= self.total {
            self.report()
        } else {
            ControlFlow::Continue(())
        }
    }

    pub fn into_progress(self) -> F {
        self.progress
    }

    pub fn report(&mut self) -> ControlFlow<()> {
        self.last_report = Some(Instant::now());
        (self.progress)(BackupProgress {
            phase: self.phase,
            done: self.done,
            total: self.total,
        })
    }

    pub fn copy(
        &mut self,
        reader: &mut impl Read,
        writer: &mut impl Write,
    ) -> io::Result<ControlFlow<(), u64>> {
        if self.buffer.is_empty() {
            self.buffer = vec![0_u8; CHUNK_BYTES];
        }
        let mut copied = 0_u64;
        loop {
            let read = reader.read(&mut self.buffer)?;
            if read == 0 {
                return Ok(ControlFlow::Continue(copied));
            }
            writer.write_all(&self.buffer[..read])?;
            copied += read as u64;
            if self.advance(read as u64).is_break() {
                return Ok(ControlFlow::Break(()));
            }
        }
    }
}

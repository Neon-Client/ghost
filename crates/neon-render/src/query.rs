use std::{
    cell::{Cell, RefCell},
    fmt,
};

use crate::{
    backend::Backend,
    error::{Error, Label, TimestampError},
};

pub const MIN_TIMESTAMP_COUNT: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimestampQueryPoolDescriptor<'a> {
    pub label: Option<&'a str>,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimestampPeriod {
    pub valid_bits: u32,
    pub nanoseconds_per_tick: f64,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum TimestampState {
    New,
    Recording,
    Pending,
    Ready,
}

pub struct TimestampWrites<'a, B: Backend> {
    pub pool: &'a TimestampQueryPool<B>,
    pub beginning_index: u32,
    pub end_index: u32,
}

#[derive(Debug)]
pub struct TimestampQueryPool<B: Backend> {
    raw: B::TimestampQueryPool,
    label: Label,
    count: u32,
    state: Cell<TimestampState>,
    written: RefCell<Vec<bool>>,
}

impl<B: Backend> Clone for TimestampWrites<'_, B> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<B: Backend> Copy for TimestampWrites<'_, B> {}

impl<B: Backend> fmt::Debug for TimestampWrites<'_, B> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TimestampWrites")
            .field("pool", &self.pool.label)
            .field("beginning_index", &self.beginning_index)
            .field("end_index", &self.end_index)
            .finish()
    }
}

impl<B: Backend> TimestampQueryPool<B> {
    pub(crate) fn new(
        raw: B::TimestampQueryPool,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> Self {
        let slots = usize::try_from(descriptor.count).unwrap_or(usize::MAX);

        Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            count: descriptor.count,
            state: Cell::new(TimestampState::New),
            written: RefCell::new(vec![false; slots]),
        }
    }

    pub fn raw(&self) -> &B::TimestampQueryPool {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn state(&self) -> TimestampState {
        self.state.get()
    }

    pub(crate) fn validate_index(&self, index: u32) -> Result<(), Error<B>> {
        if index < self.count {
            return Ok(());
        }

        Err(TimestampError::IndexOutOfBounds {
            index,
            count: self.count,
        }
        .into())
    }

    pub(crate) fn begin_recording(&self) -> Result<(), Error<B>> {
        let state = self.state.get();

        if !matches!(state, TimestampState::New | TimestampState::Ready) {
            return Err(TimestampError::PoolBusy { state }.into());
        }

        self.written.borrow_mut().fill(false);
        self.state.set(TimestampState::Recording);

        Ok(())
    }

    pub(crate) fn check_writable(&self, index: u32) -> Result<(), Error<B>> {
        self.validate_index(index)?;

        let state = self.state.get();

        if state != TimestampState::Recording {
            return Err(TimestampError::NotRecording { state }.into());
        }

        if self.is_written(index) {
            return Err(TimestampError::AlreadyWritten { index }.into());
        }

        Ok(())
    }

    pub(crate) fn mark_written(&self, index: u32) {
        if let Some(slot) = self.slot(index) {
            self.written.borrow_mut()[slot] = true;
        }
    }

    pub(crate) fn check_resolvable(&self) -> Result<(), Error<B>> {
        let state = self.state.get();

        if state != TimestampState::Recording {
            return Err(TimestampError::NotRecording { state }.into());
        }

        if !self.written.borrow().contains(&true) {
            return Err(TimestampError::NothingRecorded.into());
        }

        Ok(())
    }

    pub(crate) fn finish_recording(&self) {
        self.state.set(TimestampState::Pending);
    }

    pub fn try_read_elapsed_ms(
        &self,
        first_query: u32,
        pair_count: u32,
        milliseconds: &mut [f64],
    ) -> Result<bool, Error<B>> {
        let range_end = pair_count
            .checked_mul(2)
            .and_then(|queries| first_query.checked_add(queries));

        let range_fits = pair_count > 0 && range_end.is_some_and(|end| end <= self.count);

        if !range_fits {
            return Err(TimestampError::RangeInvalid {
                first: first_query,
                pairs: pair_count,
                count: self.count,
            }
            .into());
        }

        let pairs = usize::try_from(pair_count).unwrap_or(usize::MAX);

        if milliseconds.len() < pairs {
            return Err(TimestampError::OutputTooSmall {
                pairs: pair_count,
                len: milliseconds.len(),
            }
            .into());
        }

        if matches!(
            self.state.get(),
            TimestampState::New | TimestampState::Recording
        ) {
            return Ok(false);
        }

        let end = range_end.unwrap_or(first_query);

        if let Some(index) = (first_query..end).find(|&index| !self.is_written(index)) {
            return Err(TimestampError::Unwritten { index }.into());
        }

        let mut ticks = vec![0u64; pairs * 2];

        let Some(period) =
            B::try_read_timestamps(&self.raw, first_query, &mut ticks).map_err(Error::Backend)?
        else {
            return Ok(false);
        };

        let (pairs, _) = ticks.as_chunks::<2>();

        for (output, &[start, end]) in milliseconds.iter_mut().zip(pairs) {
            *output = elapsed_ms(start, end, period);
        }

        self.state.set(TimestampState::Ready);

        Ok(true)
    }

    fn slot(&self, index: u32) -> Option<usize> {
        usize::try_from(index).ok()
    }

    fn is_written(&self, index: u32) -> bool {
        self.slot(index)
            .and_then(|slot| self.written.borrow().get(slot).copied())
            .unwrap_or(false)
    }
}

pub fn elapsed_ms(start: u64, end: u64, period: TimestampPeriod) -> f64 {
    let mask = match period.valid_bits {
        0 | 64.. => u64::MAX,
        bits => (1u64 << bits) - 1,
    };

    let ticks = end.wrapping_sub(start) & mask;

    ticks as f64 * period.nanoseconds_per_tick / 1_000_000.0
}

use std::num::NonZeroUsize;

use thiserror::Error as ThisError;

#[derive(Debug, ThisError)]
#[error("resource ring index {index} out of bounds for {size} slots")]
pub struct RingIndexOutOfBounds<T> {
    pub index: usize,
    pub size: usize,
    pub rejected: T,
}

#[derive(Debug)]
pub struct ResourceRing<T> {
    resources: Vec<T>,
    retired: Vec<T>,
    current: Option<usize>,
}

impl<T> ResourceRing<T> {
    pub fn new<E>(
        slot_count: NonZeroUsize,
        factory: impl FnMut() -> Result<T, E>,
    ) -> Result<Self, E> {
        Ok(Self {
            resources: create(slot_count.get(), factory)?,
            retired: Vec::new(),
            current: None,
        })
    }

    pub fn size(&self) -> usize {
        self.resources.len()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&T> {
        self.current.and_then(|index| self.resources.get(index))
    }

    pub fn current_mut(&mut self) -> Option<&mut T> {
        self.current.and_then(|index| self.resources.get_mut(index))
    }

    pub fn advance(&mut self) -> &mut T {
        let next = self
            .current
            .map_or(0, |index| (index + 1) % self.resources.len());

        self.current = Some(next);

        &mut self.resources[next]
    }

    pub fn at(&self, index: usize) -> Option<&T> {
        self.resources.get(index)
    }

    pub fn at_mut(&mut self, index: usize) -> Option<&mut T> {
        self.resources.get_mut(index)
    }

    pub fn replace(
        &mut self,
        index: usize,
        replacement: T,
    ) -> Result<&mut T, RingIndexOutOfBounds<T>> {
        let size = self.resources.len();

        let Some(slot) = self.resources.get_mut(index) else {
            return Err(RingIndexOutOfBounds {
                index,
                size,
                rejected: replacement,
            });
        };

        let previous = std::mem::replace(slot, replacement);

        self.retired.push(previous);

        Ok(&mut self.resources[index])
    }

    pub fn replace_all<E>(&mut self, factory: impl FnMut() -> Result<T, E>) -> Result<(), E> {
        let replacements = create(self.resources.len(), factory)?;
        let previous = std::mem::replace(&mut self.resources, replacements);

        self.retired.extend(previous);

        Ok(())
    }

    pub fn retired(&self) -> &[T] {
        &self.retired
    }
}

fn create<T, E>(count: usize, mut factory: impl FnMut() -> Result<T, E>) -> Result<Vec<T>, E> {
    (0..count).map(|_| factory()).collect()
}

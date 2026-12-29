//! Append-only, densely indexed storage. IDs are relative to their owning
//! arena. Reallocation moves the backing buffer without invalidating IDs.
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::{Index, IndexMut};

#[derive(Debug)]
pub struct Id<T>(NonZeroU32, PhantomData<fn() -> T>);

impl<T> Copy for Id<T> {}
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

#[derive(Debug)]
pub struct ListId<T> {
    start: u32,
    len: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> Copy for ListId<T> {}
impl<T> Clone for ListId<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Default for ListId<T> {
    fn default() -> Self {
        Self {
            start: 0,
            len: 0,
            marker: PhantomData,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Arena<T>(Vec<T>);

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Arena<T> {
    /// Visit stored nodes in allocation order, including list elements.
    pub fn as_slice(&self) -> &[T] {
        &self.0
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.0
    }

    /// Discard speculative allocations. No IDs from the discarded tail may escape.
    pub fn rewind(&mut self, len: usize) {
        debug_assert!(len <= self.0.len());
        self.0.truncate(len);
    }

    pub fn alloc(&mut self, value: T) -> Id<T> {
        self.0.push(value);
        Id(
            NonZeroU32::new(self.0.len().try_into().expect("arena exhausted")).unwrap(),
            PhantomData,
        )
    }

    /// Commit a contiguous list after all nested lists have been parsed.
    pub fn list(&mut self, values: impl IntoIterator<Item = T>) -> ListId<T> {
        let start = self.0.len();
        self.0.extend(values);
        let end = u32::try_from(self.0.len()).expect("arena exhausted");
        ListId {
            start: start as u32,
            len: end - start as u32,
            marker: PhantomData,
        }
    }
}

impl<T> Index<Id<T>> for Arena<T> {
    type Output = T;
    fn index(&self, id: Id<T>) -> &T {
        &self.0[id.0.get() as usize - 1]
    }
}

impl<T> IndexMut<Id<T>> for Arena<T> {
    fn index_mut(&mut self, id: Id<T>) -> &mut T {
        &mut self.0[id.0.get() as usize - 1]
    }
}

impl<T> Index<ListId<T>> for Arena<T> {
    type Output = [T];
    fn index(&self, id: ListId<T>) -> &[T] {
        &self.0[id.start as usize..(id.start + id.len) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_survive_growth() {
        let mut arena = Arena::default();
        let first = arena.alloc(42);
        let list = arena.list(1..4);
        arena.list(4..5000);
        assert_eq!(arena[first], 42);
        assert_eq!(arena[list], [1, 2, 3]);
        assert!(arena[ListId::default()].is_empty());
        assert_eq!(size_of::<Option<Id<String>>>(), 4);
        assert_eq!(size_of::<ListId<String>>(), 8);
    }
}

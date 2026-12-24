//! FIFO caches with explicit entry and retained-allocation budgets.
use std::{
    collections::{HashMap, VecDeque},
    hash::Hash,
};

#[derive(Clone)]
pub(crate) struct BoundedCache<K, V> {
    values: HashMap<K, (V, usize)>,
    order: VecDeque<K>,
    bytes: usize,
    max_bytes: usize,
    max_entries: usize,
}
impl<K: Clone + Eq + Hash, V> BoundedCache<K, V> {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            values: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            max_bytes,
            max_entries,
        }
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.values.get(key).map(|(v, _)| v)
    }
    /// Costs include owned allocations (including those kept alive by Arcs). Oversized
    /// values may be used by the caller for this frame, but are not retained here.
    /// Returns whether earlier contents were evicted.
    pub fn insert(&mut self, key: K, value: V, allocation_bytes: usize) -> bool {
        if self.values.contains_key(&key) {
            return false;
        }
        let cost = allocation_bytes
            .saturating_add(std::mem::size_of::<(K, V)>() + std::mem::size_of::<K>() + 64);
        if cost > self.max_bytes || self.max_entries == 0 {
            return false;
        }
        let mut evicted = false;
        while self.values.len() >= self.max_entries || self.bytes + cost > self.max_bytes {
            let oldest = self.order.pop_front().unwrap();
            let (_, bytes) = self.values.remove(&oldest).unwrap();
            self.bytes -= bytes;
            evicted = true;
        }
        self.order.push_back(key.clone());
        self.values.insert(key, (value, cost));
        self.bytes += cost;
        evicted
    }
    pub fn clear(&mut self) {
        self.values.clear();
        self.order.clear();
        self.bytes = 0;
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.values.len()
    }
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eviction_bounds_entries_and_allocations_and_snapshots_keep_their_values() {
        let mut cache = BoundedCache::new(2, 1024);
        cache.insert(1, "one", 300);
        cache.insert(2, "two", 300);
        let snapshot = cache.clone();
        assert!(cache.insert(3, "three", 300));
        assert_eq!(cache.get(&1), None);
        assert_eq!(snapshot.get(&1), Some(&"one"));
        cache.insert(4, "oversized", 2048);
        assert_eq!(cache.get(&4), None);
        assert!(cache.len() <= 2 && cache.bytes() <= 1024);
        assert!(cache.insert(5, "large", 700));
        assert_eq!(cache.len(), 1);
    }
}

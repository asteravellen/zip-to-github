use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct CacheEntry<V> {
    value: V,
    expires_at: Instant,
}

/// Bounded in-memory TTL cache suitable for hot read-through data.
pub struct TtlCache<V> {
    max_entries: usize,
    entries: Mutex<HashMap<String, CacheEntry<V>>>,
}

impl<V: Clone> TtlCache<V> {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn insert(&self, key: impl Into<String>, value: V, ttl: Duration) {
        let mut map = self.entries.lock().expect("cache mutex poisoned");
        let now = Instant::now();
        map.retain(|_, e| e.expires_at > now);
        if map.len() >= self.max_entries {
            if let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, e)| e.expires_at)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest_key);
            }
        }
        map.insert(
            key.into(),
            CacheEntry {
                value,
                expires_at: now + ttl,
            },
        );
    }

    pub fn get(&self, key: &str) -> Option<V> {
        let mut map = self.entries.lock().expect("cache mutex poisoned");
        let now = Instant::now();
        if let Some(entry) = map.get(key) {
            if entry.expires_at > now {
                return Some(entry.value.clone());
            }
        }
        map.remove(key);
        None
    }

    pub fn remove(&self, key: &str) {
        self.entries.lock().expect("cache mutex poisoned").remove(key);
    }

    pub fn len(&self) -> usize {
        self.entries.lock().expect("cache mutex poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_when_capacity_exceeded() {
        let cache = TtlCache::new(2);
        cache.insert("a", 1, Duration::from_secs(10));
        cache.insert("b", 2, Duration::from_secs(20));
        cache.insert("c", 3, Duration::from_secs(30));
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get("c"), Some(3));
    }

    #[test]
    fn expires_entries_past_ttl() {
        let cache = TtlCache::new(4);
        cache.insert("temp", "val", Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(10));
        assert_eq!(cache.get("temp"), None);
    }
}

use std::collections::HashMap;
use std::collections::VecDeque;
use crate::storage::page::{Page, PageId};

const DEFAULT_POOL_SIZE: usize = 1000;

/// Буферный пул с LRU вытеснением
pub struct BufferPool {
    pages: HashMap<PageId, BufferFrame>,
    access_order: VecDeque<PageId>,
    capacity: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
}

struct BufferFrame {
    page: Page,
    pin_count: u32,
}

impl BufferPool {
    pub fn new(capacity: usize) -> Self {
        BufferPool {
            pages: HashMap::new(),
            access_order: VecDeque::new(),
            capacity,
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    pub fn get(&mut self, page_id: PageId) -> Option<&Page> {
        if !self.pages.contains_key(&page_id) {
            self.misses += 1;
            return None;
        }
        self.hits += 1;
        self.touch(page_id);
        self.pages.get(&page_id).map(|f| &f.page)
    }

    pub fn get_mut(&mut self, page_id: PageId) -> Option<&mut Page> {
        if !self.pages.contains_key(&page_id) {
            self.misses += 1;
            return None;
        }
        self.hits += 1;
        self.touch(page_id);
        if let Some(frame) = self.pages.get_mut(&page_id) {
            frame.pin_count += 1;
            frame.page.header.set_dirty(true);
            Some(&mut frame.page)
        } else {
            None
        }
    }

    pub fn insert(&mut self, page: Page) -> bool {
        let page_id = page.id();
        if self.pages.contains_key(&page_id) {
            return false;
        }

        if self.pages.len() >= self.capacity {
            let mut evict_id = None;
            for &id in &self.access_order {
                let can = match self.pages.get(&id) {
                    Some(f) => f.pin_count == 0,
                    None => false,
                };
                if can {
                    evict_id = Some(id);
                    break;
                }
            }
            if let Some(id) = evict_id {
                self.access_order.retain(|&x| x != id);
                self.pages.remove(&id);
                self.evictions += 1;
            }
        }

        self.pages.insert(page_id, BufferFrame {
            page,
            pin_count: 0,
        });
        self.access_order.push_back(page_id);
        true
    }

    pub fn unpin(&mut self, page_id: PageId) {
        if let Some(frame) = self.pages.get_mut(&page_id) {
            frame.pin_count = frame.pin_count.saturating_sub(1);
        }
    }

    fn touch(&mut self, page_id: PageId) {
        if let Some(pos) = self.access_order.iter().position(|&id| id == page_id) {
            self.access_order.remove(pos);
            self.access_order.push_back(page_id);
        }
    }

    pub fn contains(&self, page_id: PageId) -> bool {
        self.pages.contains_key(&page_id)
    }

    pub fn size(&self) -> usize {
        self.pages.len()
    }

    pub fn dirty_pages(&self) -> Vec<PageId> {
        self.pages.iter()
            .filter(|(_, f)| f.page.header.is_dirty())
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn stats(&self) -> PoolStats {
        PoolStats {
            size: self.pages.len(),
            capacity: self.capacity,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            hit_ratio: if self.hits + self.misses > 0 {
                self.hits as f64 / (self.hits + self.misses) as f64 * 100.0
            } else {
                0.0
            },
        }
    }

    pub fn clear(&mut self) {
        self.pages.clear();
        self.access_order.clear();
    }
}

impl Default for BufferPool {
    fn default() -> Self {
        BufferPool::new(DEFAULT_POOL_SIZE)
    }
}

#[derive(Debug, Clone)]
pub struct PoolStats {
    pub size: usize,
    pub capacity: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub hit_ratio: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::page::PageType;

    #[test]
    fn test_pool_insert_and_get() {
        let mut pool = BufferPool::new(10);
        let page = Page::new(1, PageType::Data);
        assert!(pool.insert(page));
        assert!(pool.contains(1));
        assert_eq!(pool.size(), 1);
    }

    #[test]
    fn test_pool_lru_eviction() {
        let mut pool = BufferPool::new(3);
        assert!(pool.insert(Page::new(0, PageType::Data)));
        assert!(pool.insert(Page::new(1, PageType::Data)));
        assert!(pool.insert(Page::new(2, PageType::Data)));
        assert_eq!(pool.size(), 3);

        pool.get(0); // touch 0 → MRU

        assert!(pool.insert(Page::new(3, PageType::Data)));
        assert_eq!(pool.size(), 3, "pool should evict to stay at capacity");
        assert!(pool.contains(0), "page 0 was MRU, should survive");
        assert!(!pool.contains(1), "page 1 was LRU, should be evicted");
        assert!(pool.contains(2));
        assert!(pool.contains(3));
    }

    #[test]
    fn test_pool_stats() {
        let mut pool = BufferPool::new(10);
        pool.insert(Page::new(1, PageType::Data));
        pool.get(1);
        pool.get(2);
        let s = pool.stats();
        assert_eq!(s.hits, 1);
        assert_eq!(s.misses, 1);
    }

    #[test]
    fn test_dirty_pages() {
        let mut pool = BufferPool::new(10);
        pool.insert(Page::new(1, PageType::Data));
        pool.get_mut(1).unwrap();
        assert!(!pool.dirty_pages().is_empty());
    }

    #[test]
    fn test_pool_duplicate_insert() {
        let mut pool = BufferPool::new(10);
        assert!(pool.insert(Page::new(1, PageType::Data)));
        assert!(!pool.insert(Page::new(1, PageType::Data)));
    }
}

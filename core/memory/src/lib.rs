pub use hyperql_core::storage::buffer_pool::{BufferPool, PoolStats};
pub use hyperql_core::storage::page::{Page, PageHeader, PageId, PageType, PAGE_SIZE};

use std::collections::HashMap;

pub struct MemoryManager {
    pool: BufferPool,
    allocated_pages: HashMap<PageId, PageType>,
}

impl MemoryManager {
    pub fn new(capacity: usize) -> Self {
        MemoryManager {
            pool: BufferPool::new(capacity),
            allocated_pages: HashMap::new(),
        }
    }

    pub fn allocate_page(&mut self, page_id: PageId, page_type: PageType) -> Page {
        self.allocated_pages.insert(page_id, page_type);
        let page = Page::new(page_id, page_type);
        self.pool.insert(page);
        self.pool.get_mut(page_id).unwrap().clone()
    }

    pub fn release_page(&mut self, page_id: PageId) {
        self.allocated_pages.remove(&page_id);
        self.pool.clear();
    }

    pub fn pin_page(&mut self, page_id: PageId) -> Option<Page> {
        self.pool.get(page_id).cloned()
    }

    pub fn unpin_page(&mut self, page_id: PageId) {
        self.pool.unpin(page_id);
    }

    pub fn get_page(&mut self, page_id: PageId) -> Option<&mut Page> {
        self.pool.get_mut(page_id)
    }

    pub fn contains(&self, page_id: PageId) -> bool {
        self.pool.contains(page_id)
    }

    pub fn flush_dirty(&mut self) -> Vec<PageId> {
        self.pool.dirty_pages()
    }

    pub fn stats(&self) -> PoolStats {
        self.pool.stats()
    }

    pub fn allocated_pages(&self) -> &HashMap<PageId, PageType> {
        &self.allocated_pages
    }

    pub fn total_allocated(&self) -> usize {
        self.allocated_pages.len()
    }

    pub fn clear(&mut self) {
        self.allocated_pages.clear();
        self.pool.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_manager_new() {
        let mm = MemoryManager::new(100);
        assert_eq!(mm.total_allocated(), 0);
        assert_eq!(mm.stats().capacity, 100);
    }

    #[test]
    fn test_allocate_and_get() {
        let mut mm = MemoryManager::new(100);
        let page = mm.allocate_page(1, PageType::Data);
        assert_eq!(page.id(), 1);
        assert_eq!(mm.total_allocated(), 1);
        assert!(mm.contains(1));
    }

    #[test]
    fn test_release_page() {
        let mut mm = MemoryManager::new(100);
        mm.allocate_page(42, PageType::Index);
        assert_eq!(mm.total_allocated(), 1);
        mm.release_page(42);
        assert_eq!(mm.total_allocated(), 0);
        assert!(!mm.contains(42));
    }

    #[test]
    fn test_pin_unpin() {
        let mut mm = MemoryManager::new(100);
        mm.allocate_page(7, PageType::Data);
        let pinned = mm.pin_page(7);
        assert!(pinned.is_some());
        mm.unpin_page(7);
    }

    #[test]
    fn test_stats() {
        let mut mm = MemoryManager::new(500);
        for i in 0..10 {
            mm.allocate_page(i as u64, PageType::Data);
        }
        let s = mm.stats();
        assert_eq!(s.capacity, 500);
        assert_eq!(s.size, 10);
    }
}

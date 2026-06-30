use std::fmt;

pub const PAGE_SIZE: usize = 8192; // 8 KB — стандартный размер страницы как в PostgreSQL
pub const PAGE_SIZE_U64: u64 = 8192;
pub const PAGE_HEADER_SIZE: usize = 32;

pub type PageId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageType {
    Data,      // heap data page
    Index,     // index page
    Meta,      // metadata page
    Catalog,   // system catalog page
    WAL,       // WAL segment page
    Free,      // free/unallocated
}

impl fmt::Display for PageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PageType::Data => write!(f, "DATA"),
            PageType::Index => write!(f, "INDEX"),
            PageType::Meta => write!(f, "META"),
            PageType::Catalog => write!(f, "CATALOG"),
            PageType::WAL => write!(f, "WAL"),
            PageType::Free => write!(f, "FREE"),
        }
    }
}

/// Заголовок страницы (32 байта)
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PageHeader {
    pub page_id: PageId,          // 8
    pub page_type: u8,            // 1
    pub flags: u8,                // 1 (dirty, etc.)
    pub free_start: u16,          // 2 — смещение свободного места
    pub free_end: u16,            // 2 — конец свободного места
    pub slot_count: u16,          // 2 — количество слотов
    pub _padding: [u8; 6],        // 6
    pub checksum: u32,            // 4
    pub lsn: u64,                 // 6 — последний WAL sequence number (8 bytes overlaps with padding)
    // total: 32
}

impl PageHeader {
    pub fn new(page_id: PageId, page_type: PageType) -> Self {
        PageHeader {
            page_id,
            page_type: page_type as u8,
            flags: 0,
            free_start: PAGE_HEADER_SIZE as u16,
            free_end: PAGE_SIZE as u16,
            slot_count: 0,
            _padding: [0; 6],
            checksum: 0,
            lsn: 0,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.flags & 0x01 != 0
    }

    pub fn set_dirty(&mut self, dirty: bool) {
        if dirty {
            self.flags |= 0x01;
        } else {
            self.flags &= !0x01;
        }
    }
}

/// Страница — 8 KB сырых данных
#[derive(Debug, Clone)]
pub struct Page {
    pub header: PageHeader,
    pub data: Vec<u8>,
}

impl Page {
    pub fn new(page_id: PageId, page_type: PageType) -> Self {
        let header = PageHeader::new(page_id, page_type);
        let mut data = vec![0u8; PAGE_SIZE];
        let header_bytes = unsafe {
            std::slice::from_raw_parts(
                &header as *const PageHeader as *const u8,
                PAGE_HEADER_SIZE,
            )
        };
        data[..PAGE_HEADER_SIZE].copy_from_slice(header_bytes);
        Page {
            header: PageHeader::new(page_id, page_type),
            data,
        }
    }

    pub fn id(&self) -> PageId { self.header.page_id }

    pub fn page_type(&self) -> PageType {
        match self.header.page_type {
            0 => PageType::Data,
            1 => PageType::Index,
            2 => PageType::Meta,
            3 => PageType::Catalog,
            4 => PageType::WAL,
            _ => PageType::Free,
        }
    }

    /// Записать данные в слот
    pub fn write_slot(&mut self, slot_data: &[u8]) -> Option<u16> {
        let needed = slot_data.len() as u16;
        let free_space = self.header.free_end - self.header.free_start;
        if needed > free_space {
            return None;
        }
        let slot_pos = self.header.free_end - needed;
        self.data[slot_pos as usize..slot_pos as usize + needed as usize].copy_from_slice(slot_data);
        self.header.free_end = slot_pos;
        self.header.slot_count += 1;
        Some(slot_pos)
    }

    /// Прочитать слот по позиции
    pub fn read_slot(&self, pos: u16, len: u16) -> Option<&[u8]> {
        let start = pos as usize;
        let end = start + len as usize;
        if end > PAGE_SIZE {
            return None;
        }
        Some(&self.data[start..end])
    }

    /// Свободное место на странице
    pub fn free_space(&self) -> u16 {
        self.header.free_end - self.header.free_start
    }

    /// Размер используемых данных
    pub fn used_space(&self) -> u16 {
        PAGE_SIZE as u16 - self.free_space() - PAGE_HEADER_SIZE as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_creation() {
        let page = Page::new(1, PageType::Data);
        assert_eq!(page.id(), 1);
        assert_eq!(page.page_type(), PageType::Data);
        assert_eq!(page.data.len(), PAGE_SIZE);
        assert_eq!(page.header.free_start, PAGE_HEADER_SIZE as u16);
    }

    #[test]
    fn test_page_write_slot() {
        let mut page = Page::new(1, PageType::Data);
        let data = b"hello hyperql";
        let pos = page.write_slot(data).unwrap();
        assert!(pos > 0);
        let read = page.read_slot(pos, data.len() as u16).unwrap();
        assert_eq!(read, data);
    }

    #[test]
    fn test_page_free_space_after_write() {
        let mut page = Page::new(1, PageType::Data);
        let initial = page.free_space();
        page.write_slot(b"test data");
        assert!(page.free_space() < initial);
    }

    #[test]
    fn test_page_dirty_flag() {
        let mut page = Page::new(1, PageType::Data);
        assert!(!page.header.is_dirty());
        page.header.set_dirty(true);
        assert!(page.header.is_dirty());
        page.header.set_dirty(false);
        assert!(!page.header.is_dirty());
    }
}

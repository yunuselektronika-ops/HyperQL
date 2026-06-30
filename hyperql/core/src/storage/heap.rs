use crate::storage::page::{Page, PageId, PageType, PAGE_SIZE};

/// Организация кучи — строки хранятся на страницах данных
pub struct HeapFile {
    num_pages: u64,
    page_size: u16,
}

impl HeapFile {
    pub fn new() -> Self {
        HeapFile {
            num_pages: 0,
            page_size: PAGE_SIZE as u16,
        }
    }

    /// Вставить запись в кучу (выбрать страницу для вставки)
    pub fn insert_record<'a>(
        &self,
        pages: &mut Vec<&'a mut Page>,
        record: &[u8],
    ) -> Result<(PageId, u16), String> {
        for page in pages.iter_mut() {
            if page.page_type() == PageType::Data {
                if let Some(slot_pos) = page.write_slot(record) {
                    return Ok((page.id(), slot_pos));
                }
            }
        }
        Err("No space available in any page".into())
    }

    /// Прочитать запись по page_id и slot позиции
    pub fn read_record<'a>(
        &self,
        page: &'a Page,
        slot_pos: u16,
        record_len: u16,
    ) -> Option<&'a [u8]> {
        page.read_slot(slot_pos, record_len)
    }

    /// Получить количество занятых страниц
    pub fn page_count(&self) -> u64 {
        self.num_pages
    }

    pub fn set_page_count(&mut self, count: u64) {
        self.num_pages = count;
    }
}

impl Default for HeapFile {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::page::Page;

    #[test]
    fn test_heap_insert_and_read() {
        let heap = HeapFile::new();
        let mut page = Page::new(0, PageType::Data);
        let mut pages = vec![&mut page];

        let record = b"hyperql heap record";
        let (page_id, slot) = heap.insert_record(&mut pages, record).unwrap();
        assert_eq!(page_id, 0);

        let read = heap.read_record(&page, slot, record.len() as u16).unwrap();
        assert_eq!(read, record);
    }

    #[test]
    fn test_heap_multiple_records() {
        let heap = HeapFile::new();
        let mut page = Page::new(0, PageType::Data);
        let mut pages = vec![&mut page];

        let r1 = heap.insert_record(&mut pages, b"record1").unwrap();
        let r2 = heap.insert_record(&mut pages, b"record2").unwrap();
        let r3 = heap.insert_record(&mut pages, b"record3").unwrap();

        assert_eq!(heap.read_record(&page, r1.1, 7).unwrap(), b"record1");
        assert_eq!(heap.read_record(&page, r2.1, 7).unwrap(), b"record2");
        assert_eq!(heap.read_record(&page, r3.1, 7).unwrap(), b"record3");
    }
}

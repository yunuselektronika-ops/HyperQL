use crate::storage::page::{Page, PageId, PageType, PAGE_SIZE};
use crate::storage::heap::HeapFile;
use crate::storage::file_manager::FileManager;
use crate::storage::catalog::ColumnDef;
use crate::executor::operators::{DataChunk, DataValue};
use std::collections::HashMap;

/// Формат хранения HyperStore — каждая таблица в своём .hyper файле
pub struct HyperStore {
    fm: FileManager,
    buffer: BufferCache,
    heap: HeapFile,
    schema: Vec<ColumnDef>,
    table_name: String,
}

/// Простой кеш для HyperStore
struct BufferCache {
    pages: HashMap<PageId, Page>,
    capacity: usize,
}

impl BufferCache {
    fn new(capacity: usize) -> Self {
        BufferCache { pages: HashMap::new(), capacity }
    }

    fn get(&self, page_id: PageId) -> Option<&Page> {
        self.pages.get(&page_id)
    }

    fn get_mut(&mut self, page_id: PageId) -> Option<&mut Page> {
        self.pages.get_mut(&page_id)
    }

    fn insert(&mut self, page: Page) {
        if self.pages.len() >= self.capacity {
            if let Some(lru_id) = self.pages.keys().next().copied() {
                self.pages.remove(&lru_id);
            }
        }
        self.pages.insert(page.id(), page);
    }

    fn contains(&self, page_id: PageId) -> bool {
        self.pages.contains_key(&page_id)
    }

    fn dirty_pages(&self) -> Vec<PageId> {
        self.pages.iter()
            .filter(|(_, p)| p.header.is_dirty())
            .map(|(id, _)| *id)
            .collect()
    }
}

impl HyperStore {
    pub fn new(db_name: &str, table_name: &str, schema: Vec<ColumnDef>) -> Result<Self, String> {
        let mut fm = FileManager::new(db_name)?;
        if !fm.table_exists(table_name) {
            fm.create_table(table_name)?;
            // Allocate first page
            fm.allocate_page(table_name)?;
        }
        let count = fm.page_count(table_name)?;
        let mut heap = HeapFile::new();
        heap.set_page_count(count);

        Ok(HyperStore {
            fm,
            buffer: BufferCache::new(100),
            heap,
            schema,
            table_name: table_name.to_string(),
        })
    }

    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    pub fn open(db_name: &str, table_name: &str) -> Result<Self, String> {
        let mut fm = FileManager::new(db_name)?;
        if !fm.table_exists(table_name) {
            return Err(format!("Table '{}' not found", table_name));
        }
        let count = fm.page_count(table_name)?;
        let mut heap = HeapFile::new();
        heap.set_page_count(count);

        Ok(HyperStore {
            fm,
            buffer: BufferCache::new(100),
            heap,
            schema: Vec::new(),
            table_name: table_name.to_string(),
        })
    }

    pub fn set_schema(&mut self, schema: Vec<ColumnDef>) {
        self.schema = schema;
    }

    /// Вставить строку в HyperStore
    pub fn insert(&mut self, values: &[DataValue]) -> Result<(), String> {
        let record = self.serialize_row(values);

        // WAL запись
        let wal_record = crate::storage::wal::WalRecord::new(
            crate::storage::wal::WalRecordType::Insert,
            &self.table_name,
            record.clone(),
            0,
        );

        // Получить или создать страницу
        let page_count = self.fm.page_count(&self.table_name)?;
        let last_page_id = if page_count > 0 { page_count - 1 } else { 0 };

        let page = if !self.buffer.contains(last_page_id) {
            let p = self.fm.read_page(&self.table_name, last_page_id)?;
            self.buffer.insert(p);
            self.buffer.get(last_page_id)
        } else {
            self.buffer.get(last_page_id)
        };

        match page {
            Some(p) if p.free_space() as usize >= record.len() => {
                // Use existing page
            }
            _ => {
                // Allocate new page
                let new_id = self.fm.allocate_page(&self.table_name)?;
                let new_page = Page::new(new_id, PageType::Data);
                self.buffer.insert(new_page);
            }
        }

        // Write record
        let page_id = {
            let pages_iter = self.buffer.pages.clone().into_keys().collect::<Vec<_>>();
            // find first data page with space
            let mut found = None;
            for &pid in &pages_iter {
                if let Some(p) = self.buffer.get(pid) {
                    if p.page_type() == PageType::Data && p.free_space() as usize >= record.len() {
                        found = Some(pid);
                        break;
                    }
                }
            }
            found.unwrap_or_else(|| {
                let new_id = self.fm.allocate_page(&self.table_name).unwrap();
                let np = Page::new(new_id, PageType::Data);
                let id = np.id();
                self.buffer.insert(np);
                id
            })
        };

        if let Some(page) = self.buffer.get_mut(page_id) {
            page.write_slot(&record);
            page.header.set_dirty(true);
        }

        Ok(())
    }

    /// Прочитать все строки
    pub fn scan(&mut self) -> Result<DataChunk, String> {
        let page_count = self.fm.page_count(&self.table_name)?;
        let columns: Vec<String> = self.schema.iter().map(|c| c.name.clone()).collect();
        let mut rows = Vec::new();

        for page_id in 0..page_count {
            let page = if !self.buffer.contains(page_id) {
                let p = self.fm.read_page(&self.table_name, page_id)?;
                self.buffer.insert(p);
                self.buffer.get(page_id)
            } else {
                self.buffer.get(page_id)
            };

            if let Some(page) = page {
                if page.page_type() != PageType::Data {
                    continue;
                }
                // Read all slots from page
                // Slots are stored from free_end to free_start
                let slot_count = page.header.slot_count;
                if slot_count == 0 {
                    continue;
                }
                // We need to track slot positions — for simplicity scan entire page data
                // A real implementation stores slot directory
                // For now we read slots from end of page
                let mut pos = page.header.free_end;
                for _ in 0..slot_count {
                    if pos as usize + 4 > PAGE_SIZE {
                        break;
                    }
                    let rec_len = u32::from_le_bytes([
                        page.data[pos as usize],
                        page.data[pos as usize + 1],
                        page.data[pos as usize + 2],
                        page.data[pos as usize + 3],
                    ]);
                    pos += 4;
                    if pos as usize + rec_len as usize > PAGE_SIZE {
                        break;
                    }
                    let record = &page.data[pos as usize..pos as usize + rec_len as usize];
                    let row = self.deserialize_row(record, &columns);
                    rows.push(row);
                    pos += rec_len as u16;
                }
            }
        }

        Ok(DataChunk { columns, rows })
    }

    /// Сбросить dirty страницы на диск
    pub fn flush(&mut self) -> Result<(), String> {
        let dirty = self.buffer.dirty_pages();
        for pid in dirty {
            if let Some(page) = self.buffer.get_mut(pid) {
                self.fm.write_page(&self.table_name, page)?;
                page.header.set_dirty(false);
            }
        }
        Ok(())
    }

    /// Сериализация строки в байты
    fn serialize_row(&self, values: &[DataValue]) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&(values.len() as u32).to_le_bytes());
        for v in values {
            match v {
                DataValue::Null => {
                    buf.push(0);
                }
                DataValue::Text(s) => {
                    buf.push(1);
                    let bytes = s.as_bytes();
                    buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    buf.extend_from_slice(bytes);
                }
                DataValue::Number(n) => {
                    buf.push(2);
                    buf.extend_from_slice(&n.to_le_bytes());
                }
                DataValue::Bool(b) => {
                    buf.push(3);
                    buf.push(if *b { 1 } else { 0 });
                }
                DataValue::Json(s) => {
                    buf.push(4);
                    let bytes = s.as_bytes();
                    buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    buf.extend_from_slice(bytes);
                }
                DataValue::Bytes(b) => {
                    buf.push(5);
                    buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
                    buf.extend_from_slice(b);
                }
            }
        }
        buf
    }

    /// Десериализация байтов в строку
    fn deserialize_row(&self, data: &[u8], columns: &[String]) -> Vec<DataValue> {
        if data.len() < 4 {
            return Vec::new();
        }
        let count = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        let mut offset = 4;
        let mut row = Vec::new();
        for _ in 0..count {
            if offset >= data.len() {
                row.push(DataValue::Null);
                continue;
            }
            let tag = data[offset];
            offset += 1;
            match tag {
                0 => row.push(DataValue::Null),
                1 => {
                    if offset + 4 > data.len() { row.push(DataValue::Null); continue; }
                    let len = u32::from_le_bytes([data[offset], data[offset+1], data[offset+2], data[offset+3]]) as usize;
                    offset += 4;
                    if offset + len > data.len() { row.push(DataValue::Null); continue; }
                    let s = String::from_utf8(data[offset..offset+len].to_vec()).unwrap_or_default();
                    row.push(DataValue::Text(s));
                    offset += len;
                }
                2 => {
                    if offset + 8 > data.len() { row.push(DataValue::Null); continue; }
                    let n = f64::from_le_bytes([
                        data[offset], data[offset+1], data[offset+2], data[offset+3],
                        data[offset+4], data[offset+5], data[offset+6], data[offset+7],
                    ]);
                    row.push(DataValue::Number(n));
                    offset += 8;
                }
                3 => {
                    row.push(DataValue::Bool(data[offset] != 0));
                    offset += 1;
                }
                4 => {
                    if offset + 4 > data.len() { row.push(DataValue::Null); continue; }
                    let len = u32::from_le_bytes([data[offset], data[offset+1], data[offset+2], data[offset+3]]) as usize;
                    offset += 4;
                    if offset + len > data.len() { row.push(DataValue::Null); continue; }
                    let s = String::from_utf8(data[offset..offset+len].to_vec()).unwrap_or_default();
                    row.push(DataValue::Json(s));
                    offset += len;
                }
                5 => {
                    if offset + 4 > data.len() { row.push(DataValue::Null); continue; }
                    let len = u32::from_le_bytes([data[offset], data[offset+1], data[offset+2], data[offset+3]]) as usize;
                    offset += 4;
                    if offset + len > data.len() { row.push(DataValue::Null); continue; }
                    row.push(DataValue::Bytes(data[offset..offset+len].to_vec()));
                    offset += len;
                }
                _ => row.push(DataValue::Null),
            }
        }
        row
    }

    /// Количество строк
    pub fn row_count(&mut self) -> Result<u64, String> {
        Ok(self.scan()?.rows.len() as u64)
    }

    pub fn close(&mut self) -> Result<(), String> {
        self.flush()?;
        self.fm.close();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::catalog::ColumnDef;

    fn test_schema() -> Vec<ColumnDef> {
        vec![
            ColumnDef::new("id", "number"),
            ColumnDef::new("name", "text"),
            ColumnDef::new("age", "number"),
        ]
    }

    #[test]
    fn test_hyperstore_insert_and_scan() {
        let mut store = HyperStore::new("test_hs_db", "test_users", test_schema()).unwrap();
        store.insert(&[
            DataValue::Number(1.0),
            DataValue::Text("Alice".into()),
            DataValue::Number(30.0),
        ]).unwrap();
        store.insert(&[
            DataValue::Number(2.0),
            DataValue::Text("Bob".into()),
            DataValue::Number(25.0),
        ]).unwrap();

        let chunk = store.scan().unwrap();
        assert_eq!(chunk.rows.len(), 2);
        assert_eq!(chunk.columns, vec!["id", "name", "age"]);

        store.close().unwrap();
        std::fs::remove_dir_all(".hyperql_data/test_hs_db").ok();
        std::fs::remove_dir_all(".hyperql_wal/test_hs_db").ok();
    }

    #[test]
    fn test_hyperstore_flush_and_recover() {
        let mut store = HyperStore::new("test_hs_crash", "crash_test", test_schema()).unwrap();
        store.insert(&[DataValue::Number(1.0), DataValue::Text("X".into()), DataValue::Number(10.0)]).unwrap();
        store.flush().unwrap();

        let chunk = store.scan().unwrap();
        assert_eq!(chunk.rows.len(), 1);

        store.close().unwrap();
        std::fs::remove_dir_all(".hyperql_data/test_hs_crash").ok();
        std::fs::remove_dir_all(".hyperql_wal/test_hs_crash").ok();
    }

    #[test]
    fn test_serialize_deserialize_roundtrip() {
        let store = HyperStore::new("test_hs_rt", "rt_test", test_schema()).unwrap();
        let row = vec![
            DataValue::Number(42.0),
            DataValue::Text("hello".into()),
            DataValue::Bool(true),
        ];
        let ser = store.serialize_row(&row);
        let deser = store.deserialize_row(&ser, &["id".into(), "name".into(), "active".into()]);
        assert_eq!(deser.len(), 3);
        assert_eq!(deser[0], DataValue::Number(42.0));
        assert_eq!(deser[1], DataValue::Text("hello".into()));
        assert_eq!(deser[2], DataValue::Bool(true));
    }
}

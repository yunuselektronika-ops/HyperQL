use std::io::{Read, Write, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use crate::storage::page::{Page, PageId, PageType, PAGE_SIZE, PAGE_SIZE_U64};

static DATA_DIR: &str = ".hyperql_data";

/// Менеджер файлов — чтение/запись страниц на диск
pub struct FileManager {
    db_path: PathBuf,
    files: std::collections::HashMap<String, std::fs::File>,
    page_count: u64,
}

impl FileManager {
    pub fn new(db_name: &str) -> Result<Self, String> {
        let db_path = PathBuf::from(DATA_DIR).join(db_name);
        std::fs::create_dir_all(&db_path)
            .map_err(|e| format!("Cannot create db dir: {}", e))?;
        Ok(FileManager {
            db_path,
            files: std::collections::HashMap::new(),
            page_count: 0,
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Открыть файл таблицы
    pub fn open_table(&mut self, table_name: &str) -> Result<(), String> {
        let path = self.db_path.join(format!("{}.hyper", table_name));
        if self.files.contains_key(table_name) {
            return Ok(());
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("Cannot open table file: {}", e))?;
        self.files.insert(table_name.to_string(), file);
        Ok(())
    }

    /// Создать новый файл таблицы
    pub fn create_table(&mut self, table_name: &str) -> Result<(), String> {
        let path = self.db_path.join(format!("{}.hyper", table_name));
        if path.exists() {
            return Err(format!("Table '{}' already exists", table_name));
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("Cannot create table file: {}", e))?;
        self.files.insert(table_name.to_string(), file);
        Ok(())
    }

    /// Удалить файл таблицы
    pub fn drop_table(&mut self, table_name: &str) -> Result<(), String> {
        self.files.remove(table_name);
        let path = self.db_path.join(format!("{}.hyper", table_name));
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| format!("Cannot drop table file: {}", e))?;
        }
        Ok(())
    }

    /// Прочитать страницу из файла
    pub fn read_page(&mut self, table_name: &str, page_id: PageId) -> Result<Page, String> {
        let file = self.files.get_mut(table_name)
            .ok_or_else(|| format!("Table '{}' not open", table_name))?;

        let offset = page_id * PAGE_SIZE_U64;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| format!("Seek error: {}", e))?;

        let mut data = vec![0u8; PAGE_SIZE];
        file.read_exact(&mut data)
            .map_err(|e| format!("Read error (page {}): {}", page_id, e))?;

        // Deserialize header from first 32 bytes
        let page_type = match data[8] {
            0 => PageType::Data,
            1 => PageType::Index,
            2 => PageType::Meta,
            3 => PageType::Catalog,
            4 => PageType::WAL,
            _ => PageType::Free,
        };

        Ok(Page {
            header: crate::storage::page::PageHeader::new(page_id, page_type),
            data,
        })
    }

    /// Записать страницу на диск
    pub fn write_page(&mut self, table_name: &str, page: &Page) -> Result<(), String> {
        let file = self.files.get_mut(table_name)
            .ok_or_else(|| format!("Table '{}' not open", table_name))?;

        let offset = page.id() * PAGE_SIZE_U64;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| format!("Seek error: {}", e))?;

        file.write_all(&page.data)
            .map_err(|e| format!("Write error: {}", e))?;

        file.flush().map_err(|e| format!("Flush error: {}", e))?;
        Ok(())
    }

    /// Получить количество страниц в файле
    pub fn page_count(&self, table_name: &str) -> Result<u64, String> {
        let path = self.db_path.join(format!("{}.hyper", table_name));
        let metadata = std::fs::metadata(&path)
            .map_err(|e| format!("Cannot get file metadata: {}", e))?;
        Ok(metadata.len() / PAGE_SIZE_U64)
    }

    /// Выделить новую страницу (увеличить файл)
    pub fn allocate_page(&mut self, table_name: &str) -> Result<PageId, String> {
        let count = self.page_count(table_name)?;
        let file = self.files.get_mut(table_name)
            .ok_or_else(|| format!("Table '{}' not open", table_name))?;

        // Расширить файл на одну страницу
        let offset = count * PAGE_SIZE_U64;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| format!("Seek error: {}", e))?;

        let empty = vec![0u8; PAGE_SIZE];
        file.write_all(&empty)
            .map_err(|e| format!("Write error: {}", e))?;
        file.flush().ok();

        Ok(count)
    }

    /// Закрыть все файлы
    pub fn close(&mut self) {
        self.files.clear();
    }

    /// Проверить существование таблицы
    pub fn table_exists(&self, table_name: &str) -> bool {
        let path = self.db_path.join(format!("{}.hyper", table_name));
        path.exists()
    }
}

static WAL_DIR: &str = ".hyperql_wal";

/// WAL файл
pub struct WalFile {
    path: PathBuf,
    file: std::fs::File,
    current_lsn: u64,
}

impl WalFile {
    pub fn new(db_name: &str) -> Result<Self, String> {
        let wal_dir = PathBuf::from(WAL_DIR).join(db_name);
        std::fs::create_dir_all(&wal_dir)
            .map_err(|e| format!("Cannot create WAL dir: {}", e))?;
        let path = wal_dir.join("wal.log");
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&path)
            .map_err(|e| format!("Cannot open WAL: {}", e))?;
        Ok(WalFile { path, file, current_lsn: 0 })
    }

    pub fn append(&mut self, record: &[u8]) -> Result<u64, String> {
        let lsn = self.current_lsn;
        let len = record.len() as u64;
        let mut buf = Vec::new();
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(record);
        self.file.write_all(&buf)
            .map_err(|e| format!("WAL write error: {}", e))?;
        self.file.flush().map_err(|e| format!("WAL flush error: {}", e))?;
        self.current_lsn += 1;
        Ok(lsn)
    }

    pub fn replay(&mut self) -> Result<Vec<Vec<u8>>, String> {
        use std::io::BufReader;

        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .open(&self.path)
            .map_err(|e| format!("Cannot open WAL for replay: {}", e))?;

        let mut records = Vec::new();
        let mut buf = [0u8; 8];

        loop {
            match file.read_exact(&mut buf) {
                Ok(()) => {
                    let len = u64::from_le_bytes(buf) as usize;
                    let mut record = vec![0u8; len];
                    file.read_exact(&mut record).map_err(|e| format!("WAL read error: {}", e))?;
                    records.push(record);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(format!("WAL replay error: {}", e)),
            }
        }
        Ok(records)
    }

    pub fn truncate(&mut self) -> Result<(), String> {
        self.file = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&self.path)
            .map_err(|e| format!("Cannot truncate WAL: {}", e))?;
        self.current_lsn = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_manager_create_and_drop() {
        let mut fm = FileManager::new("test_db_fm").unwrap();
        assert!(fm.create_table("test_table").is_ok());
        assert!(fm.table_exists("test_table"));
        assert!(fm.drop_table("test_table").is_ok());
        assert!(!fm.table_exists("test_table"));
        // cleanup
        std::fs::remove_dir_all(".hyperql_data/test_db_fm").ok();
    }

    #[test]
    fn test_file_manager_write_read_page() {
        let mut fm = FileManager::new("test_db_rw").unwrap();
        fm.create_table("test_rw").unwrap();
        let page_id = fm.allocate_page("test_rw").unwrap();
        assert_eq!(page_id, 0);

        let mut page = fm.read_page("test_rw", page_id).unwrap();
        page.data[100..105].copy_from_slice(b"hello");
        fm.write_page("test_rw", &page).unwrap();

        let read_back = fm.read_page("test_rw", page_id).unwrap();
        assert_eq!(&read_back.data[100..105], b"hello");

        std::fs::remove_dir_all(".hyperql_data/test_db_rw").ok();
    }

    #[test]
    fn test_wal_append_and_replay() {
        let mut wal = WalFile::new("test_wal").unwrap();
        wal.append(b"record1").unwrap();
        wal.append(b"record2").unwrap();
        wal.append(b"record3").unwrap();

        let records = wal.replay().unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0], b"record1");
        assert_eq!(records[1], b"record2");
        assert_eq!(records[2], b"record3");

        std::fs::remove_dir_all(".hyperql_wal/test_wal").ok();
    }

    #[test]
    fn test_wal_truncate() {
        let mut wal = WalFile::new("test_wal_trunc").unwrap();
        wal.append(b"data").unwrap();
        wal.truncate().unwrap();
        let records = wal.replay().unwrap();
        assert!(records.is_empty());

        std::fs::remove_dir_all(".hyperql_wal/test_wal_trunc").ok();
    }
}

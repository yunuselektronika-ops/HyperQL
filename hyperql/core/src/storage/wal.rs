use crate::storage::file_manager::WalFile;

/// Тип записи WAL
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalRecordType {
    Insert = 1,
    Update = 2,
    Delete = 3,
    Begin = 4,
    Commit = 5,
    Rollback = 6,
    CreateTable = 7,
    DropTable = 8,
    Checkpoint = 9,
}

impl WalRecordType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(WalRecordType::Insert),
            2 => Some(WalRecordType::Update),
            3 => Some(WalRecordType::Delete),
            4 => Some(WalRecordType::Begin),
            5 => Some(WalRecordType::Commit),
            6 => Some(WalRecordType::Rollback),
            7 => Some(WalRecordType::CreateTable),
            8 => Some(WalRecordType::DropTable),
            9 => Some(WalRecordType::Checkpoint),
            _ => None,
        }
    }
}

/// Запись WAL
#[derive(Debug, Clone)]
pub struct WalRecord {
    pub record_type: WalRecordType,
    pub table_name: String,
    pub data: Vec<u8>,
    pub transaction_id: u64,
    pub lsn: u64,
}

impl WalRecord {
    pub fn new(record_type: WalRecordType, table: &str, data: Vec<u8>, tx_id: u64) -> Self {
        WalRecord {
            record_type,
            table_name: table.to_string(),
            data,
            transaction_id: tx_id,
            lsn: 0,
        }
    }

    /// Сериализовать в байты
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.push(self.record_type as u8);
        let table_bytes = self.table_name.as_bytes();
        buf.extend_from_slice(&(table_bytes.len() as u16).to_le_bytes());
        buf.extend_from_slice(table_bytes);
        buf.extend_from_slice(&self.transaction_id.to_le_bytes());
        buf.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
        buf.extend_from_slice(&self.data);
        buf
    }

    /// Десериализовать из байтов
    pub fn decode(data: &[u8]) -> Result<(Self, usize), String> {
        if data.len() < 15 {
            return Err("WAL record too short".into());
        }
        let record_type = WalRecordType::from_u8(data[0])
            .ok_or_else(|| format!("Unknown WAL record type: {}", data[0]))?;
        let mut offset = 1;
        let table_len = u16::from_le_bytes([data[offset], data[offset + 1]]) as usize;
        offset += 2;
        let table_name = String::from_utf8(data[offset..offset + table_len].to_vec())
            .map_err(|e| format!("Invalid table name: {}", e))?;
        offset += table_len;
        let tx_id = u64::from_le_bytes([
            data[offset], data[offset+1], data[offset+2], data[offset+3],
            data[offset+4], data[offset+5], data[offset+6], data[offset+7],
        ]);
        offset += 8;
        let data_len = u32::from_le_bytes([
            data[offset], data[offset+1], data[offset+2], data[offset+3],
        ]) as usize;
        offset += 4;
        let record_data = data[offset..offset + data_len].to_vec();
        offset += data_len;

        Ok((WalRecord {
            record_type,
            table_name,
            data: record_data,
            transaction_id: tx_id,
            lsn: 0,
        }, offset))
    }
}

/// Менеджер WAL
pub struct WalManager {
    wal_file: WalFile,
    current_lsn: u64,
}

impl WalManager {
    pub fn new(db_name: &str) -> Result<Self, String> {
        let wal_file = WalFile::new(db_name)?;
        Ok(WalManager { wal_file, current_lsn: 0 })
    }

    /// Записать запись в WAL
    pub fn write_record(&mut self, record: &WalRecord) -> Result<u64, String> {
        let encoded = record.encode();
        let lsn = self.wal_file.append(&encoded)?;
        self.current_lsn = lsn;
        Ok(lsn)
    }

    /// Восстановить все записи после сбоя
    pub fn recover(&mut self) -> Result<Vec<WalRecord>, String> {
        let raw_records = self.wal_file.replay()?;
        let mut records = Vec::new();
        for raw in &raw_records {
            match WalRecord::decode(raw) {
                Ok((record, _)) => records.push(record),
                Err(e) => eprintln!("WAL decode error during recovery: {}", e),
            }
        }
        Ok(records)
    }

    /// Создать checkpoint (очистить WAL)
    pub fn checkpoint(&mut self) -> Result<(), String> {
        let rec = WalRecord::new(WalRecordType::Checkpoint, "", vec![], 0);
        self.write_record(&rec)?;
        self.wal_file.truncate()?;
        self.current_lsn = 0;
        Ok(())
    }

    pub fn current_lsn(&self) -> u64 {
        self.current_lsn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wal_record_encode_decode() {
        let rec = WalRecord::new(
            WalRecordType::Insert,
            "users",
            b"test data".to_vec(),
            42,
        );
        let encoded = rec.encode();
        let (decoded, _) = WalRecord::decode(&encoded).unwrap();
        assert_eq!(decoded.record_type, WalRecordType::Insert);
        assert_eq!(decoded.table_name, "users");
        assert_eq!(decoded.data, b"test data");
        assert_eq!(decoded.transaction_id, 42);
    }

    #[test]
    fn test_wal_write_and_recover() {
        let mut wal = WalManager::new("test_wal_mgr").unwrap();
        wal.write_record(&WalRecord::new(WalRecordType::Insert, "t1", vec![1,2,3], 1)).unwrap();
        wal.write_record(&WalRecord::new(WalRecordType::Update, "t1", vec![4,5,6], 1)).unwrap();
        wal.write_record(&WalRecord::new(WalRecordType::Commit, "t1", vec![], 1)).unwrap();

        let recovered = wal.recover().unwrap();
        assert_eq!(recovered.len(), 3);
        assert_eq!(recovered[0].record_type, WalRecordType::Insert);
        assert_eq!(recovered[1].record_type, WalRecordType::Update);
        assert_eq!(recovered[2].record_type, WalRecordType::Commit);

        std::fs::remove_dir_all(".hyperql_wal/test_wal_mgr").ok();
    }

    #[test]
    fn test_wal_checkpoint() {
        let mut wal = WalManager::new("test_wal_cp").unwrap();
        wal.write_record(&WalRecord::new(WalRecordType::Insert, "t1", vec![], 1)).unwrap();
        wal.checkpoint().unwrap();
        let recovered = wal.recover().unwrap();
        assert!(recovered.is_empty());

        std::fs::remove_dir_all(".hyperql_wal/test_wal_cp").ok();
    }
}

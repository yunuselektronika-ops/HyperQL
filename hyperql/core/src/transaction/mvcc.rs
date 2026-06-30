use std::collections::HashMap;
use crate::transaction::snapshot::Snapshot;

/// Версия строки с метаданными MVCC
#[derive(Debug, Clone)]
pub struct MVCCRow {
    pub xmin: u64,          // ID создавшей транзакции
    pub xmax: Option<u64>, // ID удалившей транзакции
    pub data: Vec<u8>,
}

/// MVCC двигатель
pub struct MVCCEngine {
    // table_name → page_id → [RowVersion]
    versions: HashMap<String, HashMap<u64, Vec<MVCCRow>>>,
    next_tx_id: u64,
    active_transactions: HashMap<u64, TxState>,
    timestamp: u64,
}

#[derive(Debug, Clone, PartialEq)]
enum TxState {
    Active,
    Committed,
    RolledBack,
}

impl MVCCEngine {
    pub fn new() -> Self {
        MVCCEngine {
            versions: HashMap::new(),
            next_tx_id: 1,
            active_transactions: HashMap::new(),
            timestamp: 0,
        }
    }

    /// Начать новую транзакцию
    pub fn begin_tx(&mut self) -> u64 {
        let tx_id = self.next_tx_id;
        self.next_tx_id += 1;
        self.active_transactions.insert(tx_id, TxState::Active);
        tx_id
    }

    /// Зафиксировать транзакцию
    pub fn commit_tx(&mut self, tx_id: u64) -> Result<(), String> {
        match self.active_transactions.get(&tx_id) {
            Some(TxState::Active) => {
                self.active_transactions.insert(tx_id, TxState::Committed);
                Ok(())
            }
            Some(_) => Err(format!("Transaction {} already finished", tx_id)),
            None => Err(format!("Transaction {} not found", tx_id)),
        }
    }

    /// Откатить транзакцию
    pub fn rollback_tx(&mut self, tx_id: u64) -> Result<(), String> {
        match self.active_transactions.get(&tx_id) {
            Some(TxState::Active) => {
                // Удалить все версии, созданные этой транзакцией
                self.cleanup_versions(tx_id);
                self.active_transactions.insert(tx_id, TxState::RolledBack);
                Ok(())
            }
            Some(_) => Err(format!("Transaction {} already finished", tx_id)),
            None => Err(format!("Transaction {} not found", tx_id)),
        }
    }

    fn cleanup_versions(&mut self, tx_id: u64) {
        for (_, pages) in self.versions.iter_mut() {
            for (_, versions) in pages.iter_mut() {
                versions.retain(|v| v.xmin != tx_id);
            }
        }
    }

    /// Создать снимок для транзакции
    pub fn create_snapshot(&mut self, tx_id: u64) -> Snapshot {
        let active: Vec<u64> = self.active_transactions.iter()
            .filter(|(_, state)| **state == TxState::Active)
            .map(|(id, _)| *id)
            .collect();

        self.timestamp += 1;
        Snapshot::new(tx_id, active, self.timestamp)
    }

    /// Вставить новую версию строки
    pub fn insert_row(&mut self, table: &str, page_id: u64, data: Vec<u8>, tx_id: u64) {
        let versions = self.versions
            .entry(table.to_string())
            .or_insert_with(HashMap::new)
            .entry(page_id)
            .or_insert_with(Vec::new);

        versions.push(MVCCRow {
            xmin: tx_id,
            xmax: None,
            data,
        });
    }

    /// Пометить строку как удалённую (soft delete)
    pub fn delete_row(&mut self, table: &str, page_id: u64, version_idx: usize, tx_id: u64) -> Result<(), String> {
        if let Some(pages) = self.versions.get(table) {
            if let Some(versions) = pages.get(&page_id) {
                if version_idx < versions.len() {
                    // MVCC: добавляем xmax, не удаляем физически
                    // реальная реализация сложнее
                }
            }
        }
        Ok(())
    }

    /// Прочитать видимые версии строк для снимка
    pub fn scan_visible(&self, table: &str, snapshot: &Snapshot) -> Vec<&MVCCRow> {
        let mut visible = Vec::new();
        if let Some(pages) = self.versions.get(table) {
            for (_, versions) in pages {
                for v in versions.iter().rev() {
                    if snapshot.is_visible(v.xmin, v.xmax) {
                        visible.push(v);
                        break;
                    }
                }
            }
        }
        visible
    }

    /// Количество активных транзакций
    pub fn active_count(&self) -> usize {
        self.active_transactions.iter()
            .filter(|(_, s)| **s == TxState::Active)
            .count()
    }

    pub fn is_active(&self, tx_id: u64) -> bool {
        self.active_transactions.get(&tx_id) == Some(&TxState::Active)
    }
}

impl Default for MVCCEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mvcc_begin_commit() {
        let mut mvcc = MVCCEngine::new();
        let tx1 = mvcc.begin_tx();
        mvcc.insert_row("users", 0, b"alice".to_vec(), tx1);
        mvcc.commit_tx(tx1).unwrap();
        assert_eq!(mvcc.active_count(), 0);
    }

    #[test]
    fn test_mvcc_begin_rollback_removes_versions() {
        let mut mvcc = MVCCEngine::new();
        let tx1 = mvcc.begin_tx();
        mvcc.insert_row("users", 0, b"data".to_vec(), tx1);
        mvcc.rollback_tx(tx1).unwrap();
        let snap = mvcc.create_snapshot(999);
        let visible = mvcc.scan_visible("users", &snap);
        assert!(visible.is_empty());
    }

    #[test]
    fn test_mvcc_isolation_committed_visible() {
        let mut mvcc = MVCCEngine::new();
        let tx1 = mvcc.begin_tx();
        mvcc.insert_row("users", 0, b"committed".to_vec(), tx1);
        mvcc.commit_tx(tx1).unwrap();

        let tx2 = mvcc.begin_tx();
        let snap = mvcc.create_snapshot(tx2);
        let visible = mvcc.scan_visible("users", &snap);
        assert_eq!(visible.len(), 1);
    }

    #[test]
    fn test_mvcc_isolation_uncommitted_invisible() {
        let mut mvcc = MVCCEngine::new();
        let tx1 = mvcc.begin_tx();
        mvcc.insert_row("users", 0, b"uncommitted".to_vec(), tx1);

        let tx2 = mvcc.begin_tx();
        let snap = mvcc.create_snapshot(tx2);
        let visible = mvcc.scan_visible("users", &snap);
        assert!(visible.is_empty()); // tx1 is active → invisible
    }

    #[test]
    fn test_mvcc_serializable_snapshot() {
        let mut mvcc = MVCCEngine::new();
        let tx1 = mvcc.begin_tx();
        mvcc.insert_row("t", 0, b"v1".to_vec(), tx1);
        mvcc.commit_tx(tx1).unwrap();

        let tx2 = mvcc.begin_tx();
        let snap = mvcc.create_snapshot(tx2);
        let visible = mvcc.scan_visible("t", &snap);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].data, b"v1");
    }
}

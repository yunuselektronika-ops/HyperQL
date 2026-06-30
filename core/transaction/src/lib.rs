pub use hyperql_core::transaction::mvcc::{MVCCEngine, MVCCRow};
pub use hyperql_core::transaction::snapshot::Snapshot;

use std::collections::HashMap;

pub struct TransactionManager {
    engine: MVCCEngine,
    active_txns: HashMap<u64, TransactionInfo>,
}

struct TransactionInfo {
    snapshot: Snapshot,
}

impl TransactionManager {
    pub fn new() -> Self {
        TransactionManager {
            engine: MVCCEngine::new(),
            active_txns: HashMap::new(),
        }
    }

    pub fn begin(&mut self) -> u64 {
        let tx_id = self.engine.begin_tx();
        let snapshot = self.engine.create_snapshot(tx_id);
        self.active_txns.insert(tx_id, TransactionInfo { snapshot });
        tx_id
    }

    pub fn commit(&mut self, tx_id: u64) -> Result<(), String> {
        if !self.active_txns.contains_key(&tx_id) {
            return Err(format!("Transaction {} not found", tx_id));
        }
        self.engine.commit_tx(tx_id)?;
        self.active_txns.remove(&tx_id);
        Ok(())
    }

    pub fn rollback(&mut self, tx_id: u64) -> Result<(), String> {
        if !self.active_txns.contains_key(&tx_id) {
            return Err(format!("Transaction {} not found", tx_id));
        }
        self.engine.rollback_tx(tx_id)?;
        self.active_txns.remove(&tx_id);
        Ok(())
    }

    pub fn get_snapshot(&self, tx_id: u64) -> Option<&Snapshot> {
        self.active_txns.get(&tx_id).map(|info| &info.snapshot)
    }

    pub fn insert_row(&mut self, table: &str, page_id: u64, data: Vec<u8>, tx_id: u64) -> Result<(), String> {
        if !self.active_txns.contains_key(&tx_id) {
            return Err(format!("Transaction {} is not active", tx_id));
        }
        self.engine.insert_row(table, page_id, data, tx_id);
        Ok(())
    }

    pub fn scan_visible(&self, table: &str, tx_id: u64) -> Result<Vec<&MVCCRow>, String> {
        let snapshot = self.get_snapshot(tx_id)
            .ok_or_else(|| format!("Transaction {} not found", tx_id))?;
        Ok(self.engine.scan_visible(table, snapshot))
    }

    pub fn active_count(&self) -> usize {
        self.active_txns.len()
    }

    pub fn is_active(&self, tx_id: u64) -> bool {
        self.active_txns.contains_key(&tx_id)
    }
}

impl Default for TransactionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_begin_commit() {
        let mut tm = TransactionManager::new();
        let tx = tm.begin();
        assert!(tm.is_active(tx));
        assert_eq!(tm.active_count(), 1);
        tm.commit(tx).unwrap();
        assert!(!tm.is_active(tx));
    }

    #[test]
    fn test_begin_rollback() {
        let mut tm = TransactionManager::new();
        let tx = tm.begin();
        assert!(tm.is_active(tx));
        tm.rollback(tx).unwrap();
        assert_eq!(tm.active_count(), 0);
    }

    #[test]
    fn test_rollback_invalid_tx() {
        let mut tm = TransactionManager::new();
        let result = tm.rollback(999);
        assert!(result.is_err());
    }

    #[test]
    fn test_commit_twice() {
        let mut tm = TransactionManager::new();
        let tx = tm.begin();
        tm.commit(tx).unwrap();
        let result = tm.commit(tx);
        assert!(result.is_err());
    }

    #[test]
    fn test_snapshot_creation() {
        let mut tm = TransactionManager::new();
        let tx1 = tm.begin();
        let tx2 = tm.begin();
        let snap1 = tm.get_snapshot(tx1).unwrap();
        let snap2 = tm.get_snapshot(tx2).unwrap();
        assert_eq!(snap1.transaction_id, tx1);
        assert_eq!(snap2.transaction_id, tx2);
    }

    #[test]
    fn test_insert_and_scan() {
        let mut tm = TransactionManager::new();
        let tx = tm.begin();
        tm.insert_row("users", 0, vec![1, 2, 3], tx).unwrap();
        tm.commit(tx).unwrap();
    }
}

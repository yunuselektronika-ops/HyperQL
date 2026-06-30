use std::collections::HashMap;

// ======================================================================
// HyperQL Transaction Layer
// ======================================================================

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IsolationLevel {
    ReadUncommitted,
    ReadCommitted,
    RepeatableRead,
    Serializable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransactionState {
    Idle,
    Active,
    Committed,
    RolledBack,
    Error,
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub id: u64,
    pub state: TransactionState,
    pub isolation: IsolationLevel,
    pub snapshot: Vec<TableSnapshot>,
}

#[derive(Debug, Clone)]
pub struct TableSnapshot {
    pub name: String,
    pub rows: Vec<(usize, String)>, // упрощённо: позиция → данные
}

/// Менеджер транзакций
pub struct TransactionManager {
    next_id: u64,
    active_transactions: HashMap<u64, Transaction>,
}

impl TransactionManager {
    pub fn new() -> Self {
        TransactionManager {
            next_id: 1,
            active_transactions: HashMap::new(),
        }
    }

    /// BEGIN — начать транзакцию
    pub fn begin(&mut self, isolation: Option<IsolationLevel>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;

        let tx = Transaction {
            id,
            state: TransactionState::Active,
            isolation: isolation.unwrap_or(IsolationLevel::ReadCommitted),
            snapshot: Vec::new(),
        };

        self.active_transactions.insert(id, tx);
        id
    }

    /// COMMIT — зафиксировать транзакцию
    pub fn commit(&mut self, tx_id: u64) -> Result<(), String> {
        let tx = self.active_transactions.get_mut(&tx_id)
            .ok_or_else(|| format!("Transaction {} not found", tx_id))?;

        if tx.state != TransactionState::Active {
            return Err(format!("Transaction {} is not active (state: {:?})", tx_id, tx.state));
        }

        tx.state = TransactionState::Committed;
        Ok(())
    }

    /// ROLLBACK — откатить транзакцию
    pub fn rollback(&mut self, tx_id: u64) -> Result<(), String> {
        let tx = self.active_transactions.get_mut(&tx_id)
            .ok_or_else(|| format!("Transaction {} not found", tx_id))?;

        tx.state = TransactionState::RolledBack;
        Ok(())
    }

    pub fn get_transaction(&self, tx_id: u64) -> Option<&Transaction> {
        self.active_transactions.get(&tx_id)
    }

    pub fn is_active(&self, tx_id: u64) -> bool {
        self.active_transactions.get(&tx_id)
            .map_or(false, |tx| tx.state == TransactionState::Active)
    }

    pub fn active_count(&self) -> usize {
        self.active_transactions.values()
            .filter(|tx| tx.state == TransactionState::Active)
            .count()
    }

    pub fn cleanup(&mut self) {
        self.active_transactions.retain(|_, tx| tx.state == TransactionState::Active);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_begin_commit() {
        let mut tm = TransactionManager::new();
        let tx_id = tm.begin(None);
        assert!(tm.is_active(tx_id));
        assert!(tm.commit(tx_id).is_ok());
        assert!(!tm.is_active(tx_id));
    }

    #[test]
    fn test_begin_rollback() {
        let mut tm = TransactionManager::new();
        let tx_id = tm.begin(None);
        assert!(tm.is_active(tx_id));
        assert!(tm.rollback(tx_id).is_ok());
        assert!(!tm.is_active(tx_id));
    }

    #[test]
    fn test_double_commit_fails() {
        let mut tm = TransactionManager::new();
        let tx_id = tm.begin(None);
        assert!(tm.commit(tx_id).is_ok());
        assert!(tm.commit(tx_id).is_err());
    }

    #[test]
    fn test_multiple_transactions() {
        let mut tm = TransactionManager::new();
        let tx1 = tm.begin(None);
        let tx2 = tm.begin(None);
        assert_eq!(tm.active_count(), 2);
        assert!(tm.commit(tx1).is_ok());
        assert!(tm.rollback(tx2).is_ok());
        assert_eq!(tm.active_count(), 0);
    }

    #[test]
    fn test_isolation_level() {
        let mut tm = TransactionManager::new();
        let tx_id = tm.begin(Some(IsolationLevel::Serializable));
        let tx = tm.get_transaction(tx_id).unwrap();
        assert_eq!(tx.isolation, IsolationLevel::Serializable);
    }
}

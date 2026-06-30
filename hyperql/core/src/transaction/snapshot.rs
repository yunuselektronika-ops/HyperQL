/// Снимок данных для MVCC — изоляция транзакций
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub transaction_id: u64,
    pub active_transactions: Vec<u64>,
    pub created_at: u64,
}

impl Snapshot {
    pub fn new(tx_id: u64, active: Vec<u64>, timestamp: u64) -> Self {
        Snapshot {
            transaction_id: tx_id,
            active_transactions: active,
            created_at: timestamp,
        }
    }

    /// Проверить видимость версии строки для этого снимка
    pub fn is_visible(&self, row_xmin: u64, row_xmax: Option<u64>) -> bool {
        // xmin — ID создавшей транзакции
        // xmax — ID удалившей транзакции (None = активна)

        // Если создана текущей транзакцией — видна
        if row_xmin == self.transaction_id {
            // Если удалена текущей — не видна
            if row_xmax == Some(self.transaction_id) {
                return false;
            }
            return true;
        }

        // Если создана завершённой (committed) транзакцией — видна
        if !self.active_transactions.contains(&row_xmin) {
            // Если удалена завершённой транзакцией — не видна
            if let Some(xmax) = row_xmax {
                if !self.active_transactions.contains(&xmax) {
                    return false;
                }
            }
            return true;
        }

        // Создана активной (незавершённой) транзакцией — не видна
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snapshot_visible_own_tx() {
        let snap = Snapshot::new(1, vec![2, 3], 100);
        assert!(snap.is_visible(1, None));     // own tx, not deleted
        assert!(!snap.is_visible(1, Some(1))); // own tx, deleted by self
    }

    #[test]
    fn test_snapshot_committed_tx_visible() {
        let snap = Snapshot::new(2, vec![3, 4], 100);
        assert!(snap.is_visible(1, None)); // tx 1 is committed (not in active)
    }

    #[test]
    fn test_snapshot_committed_and_deleted() {
        let snap = Snapshot::new(3, vec![4], 100);
        assert!(!snap.is_visible(1, Some(2))); // created by tx1 (committed), deleted by tx2 (committed)
    }

    #[test]
    fn test_snapshot_active_tx_invisible() {
        let snap = Snapshot::new(1, vec![2, 3], 100);
        assert!(!snap.is_visible(2, None)); // tx 2 is active → not visible
    }

    #[test]
    fn test_snapshot_active_deleted_invisible() {
        let snap = Snapshot::new(1, vec![2], 100);
        assert!(!snap.is_visible(2, Some(3))); // created by active tx 2 → not visible
    }
}

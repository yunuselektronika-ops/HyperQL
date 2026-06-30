pub mod postgres_bridge;

use crate::executor::operators::DataChunk;

// ======================================================================
// FFI — Foreign Function Interface для вызова C-кода PostgreSQL
// ======================================================================

/// Результат вызова FFI
#[derive(Debug)]
pub enum FfiResult {
    Success(DataChunk),
    Error(String),
    RowsAffected(u64),
}

/// Статистика FFI вызовов
#[derive(Debug, Default)]
pub struct FfiStats {
    pub calls: u64,
    pub errors: u64,
    pub total_time_ms: f64,
}

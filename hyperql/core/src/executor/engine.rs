use crate::query_plan::*;
use crate::executor::evaluator;
use crate::executor::operators::*;
use crate::executor::index::{IndexStore, IndexAdvisor};
use crate::executor::explain::ExplainPlan;
use crate::executor::transaction::TransactionManager;
use crate::storage::StorageEngine;
use std::time::Instant;

/// HyperQL Execution Engine v0.4 — реальное выполнение запросов
pub struct ExecutionEngine {
    storage: Box<dyn StorageEngine>,
    index_store: IndexStore,
    index_advisor: IndexAdvisor,
    tx_manager: TransactionManager,
    stats: ExecutionStats,
}

#[derive(Debug, Clone, Default)]
pub struct ExecutionStats {
    pub total_queries: u64,
    pub total_time_ms: f64,
    pub rows_processed: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub index_scans: u64,
    pub seq_scans: u64,
    pub filters_applied: u64,
    pub joins_performed: u64,
}

impl ExecutionEngine {
    pub fn new(storage: Box<dyn StorageEngine>) -> Self {
        ExecutionEngine {
            storage,
            index_store: IndexStore::new(),
            index_advisor: IndexAdvisor::new(),
            tx_manager: TransactionManager::new(),
            stats: ExecutionStats::default(),
        }
    }

    // ================================================================
    // Query Execution
    // ================================================================

    pub fn execute(&mut self, plan: &QueryPlan) -> Result<ExecutionResult, ExecutionError> {
        let start = Instant::now();
        self.stats.total_queries += 1;

        let result = match &plan.statement {
            PlanStatement::Read(read) => self.execute_read(read),
            PlanStatement::Write(write) => self.execute_write(write),
            PlanStatement::Ddl(ddl) => self.execute_ddl(ddl),
            PlanStatement::Security(sec) => self.execute_security(sec),
            PlanStatement::Cluster(cluster) => self.execute_cluster(cluster),
        };

        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        self.stats.total_time_ms += elapsed;

        if let Ok(ref res) = result {
            self.stats.rows_processed += res.rows_affected;
        }

        result
    }

    fn execute_read(&mut self, read: &ReadPlan) -> Result<ExecutionResult, ExecutionError> {
        let mut pipeline: Vec<Box<dyn Operator>> = Vec::new();
        let mut current_fields = read.fields.clone();

        // 1. SCAN
        let st = self.choose_scan_type(read);
        pipeline.push(Box::new(ScanOperator::new(
            &read.table,
            st.clone(),
            read.index_used.clone(),
        )));

        match st {
            ScanType::SequentialScan | ScanType::FullScan => self.stats.seq_scans += 1,
            ScanType::IndexScan(_) | ScanType::BitmapScan(_) => self.stats.index_scans += 1,
        }

        // 2. FILTER with real evaluation
        if let Some(ref filter) = read.filter {
            self.stats.filters_applied += 1;
            // Track filter column for index advisor
            let col = filter.expression.split(&[' ', '=', '<', '>', '!'] )
                .find(|s| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_'))
                .unwrap_or("");
            if !col.is_empty() {
                self.index_advisor.record_filter(&read.table, col);
            }
            let filter_expr = evaluator::FilterExpr::from_string(&filter.expression);
            pipeline.push(Box::new(FilterOperator::new(&filter.expression, Some(filter_expr))));
        }

        // 3. JOIN
        for join in &read.join {
            self.stats.joins_performed += 1;
            pipeline.push(Box::new(JoinOperator::new(
                &join.table,
                join.join_type.clone(),
                &join.condition,
                None,
            )));
        }

        // 4. SORT
        if let Some(ref sort) = read.sort {
            pipeline.push(Box::new(SortOperator::new(
                &sort.field,
                sort.direction.clone(),
            )));
        }

        // 5. PROJECT (column selection)
        if !current_fields.is_empty() {
            pipeline.push(Box::new(ProjectOperator::new(&current_fields)));
        }

        // 6. LIMIT / OFFSET
        if let Some(limit) = read.limit {
            pipeline.push(Box::new(LimitOperator::new(limit, read.offset.unwrap_or(0))));
        }

        // Execute pipeline
        let mut data = DataChunk::empty();
        for op in &mut pipeline {
            match op.execute(&*self.storage, &self.index_store, data) {
                Ok(chunk) => data = chunk,
                Err(e) => return Err(ExecutionError::OperatorError(e)),
            }
        }

        // Build explain plan would go here
        // let explain = ExplainPlan::from_query_plan(plan);

        Ok(ExecutionResult {
            success: true,
            rows_affected: data.rows.len() as u64,
            columns: data.columns.clone(),
            data,
            execution_time_ms: 0.0,
            plan: None,
        })
    }

    /// Выбрать тип сканирования: index scan если есть индекс
    fn choose_scan_type(&self, read: &ReadPlan) -> ScanType {
        if let Some(ref filter) = read.filter {
            let col = filter.expression.split(&[' ', '=', '<', '>', '!'])
                .find(|s| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_'))
                .unwrap_or("");
            if self.index_store.index_exists(&read.table, col) {
                return ScanType::IndexScan(format!("idx_{}_{}", read.table, col));
            }
        }
        if read.index_used.is_some() {
            return ScanType::IndexScan(read.index_used.clone().unwrap());
        }
        ScanType::SequentialScan
    }

    fn execute_write(&mut self, write: &WritePlan) -> Result<ExecutionResult, ExecutionError> {
        let affected = match &write.write_type {
            WriteType::Insert { fields, values_count } => {
                self.storage.insert(&write.table, fields, *values_count)
            }
            WriteType::Update { fields, filter } => {
                self.storage.update(&write.table, fields, filter.as_ref())
            }
            WriteType::Delete { filter } => {
                self.storage.delete(&write.table, filter.as_ref())
            }
        };

        match affected {
            Ok(rows) => Ok(ExecutionResult {
                success: true,
                rows_affected: rows as u64,
                columns: Vec::new(),
                data: DataChunk::empty(),
                execution_time_ms: 0.0,
                plan: None,
            }),
            Err(e) => Err(ExecutionError::StorageError(e)),
        }
    }

    fn execute_ddl(&mut self, ddl: &DdlPlan) -> Result<ExecutionResult, ExecutionError> {
        let result = match &ddl.ddl_type {
            DdlType::CreateTable { fields } => {
                self.storage.create_table(&ddl.object, fields)
            }
            DdlType::DropTable => {
                self.storage.drop_table(&ddl.object)
            }
            DdlType::AlterTable { action } => {
                self.storage.alter_table(&ddl.object, action)
            }
        };

        match result {
            Ok(_) => Ok(ExecutionResult {
                success: true,
                rows_affected: 0,
                columns: Vec::new(),
                data: DataChunk::empty(),
                execution_time_ms: 0.0,
                plan: None,
            }),
            Err(e) => Err(ExecutionError::StorageError(e)),
        }
    }

    fn execute_security(&mut self, _sec: &SecurityPlan) -> Result<ExecutionResult, ExecutionError> {
        Err(ExecutionError::NotImplemented("Security execution".into()))
    }

    fn execute_cluster(&mut self, _cluster: &ClusterPlan) -> Result<ExecutionResult, ExecutionError> {
        Err(ExecutionError::NotImplemented("Cluster execution".into()))
    }

    // ================================================================
    // Public API
    // ================================================================

    pub fn stats(&self) -> &ExecutionStats {
        &self.stats
    }

    pub fn index_store(&self) -> &IndexStore {
        &self.index_store
    }

    pub fn index_advisor(&self) -> &IndexAdvisor {
        &self.index_advisor
    }

    pub fn tx_manager(&mut self) -> &mut TransactionManager {
        &mut self.tx_manager
    }

    pub fn storage(&self) -> &dyn StorageEngine {
        &*self.storage
    }

    pub fn storage_mut(&mut self) -> &mut dyn StorageEngine {
        &mut *self.storage
    }

    pub fn index_store_mut(&mut self) -> &mut IndexStore {
        &mut self.index_store
    }

    pub fn index_advisor_mut(&mut self) -> &mut IndexAdvisor {
        &mut self.index_advisor
    }

    pub fn explain_plan(plan: &QueryPlan) -> String {
        ExplainPlan::from_query_plan(plan).display()
    }

    /// Получить рекомендации по индексам
    pub fn get_index_recommendations(&self) -> Vec<crate::executor::index::IndexRecommendation> {
        self.index_advisor.recommend(&self.index_store)
    }
}

// ======================================================================
// Result types
// ======================================================================

#[derive(Debug, Clone)]
pub struct ExecutionResult {
    pub success: bool,
    pub rows_affected: u64,
    pub columns: Vec<String>,
    pub data: DataChunk,
    pub execution_time_ms: f64,
    pub plan: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ExecutionError {
    OperatorError(String),
    StorageError(String),
    NotImplemented(String),
    SecurityError(String),
}

impl std::fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecutionError::OperatorError(e) => write!(f, "Operator error: {}", e),
            ExecutionError::StorageError(e) => write!(f, "Storage error: {}", e),
            ExecutionError::NotImplemented(e) => write!(f, "Not implemented: {}", e),
            ExecutionError::SecurityError(e) => write!(f, "Security error: {}", e),
        }
    }
}

use crate::query_plan::*;
use crate::storage::StorageEngine;
use crate::executor::evaluator::{self, Row, FilterValue, FilterExpr, evaluate_filter, build_filter_expr};
use crate::executor::index::IndexStore;
use crate::executor::aggregate::{self, AggregateOp, GroupByOp};
use crate::executor::join::{self, JoinOp, JoinMethod};

// ======================================================================
// Data Types
// ======================================================================

#[derive(Debug, Clone)]
pub struct DataChunk {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<DataValue>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DataValue {
    Null,
    Text(String),
    Number(f64),
    Bool(bool),
    Json(String),
    Bytes(Vec<u8>),
}

impl DataChunk {
    pub fn empty() -> Self {
        DataChunk {
            columns: Vec::new(),
            rows: Vec::new(),
        }
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn to_rows(&self) -> Vec<Row> {
        self.rows.iter().map(|row| {
            let values: Vec<FilterValue> = row.iter().map(|v| match v {
                DataValue::Null => FilterValue::Null,
                DataValue::Text(s) => FilterValue::String(s.clone()),
                DataValue::Number(n) => FilterValue::Number(*n),
                DataValue::Bool(b) => FilterValue::Bool(*b),
                DataValue::Json(s) => FilterValue::String(s.clone()),
                DataValue::Bytes(_) => FilterValue::String("<bytes>".into()),
            }).collect();
            Row {
                columns: self.columns.clone(),
                values,
            }
        }).collect()
    }

    pub fn from_rows(rows: Vec<Row>) -> Self {
        if rows.is_empty() {
            return DataChunk::empty();
        }
        let columns = rows[0].columns.clone();
        let data_rows: Vec<Vec<DataValue>> = rows.iter().map(|row| {
            row.values.iter().map(|v| match v {
                FilterValue::Null => DataValue::Null,
                FilterValue::String(s) => DataValue::Text(s.clone()),
                FilterValue::Number(n) => DataValue::Number(*n),
                FilterValue::Bool(b) => DataValue::Bool(*b),
            }).collect()
        }).collect();
        DataChunk { columns, rows: data_rows }
    }
}

// ======================================================================
// Operator trait
// ======================================================================

pub trait Operator {
    fn name(&self) -> &str;
    fn execute(&mut self, storage: &dyn StorageEngine, index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String>;
}

// ======================================================================
// SCAN operator
// ======================================================================

pub struct ScanOperator {
    table: String,
    scan_type: ScanType,
    index: Option<String>,
}

impl ScanOperator {
    pub fn new(table: &str, scan_type: ScanType, index: Option<String>) -> Self {
        ScanOperator {
            table: table.to_string(),
            scan_type,
            index,
        }
    }
}

impl Operator for ScanOperator {
    fn name(&self) -> &str { "SCAN" }

    fn execute(&mut self, storage: &dyn StorageEngine, _index_store: &IndexStore, _input: DataChunk) -> Result<DataChunk, String> {
        storage.scan(&self.table, &self.scan_type, self.index.as_deref())
    }
}

// ======================================================================
// FILTER operator (real execution)
// ======================================================================

pub struct FilterOperator {
    expression: String,
    filter_expr: Option<FilterExpr>,
}

impl FilterOperator {
    pub fn new(expression: &str, filter_expr: Option<FilterExpr>) -> Self {
        FilterOperator {
            expression: expression.to_string(),
            filter_expr,
        }
    }
}

impl Operator for FilterOperator {
    fn name(&self) -> &str { "FILTER" }

    fn execute(&mut self, _storage: &dyn StorageEngine, _index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String> {
        if let Some(ref expr) = self.filter_expr {
            let rows = input.to_rows();
            let filtered: Vec<Row> = rows.into_iter()
                .filter(|row| evaluate_filter(expr, row))
                .collect();
            Ok(DataChunk::from_rows(filtered))
        } else {
            // Если нет выражения, пытаемся распарсить из строки
            Ok(input)
        }
    }
}

// ======================================================================
// SORT operator
// ======================================================================

pub struct SortOperator {
    field: String,
    direction: SortDirection,
}

impl SortOperator {
    pub fn new(field: &str, direction: SortDirection) -> Self {
        SortOperator {
            field: field.to_string(),
            direction,
        }
    }
}

impl Operator for SortOperator {
    fn name(&self) -> &str { "SORT" }

    fn execute(&mut self, _storage: &dyn StorageEngine, _index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String> {
        let field_idx = input.columns.iter().position(|c| c == &self.field);
        let field_idx = match field_idx {
            Some(i) => i,
            None => return Err(format!("Sort column '{}' not found", self.field)),
        };

        let mut rows = input.rows.clone();
        let desc = self.direction == SortDirection::Desc;

        rows.sort_by(|a, b| {
            let cmp = compare_data_values(&a[field_idx], &b[field_idx]);
            if desc { cmp.reverse() } else { cmp }
        });

        Ok(DataChunk {
            columns: input.columns,
            rows,
        })
    }
}

fn compare_data_values(a: &DataValue, b: &DataValue) -> std::cmp::Ordering {
    match (a, b) {
        (DataValue::Number(na), DataValue::Number(nb)) => na.partial_cmp(nb).unwrap_or(std::cmp::Ordering::Equal),
        (DataValue::Text(sa), DataValue::Text(sb)) => sa.cmp(sb),
        (DataValue::Bool(ba), DataValue::Bool(bb)) => ba.cmp(bb),
        _ => std::cmp::Ordering::Equal,
    }
}

// ======================================================================
// JOIN operator (real execution)
// ======================================================================

pub struct JoinOperator {
    table: String,
    join_type: JoinType,
    condition: String,
    filter_expr: Option<FilterExpr>,
}

impl JoinOperator {
    pub fn new(table: &str, join_type: JoinType, condition: &str, filter_expr: Option<FilterExpr>) -> Self {
        JoinOperator {
            table: table.to_string(),
            join_type,
            condition: condition.to_string(),
            filter_expr,
        }
    }
}

impl Operator for JoinOperator {
    fn name(&self) -> &str { "JOIN" }

    fn execute(&mut self, storage: &dyn StorageEngine, index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String> {
        // Scan right table
        let right_chunk = storage.scan(&self.table, &ScanType::FullScan, None)?;
        let left_rows = input.to_rows();
        let right_rows = right_chunk.to_rows();

        let jt = match self.join_type {
            crate::query_plan::JoinType::Inner => crate::executor::join::JoinType::Inner,
            crate::query_plan::JoinType::Left => crate::executor::join::JoinType::Left,
            crate::query_plan::JoinType::Right => crate::executor::join::JoinType::Right,
            crate::query_plan::JoinType::Cross => crate::executor::join::JoinType::Cross,
        };

        let join_op = crate::executor::join::JoinOp {
            left_table: String::new(),
            right_table: self.table.clone(),
            join_type: jt,
            condition: self.filter_expr.clone(),
            method: if right_rows.len() < 100 { JoinMethod::NestedLoop } else { JoinMethod::HashJoin },
        };

        let result = crate::executor::join::perform_join(&left_rows, &right_rows, &join_op);
        Ok(DataChunk::from_rows(result))
    }
}

// ======================================================================
// LIMIT operator
// ======================================================================

pub struct LimitOperator {
    limit: u64,
    offset: u64,
}

impl LimitOperator {
    pub fn new(limit: u64, offset: u64) -> Self {
        LimitOperator { limit, offset }
    }
}

impl Operator for LimitOperator {
    fn name(&self) -> &str { "LIMIT" }

    fn execute(&mut self, _storage: &dyn StorageEngine, _index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String> {
        let start = self.offset as usize;
        let end = start + self.limit as usize;
        let end = end.min(input.rows.len());

        let rows: Vec<Vec<DataValue>> = if start < input.rows.len() {
            input.rows[start..end].to_vec()
        } else {
            Vec::new()
        };

        Ok(DataChunk {
            columns: input.columns,
            rows,
        })
    }
}

// ======================================================================
// PROJECT operator (column selection)
// ======================================================================

pub struct ProjectOperator {
    columns: Vec<String>,
}

impl ProjectOperator {
    pub fn new(columns: &[String]) -> Self {
        ProjectOperator {
            columns: columns.to_vec(),
        }
    }
}

impl Operator for ProjectOperator {
    fn name(&self) -> &str { "PROJECT" }

    fn execute(&mut self, _storage: &dyn StorageEngine, _index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String> {
        if self.columns.is_empty() {
            return Ok(input);
        }

        let indices: Vec<usize> = self.columns.iter()
            .filter_map(|c| input.columns.iter().position(|col| col == c))
            .collect();

        let columns: Vec<String> = indices.iter().map(|&i| input.columns[i].clone()).collect();
        let rows: Vec<Vec<DataValue>> = input.rows.iter()
            .map(|row| indices.iter().map(|&i| row[i].clone()).collect())
            .collect();

        Ok(DataChunk { columns, rows })
    }
}

// ======================================================================
// AGGREGATE operator
// ======================================================================

pub struct AggregateOperator {
    function: AggregateFunc,
    field: String,
}

#[derive(Debug, Clone)]
pub enum AggregateFunc {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

impl AggregateOperator {
    pub fn new(function: AggregateFunc, field: &str) -> Self {
        AggregateOperator {
            function,
            field: field.to_string(),
        }
    }
}

impl Operator for AggregateOperator {
    fn name(&self) -> &str { "AGGREGATE" }

    fn execute(&mut self, _storage: &dyn StorageEngine, _index_store: &IndexStore, input: DataChunk) -> Result<DataChunk, String> {
        let rows = input.to_rows();
        let agg_op = crate::executor::aggregate::AggregateOp {
            function: match self.function {
                AggregateFunc::Count => crate::executor::aggregate::AggregateFunc::Count,
                AggregateFunc::Sum => crate::executor::aggregate::AggregateFunc::Sum,
                AggregateFunc::Avg => crate::executor::aggregate::AggregateFunc::Avg,
                AggregateFunc::Min => crate::executor::aggregate::AggregateFunc::Min,
                AggregateFunc::Max => crate::executor::aggregate::AggregateFunc::Max,
            },
            column: if self.field.is_empty() { None } else { Some(self.field.clone()) },
            alias: None,
        };

        let result = crate::executor::aggregate::aggregate_rows(&rows, &[agg_op], None);
        Ok(DataChunk::from_rows(result))
    }
}

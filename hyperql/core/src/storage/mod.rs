pub mod postgres_storage;
pub mod page;
pub mod buffer_pool;
pub mod file_manager;
pub mod heap;
pub mod wal;
pub mod catalog;
pub mod hyper_store;

use crate::executor::operators::{DataChunk, DataValue};
use crate::query_plan::{DdlField, FilterNode, ScanType};
use crate::types::HyperQLType;
use std::collections::HashMap;

/// Parse a value string into DataValue
fn parse_value(s: &str) -> DataValue {
    let s = s.trim();
    if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") {
        return DataValue::Bool(s.eq_ignore_ascii_case("true"));
    }
    if let Ok(n) = s.parse::<f64>() {
        return DataValue::Number(n);
    }
    if s.starts_with('"') && s.ends_with('"') {
        return DataValue::Text(s[1..s.len()-1].to_string());
    }
    DataValue::Text(s.to_string())
}

/// Check if a row matches a filter node
fn row_matches_filter(row: &[DataValue], fields: &[DdlField], filter: Option<&FilterNode>) -> bool {
    let filter = match filter {
        Some(f) => f,
        None => return true,
    };

    if fields.len() != row.len() {
        return true;
    }

    let expr = filter.expression.trim();
    if expr.is_empty() {
        return true;
    }

    // Parse simple expressions like: Comparison { field: "age", op: Gt, value: Number(20.0) }
    if let Some(idx) = expr.find("Comparison") {
        let field = extract_field_value(expr, "field:");
        let op = extract_field_value(expr, "op:");
        let value = extract_field_value(expr, "value:");

        let field = match field {
            Some(f) => f,
            None => return true,
        };
        let col_idx = fields.iter().position(|f| f.name == field);
        let col_idx = match col_idx {
            Some(i) if i < row.len() => i,
            _ => return true,
        };

        let row_val = &row[col_idx];
        let op = op.as_deref().unwrap_or("Eq");
        let value = value.unwrap_or_default();

        match row_val {
            DataValue::Number(n) => {
                if let Ok(v) = value.parse::<f64>() {
                    return match op {
                        "Gt" | ">" => *n > v,
                        "Lt" | "<" => *n < v,
                        "Ge" | ">=" => *n >= v,
                        "Le" | "<=" => *n <= v,
                        "Neq" | "!=" => (*n - v).abs() > f64::EPSILON,
                        _ => (*n - v).abs() < f64::EPSILON,
                    };
                }
            }
            DataValue::Text(t) => {
                let v = value.trim_matches('"').to_string();
                return match op {
                    "Eq" | "=" => t == &v,
                    "Neq" | "!=" => t != &v,
                    _ => true,
                };
            }
            DataValue::Bool(b) => {
                let v = value.eq_ignore_ascii_case("true");
                return match op {
                    "Eq" | "=" => *b == v,
                    "Neq" | "!=" => *b != v,
                    _ => true,
                };
            }
            _ => {}
        }
    }

    // Fallback: no filter
    true
}

/// Extract a field value from Debug-formatted string like `field: "age",`
fn extract_field_value<'a>(expr: &'a str, key: &str) -> Option<String> {
    let idx = expr.find(key)?;
    let after = &expr[idx + key.len()..].trim();
    if let Some(start) = after.find('"') {
        let rest = &after[start + 1..];
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].to_string());
        }
    }
    if let Some(start) = after.find(|c: char| c.is_ascii_digit() || c == '-') {
        let end = after[start..].find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
            .map(|e| start + e)
            .unwrap_or(after.len());
        return Some(after[start..end].to_string());
    }
    None
}

/// StorageEngine — абстрактный слой хранения.
/// PostgreSQL — одна из реализаций. Можно добавить SQLite, DuckDB, свой .hyperdata.
pub trait StorageEngine: Send + Sync {
    fn name(&self) -> &str;

    // DDL
    fn create_table(&mut self, name: &str, fields: &[DdlField]) -> Result<(), String>;
    fn drop_table(&mut self, name: &str) -> Result<(), String>;
    fn alter_table(&mut self, name: &str, action: &str) -> Result<(), String>;

    // DML
    fn insert(&mut self, table: &str, fields: &[String], values_count: usize) -> Result<usize, String>;
    fn insert_raw(&mut self, table: &str, row: Vec<DataValue>) -> Result<(), String>;
    fn update(&mut self, table: &str, sets: &[(String, String)], filter: Option<&FilterNode>) -> Result<usize, String>;
    fn delete(&mut self, table: &str, filter: Option<&FilterNode>) -> Result<usize, String>;

    // Query
    fn scan(&self, table: &str, scan_type: &ScanType, index: Option<&str>) -> Result<DataChunk, String>;

    // Index management
    fn create_index_on(&mut self, name: &str, table: &str, column: &str) -> Result<(), String>;

    // Metadata
    fn table_exists(&self, name: &str) -> bool;
    fn list_tables(&self) -> Vec<String>;
    fn get_row_count(&self, table: &str) -> u64;
    fn get_columns(&self, table: &str) -> Vec<String>;
}

// ======================================================================
// InMemoryStorage — полная реализация для тестов и разработки
// ======================================================================

#[derive(Debug, Clone)]
struct TableData {
    fields: Vec<DdlField>,
    rows: Vec<Vec<DataValue>>,
}

pub struct InMemoryStorage {
    tables: HashMap<String, TableData>,
}

impl InMemoryStorage {
    pub fn new() -> Self {
        InMemoryStorage {
            tables: HashMap::new(),
        }
    }
}

impl StorageEngine for InMemoryStorage {
    fn name(&self) -> &str { "in_memory" }

    fn create_table(&mut self, name: &str, fields: &[DdlField]) -> Result<(), String> {
        if self.tables.contains_key(name) {
            return Err(format!("Table '{}' already exists", name));
        }
        self.tables.insert(name.to_string(), TableData {
            fields: fields.to_vec(),
            rows: Vec::new(),
        });
        Ok(())
    }

    fn drop_table(&mut self, name: &str) -> Result<(), String> {
        self.tables.remove(name)
            .ok_or_else(|| format!("Table '{}' not found", name))?;
        Ok(())
    }

    fn alter_table(&mut self, name: &str, action: &str) -> Result<(), String> {
        let table = self.tables.get_mut(name)
            .ok_or_else(|| format!("Table '{}' not found", name))?;
        // Simplified: just store the action
        Ok(())
    }

    fn insert(&mut self, table: &str, _fields: &[String], _values_count: usize) -> Result<usize, String> {
        let table_data = self.tables.get_mut(table)
            .ok_or_else(|| format!("Table '{}' not found", table))?;

        let row: Vec<DataValue> = table_data.fields.iter().map(|f| {
            if let Some(ref nt) = f.native_type {
                match nt {
                    HyperQLType::Text | HyperQLType::Email | HyperQLType::Phone
                    | HyperQLType::Url | HyperQLType::Uuid | HyperQLType::ColorHex
                    | HyperQLType::IpAddress | HyperQLType::MacAddress => DataValue::Text("".into()),
                    HyperQLType::Number | HyperQLType::Money { .. } => DataValue::Number(0.0),
                    HyperQLType::Bool => DataValue::Bool(false),
                    HyperQLType::Json | HyperQLType::JsonBinary => DataValue::Json("{}".into()),
                    _ => DataValue::Null,
                }
            } else {
                match f.field_type.to_lowercase().as_str() {
                    "text" | "email" | "phone" | "url" | "uuid" | "color" | "ip" => DataValue::Text("".into()),
                    "number" | "money" => DataValue::Number(0.0),
                    "bool" => DataValue::Bool(false),
                    "json" | "jsonb" => DataValue::Json("{}".into()),
                    _ => DataValue::Null,
                }
            }
        }).collect();

        table_data.rows.push(row);
        Ok(1)
    }

    fn insert_raw(&mut self, table: &str, row: Vec<DataValue>) -> Result<(), String> {
        let table_data = self.tables.get_mut(table)
            .ok_or_else(|| format!("Table '{}' not found", table))?;
        if row.len() != table_data.fields.len() {
            return Err(format!("Expected {} columns, got {}", table_data.fields.len(), row.len()));
        }
        for (i, val) in row.iter().enumerate() {
            let ft = &table_data.fields[i].field_type.to_lowercase();
            match val {
                DataValue::Number(_) if ft == "number" || ft == "money" => {}
                DataValue::Text(_) if matches!(ft.as_str(), "text" | "email" | "phone" | "url" | "uuid" | "color" | "ip" | "mac" | "date" | "datetime" | "timestamp") => {}
                DataValue::Bool(_) if ft == "bool" || ft == "boolean" => {}
                DataValue::Json(_) if ft == "json" || ft == "jsonb" => {}
                DataValue::Null => {}
                _ => {
                    if let Some(ref nt) = table_data.fields[i].native_type {
                        match (val, nt) {
                            (DataValue::Number(_), HyperQLType::Number | HyperQLType::Money { .. }) => {}
                            (DataValue::Text(_), _) => {}
                            (DataValue::Bool(_), HyperQLType::Bool) => {}
                            (DataValue::Json(_), HyperQLType::Json | HyperQLType::JsonBinary) => {}
                            (DataValue::Null, _) => {}
                            _ => return Err(format!("Type mismatch: column '{}' expects {}, got {:?}",
                                table_data.fields[i].name, ft, val)),
                        }
                    } else {
                        return Err(format!("Type mismatch: column '{}' expects {}, got {:?}",
                            table_data.fields[i].name, ft, val));
                    }
                }
            }
        }
        table_data.rows.push(row);
        Ok(())
    }

    fn update(&mut self, table: &str, sets: &[(String, String)], filter: Option<&FilterNode>) -> Result<usize, String> {
        let table_data = self.tables.get_mut(table)
            .ok_or_else(|| format!("Table '{}' not found", table))?;

        let col_indices: Vec<Option<usize>> = sets.iter().map(|(name, _)| {
            table_data.fields.iter().position(|f| f.name == *name)
        }).collect();

        if col_indices.iter().any(|i| i.is_none()) {
            return Err("One or more columns not found".into());
        }

        let mut count = 0;
        for row in table_data.rows.iter_mut() {
            if row_matches_filter(row, &table_data.fields, filter) {
                for (idx, (_, val_str)) in col_indices.iter().zip(sets.iter()) {
                    if let Some(i) = idx {
                        row[*i] = parse_value(val_str);
                    }
                }
                count += 1;
            }
        }
        Ok(count)
    }

    fn delete(&mut self, table: &str, filter: Option<&FilterNode>) -> Result<usize, String> {
        let table_data = self.tables.get_mut(table)
            .ok_or_else(|| format!("Table '{}' not found", table))?;
        let before = table_data.rows.len();
        table_data.rows.retain(|row| !row_matches_filter(row, &table_data.fields, filter));
        let deleted = before - table_data.rows.len();
        Ok(deleted)
    }

    fn scan(&self, table: &str, _scan_type: &ScanType, _index: Option<&str>) -> Result<DataChunk, String> {
        let table_data = self.tables.get(table)
            .ok_or_else(|| format!("Table '{}' not found", table))?;

        let columns: Vec<String> = table_data.fields.iter().map(|f| f.name.clone()).collect();
        Ok(DataChunk {
            columns,
            rows: table_data.rows.clone(),
        })
    }

    fn create_index_on(&mut self, _name: &str, _table: &str, _column: &str) -> Result<(), String> {
        Ok(())
    }

    fn table_exists(&self, name: &str) -> bool {
        self.tables.contains_key(name)
    }

    fn list_tables(&self) -> Vec<String> {
        self.tables.keys().cloned().collect()
    }

    fn get_row_count(&self, table: &str) -> u64 {
        self.tables.get(table).map_or(0, |t| t.rows.len() as u64)
    }

    fn get_columns(&self, table: &str) -> Vec<String> {
        self.tables.get(table)
            .map(|t| t.fields.iter().map(|f| f.name.clone()).collect())
            .unwrap_or_default()
    }
}

use crate::executor::operators::{DataChunk, DataValue};
use crate::query_plan::{DdlField, FilterNode, ScanType};
use crate::storage::StorageEngine;

// ======================================================================
// PostgreSQL Storage Engine — через libpq (FFI)
// ======================================================================
// В v0.3: заглушка. В v0.4: реальный libpq binding.
// PostgreSQL становится одним из storage-движков, а не ядром.
// ======================================================================

pub struct PostgresStorage {
    connection_string: String,
    connected: bool,
    tables: Vec<String>,
}

impl PostgresStorage {
    pub fn new(connection_string: &str) -> Self {
        PostgresStorage {
            connection_string: connection_string.to_string(),
            connected: false,
            tables: Vec::new(),
        }
    }

    /// Подключиться к PostgreSQL
    pub fn connect(&mut self) -> Result<(), String> {
        // В v0.3: заглушка
        // В v0.4: вызов libpq через FFI
        self.connected = true;
        self.tables = vec![
            "users".into(),
            "orders".into(),
            "products".into(),
            "customers".into(),
            "sales".into(),
        ];
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.connected = false;
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Выполнить сырой SQL через PostgreSQL
    pub fn execute_sql(&self, sql: &str) -> Result<DataChunk, String> {
        if !self.connected {
            return Err("Not connected to PostgreSQL".into());
        }
        // В v0.3: заглушка
        // В v0.4: реальное выполнение через PQexec
        println!("  [PostgresStorage] Would execute: {}", sql);
        Ok(DataChunk::empty())
    }
}

impl StorageEngine for PostgresStorage {
    fn create_index_on(&mut self, _name: &str, _table: &str, _column: &str) -> Result<(), String> {
        Ok(())
    }

    fn get_columns(&self, table: &str) -> Vec<String> {
        if self.tables.contains(&table.to_string()) {
            vec!["id".into(), "name".into(), "created".into()]
        } else {
            vec![]
        }
    }
    fn name(&self) -> &str {
        "postgresql"
    }

    fn create_table(&mut self, name: &str, _fields: &[DdlField]) -> Result<(), String> {
        self.execute_sql(&format!("CREATE TABLE IF NOT EXISTS \"{}\" ();", name))?;
        self.tables.push(name.to_string());
        Ok(())
    }

    fn drop_table(&mut self, name: &str) -> Result<(), String> {
        self.execute_sql(&format!("DROP TABLE IF EXISTS \"{}\";", name))?;
        self.tables.retain(|t| t != name);
        Ok(())
    }

    fn alter_table(&mut self, name: &str, action: &str) -> Result<(), String> {
        self.execute_sql(&format!("ALTER TABLE \"{}\" {};", name, action))?;
        Ok(())
    }

    fn insert(&mut self, table: &str, fields: &[String], _values_count: usize) -> Result<usize, String> {
        let placeholders: Vec<String> = (1..=fields.len()).map(|i| format!("${}", i)).collect();
        let sql = format!(
            "INSERT INTO \"{}\" ({}) VALUES ({});",
            table,
            fields.iter().map(|f| format!("\"{}\"", f)).collect::<Vec<_>>().join(", "),
            placeholders.join(", "),
        );
        self.execute_sql(&sql)?;
        Ok(1)
    }

    fn insert_raw(&mut self, table: &str, _row: Vec<DataValue>) -> Result<(), String> {
        self.execute_sql(&format!("INSERT INTO \"{}\" DEFAULT VALUES;", table))?;
        Ok(())
    }

    fn update(&mut self, table: &str, sets: &[(String, String)], filter: Option<&FilterNode>) -> Result<usize, String> {
        let sets: Vec<String> = sets.iter().map(|(f, _)| format!("\"{}\" = $1", f)).collect();
        let mut sql = format!("UPDATE \"{}\" SET {}", table, sets.join(", "));
        if let Some(f) = filter {
            sql.push_str(&format!(" WHERE {}", f.expression));
        }
        sql.push(';');
        self.execute_sql(&sql)?;
        Ok(0)
    }

    fn delete(&mut self, table: &str, filter: Option<&FilterNode>) -> Result<usize, String> {
        let mut sql = format!("DELETE FROM \"{}\"", table);
        if let Some(f) = filter {
            sql.push_str(&format!(" WHERE {}", f.expression));
        }
        sql.push(';');
        self.execute_sql(&sql)?;
        Ok(0)
    }

    fn scan(&self, table: &str, _scan_type: &ScanType, _index: Option<&str>) -> Result<DataChunk, String> {
        if !self.tables.contains(&table.to_string()) {
            return Err(format!("Table '{}' not found", table));
        }
        self.execute_sql(&format!("SELECT * FROM \"{}\";", table))
    }

    fn table_exists(&self, name: &str) -> bool {
        self.tables.contains(&name.to_string())
    }

    fn list_tables(&self) -> Vec<String> {
        self.tables.clone()
    }

    fn get_row_count(&self, _table: &str) -> u64 {
        0
    }
}

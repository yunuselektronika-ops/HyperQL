use std::collections::HashMap;
use crate::types::HyperQLType;

/// Запись каталога — одна таблица/колонка/индекс
#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub name: String,
    pub entry_type: CatalogEntryType,
    pub schema: Option<Vec<ColumnDef>>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CatalogEntryType {
    Table,
    Column,
    Index,
    View,
    User,
    Permission,
}

impl CatalogEntryType {
    pub fn as_str(&self) -> &str {
        match self {
            CatalogEntryType::Table => "TABLE",
            CatalogEntryType::Column => "COLUMN",
            CatalogEntryType::Index => "INDEX",
            CatalogEntryType::View => "VIEW",
            CatalogEntryType::User => "USER",
            CatalogEntryType::Permission => "PERMISSION",
        }
    }
}

/// Определение колонки таблицы
#[derive(Debug, Clone)]
pub struct ColumnDef {
    pub name: String,
    pub field_type: String,
    pub native_type: Option<HyperQLType>,
    pub constraints: Vec<String>,
    pub is_nullable: bool,
    pub default_value: Option<String>,
}

impl ColumnDef {
    pub fn new(name: &str, field_type: &str) -> Self {
        let native_type = HyperQLType::from_type_name(field_type);
        ColumnDef {
            name: name.to_string(),
            field_type: field_type.to_string(),
            native_type,
            constraints: Vec::new(),
            is_nullable: true,
            default_value: None,
        }
    }

    pub fn with_native_type(mut self, native_type: HyperQLType) -> Self {
        self.field_type = native_type.display_name().to_string();
        self.native_type = Some(native_type);
        self
    }

    pub fn with_constraints(mut self, constraints: Vec<String>) -> Self {
        self.constraints = constraints;
        self
    }

    pub fn with_nullable(mut self, nullable: bool) -> Self {
        self.is_nullable = nullable;
        self
    }

    /// Получить SQL-тип для PostgreSQL
    pub fn pg_type(&self) -> &str {
        self.native_type.as_ref()
            .map(|t| t.to_pg_type())
            .unwrap_or(&self.field_type)
    }

    /// Требует ли тип расширения PostgreSQL
    pub fn requires_extension(&self) -> Option<&str> {
        self.native_type.as_ref().and_then(|t| t.requires_extension())
    }
}

/// Системный каталог HyperQL
pub struct Catalog {
    tables: HashMap<String, Vec<ColumnDef>>,
    indexes: HashMap<String, Vec<IndexDef>>,
    users: HashMap<String, Vec<String>>, // user → permissions
}

#[derive(Debug, Clone)]
pub struct IndexDef {
    pub name: String,
    pub table: String,
    pub column: String,
    pub is_unique: bool,
    pub index_type: String,
}

impl Catalog {
    pub fn new() -> Self {
        Catalog {
            tables: HashMap::new(),
            indexes: HashMap::new(),
            users: HashMap::new(),
        }
    }

    /// Зарегистрировать таблицу в каталоге
    pub fn create_table(&mut self, name: &str, columns: Vec<ColumnDef>) -> Result<(), String> {
        if self.tables.contains_key(name) {
            return Err(format!("Table '{}' already exists in catalog", name));
        }
        for col in &columns {
            if col.native_type.is_none() {
                let valid = matches!(col.field_type.to_lowercase().as_str(),
                    "text" | "number" | "bool" | "boolean" | "email" | "phone"
                    | "money" | "date" | "datetime" | "timestamp" | "json" | "jsonb"
                    | "geo" | "geopoint" | "geoline" | "geopolygon" | "uuid" | "url"
                    | "ip" | "inet" | "ipaddress" | "mac" | "macaddress" | "macaddr"
                    | "color" | "colorhex"
                );
                if !valid && !col.field_type.starts_with("vector") {
                    return Err(format!("Unknown type '{}' for column '{}'", col.field_type, col.name));
                }
            }
        }
        self.tables.insert(name.to_string(), columns);
        Ok(())
    }

    /// Удалить таблицу из каталога
    pub fn drop_table(&mut self, name: &str) -> Result<(), String> {
        self.tables.remove(name)
            .ok_or_else(|| format!("Table '{}' not found in catalog", name))?;
        self.indexes.retain(|_, v| {
            v.retain(|idx| idx.table != name);
            !v.is_empty()
        });
        Ok(())
    }

    /// Получить колонки таблицы
    pub fn get_columns(&self, table: &str) -> Option<&Vec<ColumnDef>> {
        self.tables.get(table)
    }

    pub fn table_exists(&self, name: &str) -> bool {
        self.tables.contains_key(name)
    }

    pub fn list_tables(&self) -> Vec<String> {
        self.tables.keys().cloned().collect()
    }

    /// Создать индекс
    pub fn create_index(&mut self, name: &str, table: &str, column: &str, unique: bool) -> Result<(), String> {
        if !self.tables.contains_key(table) {
            return Err(format!("Table '{}' not found", table));
        }
        let idxs = self.indexes.entry(table.to_string()).or_insert_with(Vec::new);
        idxs.push(IndexDef {
            name: name.to_string(),
            table: table.to_string(),
            column: column.to_string(),
            is_unique: unique,
            index_type: "btree".into(),
        });
        Ok(())
    }

    pub fn list_indexes(&self, table: &str) -> Vec<&IndexDef> {
        self.indexes.get(table).map(|v| v.iter().collect()).unwrap_or_default()
    }

    /// Создать пользователя
    pub fn create_user(&mut self, name: &str) {
        self.users.entry(name.to_string()).or_insert_with(Vec::new);
    }

    /// Добавить разрешение пользователю
    pub fn grant_permission(&mut self, user: &str, permission: &str) -> Result<(), String> {
        let perms = self.users.get_mut(user)
            .ok_or_else(|| format!("User '{}' not found", user))?;
        perms.push(permission.to_string());
        Ok(())
    }

    pub fn check_permission(&self, user: &str, required: &str) -> bool {
        self.users.get(user)
            .map(|perms| perms.iter().any(|p| p == required || p == "admin"))
            .unwrap_or(false)
    }

    /// Получить полный дамп каталога
    pub fn dump(&self) -> String {
        let mut out = String::new();
        out.push_str("═══ HyperQL Catalog ═══\n\n");
        if self.tables.is_empty() {
            out.push_str("  (no tables)\n");
        }
        for (name, columns) in &self.tables {
            out.push_str(&format!("  TABLE {}\n", name));
            out.push_str("  ───────────────────────────────\n");
            for col in columns {
                let nullable = if col.is_nullable { "" } else { " NOT NULL" };
                let default = col.default_value.as_ref()
                    .map(|d| format!(" DEFAULT {}", d))
                    .unwrap_or_default();
                let type_display = col.pg_type();
                out.push_str(&format!("  │ {:<20} {}{}{}\n", col.name, type_display, nullable, default));
            }
            out.push_str("\n");
        }

        if !self.indexes.is_empty() {
            out.push_str("  INDEXES:\n");
            for (table, idxs) in &self.indexes {
                for idx in idxs {
                    let unique = if idx.is_unique { "UNIQUE " } else { "" };
                    out.push_str(&format!("  │ {}{} ON {}.{}\n", unique, idx.name, table, idx.column));
                }
            }
            out.push_str("\n");
        }

        if !self.users.is_empty() {
            out.push_str("  USERS:\n");
            for (user, perms) in &self.users {
                out.push_str(&format!("  │ {}: {}\n", user, perms.join(", ")));
            }
        }
        out
    }

    /// Сбросить каталог
    pub fn clear(&mut self) {
        self.tables.clear();
        self.indexes.clear();
        self.users.clear();
    }
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_catalog_create_table() {
        let mut cat = Catalog::new();
        assert!(cat.create_table("users", vec![
            ColumnDef::new("id", "number").with_constraints(vec!["PK".into()]),
            ColumnDef::new("name", "text"),
            ColumnDef::new("email", "email"),
        ]).is_ok());
        assert!(cat.table_exists("users"));
        assert_eq!(cat.list_tables(), vec!["users"]);
    }

    #[test]
    fn test_catalog_drop_table() {
        let mut cat = Catalog::new();
        cat.create_table("t1", vec![ColumnDef::new("x", "number")]).unwrap();
        assert!(cat.drop_table("t1").is_ok());
        assert!(!cat.table_exists("t1"));
    }

    #[test]
    fn test_catalog_drop_nonexistent() {
        let mut cat = Catalog::new();
        assert!(cat.drop_table("ghost").is_err());
    }

    #[test]
    fn test_catalog_create_duplicate() {
        let mut cat = Catalog::new();
        cat.create_table("dup", vec![]).unwrap();
        assert!(cat.create_table("dup", vec![]).is_err());
    }

    #[test]
    fn test_catalog_create_index() {
        let mut cat = Catalog::new();
        cat.create_table("orders", vec![
            ColumnDef::new("id", "number"),
            ColumnDef::new("customer", "text"),
        ]).unwrap();
        assert!(cat.create_index("idx_customer", "orders", "customer", false).is_ok());
        let idxs = cat.list_indexes("orders");
        assert_eq!(idxs.len(), 1);
        assert_eq!(idxs[0].name, "idx_customer");
    }

    #[test]
    fn test_catalog_users_and_permissions() {
        let mut cat = Catalog::new();
        cat.create_user("alice");
        cat.create_user("bob");
        assert!(cat.grant_permission("alice", "READ users").is_ok());
        assert!(cat.check_permission("alice", "READ users"));
        assert!(!cat.check_permission("alice", "WRITE users"));
        assert!(cat.grant_permission("bob", "admin").is_ok());
        assert!(cat.check_permission("bob", "WRITE anything"));
    }

    #[test]
    fn test_catalog_dump() {
        let mut cat = Catalog::new();
        cat.create_table("users", vec![
            ColumnDef::new("id", "number").with_constraints(vec!["PK".into()]),
            ColumnDef::new("name", "text"),
        ]).unwrap();
        cat.create_user("admin");
        let dump = cat.dump();
        assert!(dump.contains("TABLE users"));
        assert!(dump.contains("id"));
        assert!(dump.contains("name"));
    }
}

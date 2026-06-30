pub use hyperql_core::storage::StorageEngine;
pub use hyperql_core::storage::InMemoryStorage;
pub use hyperql_core::storage::postgres_storage::PostgresStorage;
pub use hyperql_core::storage::hyper_store::HyperStore;
pub use hyperql_core::storage::catalog::{Catalog, CatalogEntry, ColumnDef, IndexDef};
pub use hyperql_core::storage::heap::HeapFile;
pub use hyperql_core::storage::file_manager::FileManager;
pub use hyperql_core::storage::wal::{WalManager, WalRecord, WalRecordType};

pub enum StorageBackend {
    InMemory(InMemoryStorage),
    Postgres(PostgresStorage),
}

pub struct StorageBuilder {
    backend: Option<StorageBackend>,
}

impl StorageBuilder {
    pub fn new() -> Self {
        StorageBuilder { backend: None }
    }

    pub fn in_memory(mut self) -> Self {
        self.backend = Some(StorageBackend::InMemory(InMemoryStorage::new()));
        self
    }

    pub fn postgres(mut self, connection_string: &str) -> Self {
        self.backend = Some(StorageBackend::Postgres(PostgresStorage::new(connection_string)));
        self
    }

    pub fn build(self) -> Box<dyn StorageEngine> {
        match self.backend {
            Some(StorageBackend::InMemory(s)) => Box::new(s),
            Some(StorageBackend::Postgres(s)) => Box::new(s),
            None => Box::new(InMemoryStorage::new()),
        }
    }
}

impl Default for StorageBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyperql_core::query_plan::DdlField;

    #[test]
    fn test_storage_builder_default() {
        let storage = StorageBuilder::new().build();
        assert_eq!(storage.name(), "in_memory");
    }

    #[test]
    fn test_storage_builder_in_memory() {
        let mut storage = StorageBuilder::new().in_memory().build();
        storage.create_table("users", &[]).unwrap();
        assert!(storage.table_exists("users"));
    }

    #[test]
    fn test_storage_builder_postgres() {
        let storage = StorageBuilder::new()
            .postgres("host=localhost dbname=test")
            .build();
        assert_eq!(storage.name(), "postgresql");
    }

    #[test]
    fn test_in_memory_crud() {
        let mut storage = InMemoryStorage::new();
        let fields = vec![
            DdlField { name: "id".into(), field_type: "number".into(), native_type: None, constraints: vec!["not null".into()] },
            DdlField { name: "name".into(), field_type: "text".into(), native_type: None, constraints: vec![] },
        ];
        storage.create_table("items", &fields).unwrap();
        assert!(storage.table_exists("items"));
        assert_eq!(storage.get_row_count("items"), 0);
        assert_eq!(storage.get_columns("items"), vec!["id", "name"]);
    }

    #[test]
    fn test_list_tables() {
        let mut storage = InMemoryStorage::new();
        assert!(storage.list_tables().is_empty());
        storage.create_table("a", &[]).unwrap();
        storage.create_table("b", &[]).unwrap();
        assert_eq!(storage.list_tables().len(), 2);
    }
}

use std::collections::HashMap;
use crate::executor::evaluator::{FilterValue, Row};

// ======================================================================
// HyperQL Index Engine
// ======================================================================

#[derive(Debug, Clone)]
pub struct IndexStore {
    indexes: HashMap<String, Index>,
}

#[derive(Debug, Clone)]
pub struct Index {
    pub name: String,
    pub table: String,
    pub column: String,
    pub entries: HashMap<String, Vec<usize>>, // value → row positions
    pub unique: bool,
}

impl IndexStore {
    pub fn new() -> Self {
        IndexStore {
            indexes: HashMap::new(),
        }
    }

    /// Создать индекс
    pub fn create_index(&mut self, name: &str, table: &str, column: &str, unique: bool) {
        let index_name = name.to_string();
        if name.is_empty() {
            let index_name = format!("idx_{}_{}", table, column);
            self.indexes.insert(index_name.clone(), Index {
                name: index_name,
                table: table.to_string(),
                column: column.to_string(),
                entries: HashMap::new(),
                unique,
            });
        } else {
            self.indexes.insert(index_name.clone(), Index {
                name: index_name,
                table: table.to_string(),
                column: column.to_string(),
                entries: HashMap::new(),
                unique,
            });
        }
    }

    /// Добавить строку в индекс
    pub fn index_row(&mut self, index_name: &str, row_pos: usize, value: &FilterValue) {
        if let Some(index) = self.indexes.get_mut(index_name) {
            let key = index_value_to_string(value);
            index.entries.entry(key).or_insert_with(Vec::new).push(row_pos);
        }
    }

    /// Найти позиции строк по значению индекса
    pub fn lookup(&self, index_name: &str, value: &FilterValue) -> Option<&Vec<usize>> {
        self.indexes.get(index_name)
            .and_then(|idx| idx.entries.get(&index_value_to_string(value)))
    }

    /// Получить все записи индекса (для full index scan)
    pub fn all_positions(&self, index_name: &str) -> Vec<usize> {
        self.indexes.get(index_name)
            .map(|idx| {
                let mut all: Vec<usize> = idx.entries.values().flat_map(|v| v.iter()).cloned().collect();
                all.sort();
                all.dedup();
                all
            })
            .unwrap_or_default()
    }

    /// Получить информацию об индексе
    pub fn index_info(&self, name: &str) -> Option<&Index> {
        self.indexes.get(name)
    }

    /// Список индексов для таблицы
    pub fn table_indexes(&self, table: &str) -> Vec<&Index> {
        self.indexes.values().filter(|idx| idx.table == table).collect()
    }

    pub fn index_exists(&self, table: &str, column: &str) -> bool {
        self.indexes.values().any(|idx| idx.table == table && idx.column == column)
    }

    pub fn list_indexes(&self) -> Vec<String> {
        self.indexes.keys().cloned().collect()
    }
}

fn index_value_to_string(v: &FilterValue) -> String {
    match v {
        FilterValue::String(s) => s.clone(),
        FilterValue::Number(n) => format!("{}", n),
        FilterValue::Bool(b) => format!("{}", b),
        FilterValue::Null => "__null__".into(),
    }
}

/// Рекомендация индекса
#[derive(Debug, Clone)]
pub struct IndexRecommendation {
    pub table: String,
    pub column: String,
    pub filter_count: u64,
    pub estimated_improvement: String,
}

pub struct IndexAdvisor {
    filter_statistics: HashMap<String, HashMap<String, u64>>, // table → (column → count)
}

impl IndexAdvisor {
    pub fn new() -> Self {
        IndexAdvisor {
            filter_statistics: HashMap::new(),
        }
    }

    /// Зарегистрировать фильтрацию по колонке (для статистики)
    pub fn record_filter(&mut self, table: &str, column: &str) {
        *self.filter_statistics
            .entry(table.to_string())
            .or_insert_with(HashMap::new)
            .entry(column.to_string())
            .or_insert(0) += 1;
    }

    /// Получить рекомендации
    pub fn recommend(&self, index_store: &IndexStore) -> Vec<IndexRecommendation> {
        let mut recommendations = Vec::new();

        for (table, columns) in &self.filter_statistics {
            for (column, count) in columns {
                if *count > 5 && !index_store.index_exists(table, column) {
                    let improvement = format!("+{}%", 200 + (count / 10) * 5);
                    recommendations.push(IndexRecommendation {
                        table: table.clone(),
                        column: column.clone(),
                        filter_count: *count,
                        estimated_improvement: improvement,
                    });
                }
            }
        }

        recommendations.sort_by(|a, b| b.filter_count.cmp(&a.filter_count));
        recommendations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_and_lookup_index() {
        let mut store = IndexStore::new();
        store.create_index("idx_users_age", "users", "age", false);

        store.index_row("idx_users_age", 0, &FilterValue::Number(25.0));
        store.index_row("idx_users_age", 1, &FilterValue::Number(30.0));
        store.index_row("idx_users_age", 2, &FilterValue::Number(25.0));

        let result = store.lookup("idx_users_age", &FilterValue::Number(25.0));
        assert!(result.is_some());
        assert_eq!(result.unwrap().len(), 2);
    }

    #[test]
    fn test_index_recommendation() {
        let mut advisor = IndexAdvisor::new();
        let store = IndexStore::new();

        for _ in 0..10 {
            advisor.record_filter("users", "email");
        }

        let recs = advisor.recommend(&store);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].column, "email");
    }

    #[test]
    fn test_index_exists_check() {
        let mut store = IndexStore::new();
        store.create_index("idx_users_age", "users", "age", false);
        assert!(store.index_exists("users", "age"));
        assert!(!store.index_exists("users", "name"));
    }
}

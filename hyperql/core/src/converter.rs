use crate::ast::*;

/// Конвертер HyperQL -> PostgreSQL SQL
pub struct HyperQLConverter;

impl HyperQLConverter {
    pub fn new() -> Self {
        HyperQLConverter
    }

    /// Конвертировать выражение HyperQL в SQL
    pub fn convert(&self, stmt: &Statement) -> Result<String, String> {
        match stmt {
            Statement::Create(s) => self.convert_create(s),
            Statement::Drop(s) => self.convert_drop(s),
            Statement::Alter(s) => self.convert_alter(s),
            Statement::Add(s) => self.convert_add(s),
            Statement::Update(s) => self.convert_update(s),
            Statement::Delete(s) => self.convert_delete(s),
            Statement::Find(s) => self.convert_find(s),
            Statement::Allow(s) => self.convert_allow(s),
            Statement::Deny(s) => self.convert_deny(s),
            Statement::Optimize(s) => self.convert_optimize(s),
            Statement::Analyze(s) => self.convert_analyze(s),
            Statement::CreateCluster(s) => self.convert_create_cluster(s),
        }
    }

    fn convert_create(&self, stmt: &CreateStatement) -> Result<String, String> {
        let mut sql = format!("CREATE TABLE IF NOT EXISTS {} (\n", quote_ident(&stmt.name));
        let cols: Vec<String> = stmt.fields.iter().map(|f| {
            format!("    {} {}", quote_ident(&f.name), field_type_to_sql(&f.field_type))
        }).collect();
        sql.push_str(&cols.join(",\n"));
        sql.push_str("\n);");
        Ok(sql)
    }

    fn convert_drop(&self, stmt: &DropStatement) -> Result<String, String> {
        Ok(format!("DROP TABLE IF EXISTS {};", quote_ident(&stmt.name)))
    }

    fn convert_alter(&self, stmt: &AlterStatement) -> Result<String, String> {
        match &stmt.action {
            AlterAction::AddField(field) => {
                Ok(format!(
                    "ALTER TABLE {} ADD COLUMN {} {};",
                    quote_ident(&stmt.name),
                    quote_ident(&field.name),
                    field_type_to_sql(&field.field_type),
                ))
            }
            AlterAction::DropField(name) => {
                Ok(format!(
                    "ALTER TABLE {} DROP COLUMN {};",
                    quote_ident(&stmt.name),
                    quote_ident(name),
                ))
            }
        }
    }

    fn convert_add(&self, stmt: &AddStatement) -> Result<String, String> {
        let cols: Vec<String> = stmt.values.iter().map(|(n, _)| quote_ident(n)).collect();
        let vals: Vec<String> = stmt.values.iter().map(|(_, v)| value_to_sql(v)).collect();
        Ok(format!(
            "INSERT INTO {} ({}) VALUES ({});",
            quote_ident(&stmt.name),
            cols.join(", "),
            vals.join(", "),
        ))
    }

    fn convert_update(&self, stmt: &UpdateStatement) -> Result<String, String> {
        let sets: Vec<String> = stmt.sets.iter()
            .map(|(n, v)| format!("{} = {}", quote_ident(n), value_to_sql(v)))
            .collect();

        let mut sql = format!(
            "UPDATE {} SET {}",
            quote_ident(&stmt.name),
            sets.join(", "),
        );

        if let Some(ref cond) = stmt.condition {
            sql.push_str(&format!(" WHERE {}", condition_to_sql(cond)));
        }

        sql.push(';');
        Ok(sql)
    }

    fn convert_delete(&self, stmt: &DeleteStatement) -> Result<String, String> {
        let mut sql = format!("DELETE FROM {}", quote_ident(&stmt.name));
        if let Some(ref cond) = stmt.condition {
            sql.push_str(&format!(" WHERE {}", condition_to_sql(cond)));
        }
        sql.push(';');
        Ok(sql)
    }

    fn convert_find(&self, stmt: &FindStatement) -> Result<String, String> {
        let select = match &stmt.fields {
            Some(fields) => fields.iter().map(|f| quote_ident(f)).collect::<Vec<_>>().join(", "),
            None => "*".to_string(),
        };

        let mut sql = format!("SELECT {} FROM {}", select, quote_ident(&stmt.name));

        if let Some(ref cond) = stmt.condition {
            sql.push_str(&format!(" WHERE {}", condition_to_sql(cond)));
        }

        if let Some(ref sort) = stmt.sort {
            let dir = match sort.direction {
                SortDirection::Asc => "ASC",
                SortDirection::Desc => "DESC",
            };
            sql.push_str(&format!(" ORDER BY {} {}", quote_ident(&sort.field), dir));
        }

        if let Some(limit) = stmt.limit {
            sql.push_str(&format!(" LIMIT {}", limit));
        }

        if let Some(offset) = stmt.offset {
            sql.push_str(&format!(" OFFSET {}", offset));
        }

        sql.push(';');
        Ok(sql)
    }

    fn convert_allow(&self, stmt: &AllowStatement) -> Result<String, String> {
        let perm = match stmt.permission {
            Permission::Read => "SELECT",
            Permission::Write => "INSERT, UPDATE, DELETE",
        };
        Ok(format!(
            "GRANT {} ON {} TO {};",
            perm,
            quote_ident(&stmt.target),
            quote_ident(&stmt.role),
        ))
    }

    fn convert_deny(&self, stmt: &DenyStatement) -> Result<String, String> {
        Ok(format!(
            "REVOKE ALL PRIVILEGES ON {} FROM {};",
            quote_ident(&stmt.target),
            quote_ident(&stmt.role),
        ))
    }

    fn convert_optimize(&self, stmt: &OptimizeStatement) -> Result<String, String> {
        match &stmt.target {
            OptimizeTarget::Database => Ok("VACUUM ANALYZE;".to_string()),
            OptimizeTarget::Table(name) => {
                Ok(format!("VACUUM ANALYZE {};", quote_ident(name)))
            }
        }
    }

    fn convert_analyze(&self, stmt: &AnalyzeStatement) -> Result<String, String> {
        Ok(format!("ANALYZE {};", quote_ident(&stmt.target)))
    }

    fn convert_create_cluster(&self, stmt: &CreateClusterStatement) -> Result<String, String> {
        // В PostgreSQL нет нативной команды CREATE CLUSTER
        // Создаём схему для узлов кластера
        let mut sql = String::from("-- HyperQL Cluster Definition\n");
        for node in &stmt.nodes {
            sql.push_str(&format!(
                "-- Node: {}\nCREATE SCHEMA IF NOT EXISTS cluster_node_{};\n",
                node, node,
            ));
        }
        sql.push_str("-- Для полноценного кластера требуется настроить репликацию PostgreSQL\n;");
        Ok(sql)
    }
}

// ======================================================================
// Вспомогательные функции
// ======================================================================

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name)
}

fn field_type_to_sql(ft: &FieldType) -> &str {
    match ft {
        FieldType::Text => "TEXT",
        FieldType::Number => "NUMERIC",
        FieldType::Bool => "BOOLEAN",
        FieldType::Email => "TEXT",
        FieldType::Date => "DATE",
        FieldType::Datetime => "TIMESTAMP",
        FieldType::Json => "JSONB",
        FieldType::Table(_) => "JSONB",
    }
}

fn value_to_sql(value: &Value) -> String {
    match value {
        Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        Value::Number(n) => {
            if *n == n.trunc() && n.is_finite() && *n >= -(2i64.pow(53) as f64) && *n <= (2i64.pow(53) as f64) {
                format!("{}", *n as i64)
            } else {
                format!("{}", n)
            }
        }
        Value::Bool(b) => {
            if *b { "TRUE".to_string() } else { "FALSE".to_string() }
        }
        Value::Null => "NULL".to_string(),
    }
}

fn condition_to_sql(cond: &Condition) -> String {
    match cond {
        Condition::Comparison { field, op, value } => {
            let op_str = match op {
                ComparisonOp::Eq => "=",
                ComparisonOp::Neq => "!=",
                ComparisonOp::Lt => "<",
                ComparisonOp::Gt => ">",
                ComparisonOp::Le => "<=",
                ComparisonOp::Ge => ">=",
            };
            format!("{} {} {}", quote_ident(field), op_str, value_to_sql(value))
        }
        Condition::And(l, r) => {
            format!("({} AND {})", condition_to_sql(l), condition_to_sql(r))
        }
        Condition::Or(l, r) => {
            format!("({} OR {})", condition_to_sql(l), condition_to_sql(r))
        }
        Condition::Not(c) => {
            format!("NOT ({})", condition_to_sql(c))
        }
        Condition::In { field, values } => {
            let vals: Vec<String> = values.iter().map(value_to_sql).collect();
            format!("{} IN ({})", quote_ident(field), vals.join(", "))
        }
        Condition::Between { field, low, high } => {
            format!("{} BETWEEN {} AND {}", quote_ident(field), value_to_sql(low), value_to_sql(high))
        }
        Condition::Like { field, pattern } => {
            format!("{} LIKE '{}'", quote_ident(field), pattern.replace('\'', "''"))
        }
        Condition::NullCheck { field, is_null } => {
            if *is_null {
                format!("{} IS NULL", quote_ident(field))
            } else {
                format!("{} IS NOT NULL", quote_ident(field))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_convert_find_simple() {
        let stmt = FindStatement {
            name: "users".to_string(),
            fields: Some(vec!["name".to_string(), "email".to_string()]),
            condition: Some(Condition::Comparison {
                field: "age".to_string(),
                op: ComparisonOp::Gt,
                value: Value::Number(18.0),
            }),
            sort: Some(SortClause {
                field: "name".to_string(),
                direction: SortDirection::Asc,
            }),
            limit: Some(10),
            offset: None,
        };
        let converter = HyperQLConverter;
        let sql = converter.convert(&Statement::Find(stmt)).unwrap();
        assert_eq!(sql, r#"SELECT "name", "email" FROM "users" WHERE "age" > 18 ORDER BY "name" ASC LIMIT 10;"#);
    }
}

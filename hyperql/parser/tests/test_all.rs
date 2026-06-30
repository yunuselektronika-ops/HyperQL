use hyperql::{HyperQL, ast::*};

fn register_users(h: &mut HyperQL) {
    h.register_table("users", vec![
        FieldDef { name: "name".into(), field_type: FieldType::Text },
        FieldDef { name: "age".into(), field_type: FieldType::Number },
        FieldDef { name: "email".into(), field_type: FieldType::Email },
        FieldDef { name: "active".into(), field_type: FieldType::Bool },
        FieldDef { name: "created".into(), field_type: FieldType::Datetime },
    ]);
}

fn register_products(h: &mut HyperQL) {
    h.register_table("products", vec![
        FieldDef { name: "id".into(), field_type: FieldType::Number },
        FieldDef { name: "name".into(), field_type: FieldType::Text },
        FieldDef { name: "price".into(), field_type: FieldType::Number },
        FieldDef { name: "available".into(), field_type: FieldType::Bool },
        FieldDef { name: "created".into(), field_type: FieldType::Datetime },
        FieldDef { name: "tags".into(), field_type: FieldType::Json },
    ]);
}

fn register_sales(h: &mut HyperQL) {
    h.register_table("sales", vec![
        FieldDef { name: "id".into(), field_type: FieldType::Number },
        FieldDef { name: "amount".into(), field_type: FieldType::Number },
    ]);
}

#[test]
fn test_create_table() {
    let mut h = HyperQL::new();
    let r = h.process("CREATE users { name: text, age: number, email: email }").unwrap();
    assert!(r.sql.contains("CREATE TABLE"));
    assert!(r.sql.contains("users"));
}

#[test]
fn test_create_with_all_types() {
    let mut h = HyperQL::new();
    let r = h.process("CREATE products { id: number, name: text, price: number, available: bool, created: datetime, tags: json }").unwrap();
    assert!(r.sql.contains("NUMERIC"));
    assert!(r.sql.contains("BOOLEAN"));
    assert!(r.sql.contains("TIMESTAMP"));
    assert!(r.sql.contains("JSONB"));
}

#[test]
fn test_find_simple() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users").unwrap();
    assert_eq!(r.sql, "SELECT * FROM \"users\";");
}

#[test]
fn test_find_with_where() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE age > 18").unwrap();
    assert_eq!(r.sql, "SELECT * FROM \"users\" WHERE \"age\" > 18;");
}

#[test]
fn test_find_with_show() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users SHOW name, email").unwrap();
    assert_eq!(r.sql, "SELECT \"name\", \"email\" FROM \"users\";");
}

#[test]
fn test_find_full() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE age > 18 SHOW name SORT age DESC LIMIT 10").unwrap();
    assert_eq!(r.sql, "SELECT \"name\" FROM \"users\" WHERE \"age\" > 18 ORDER BY \"age\" DESC LIMIT 10;");
}

#[test]
fn test_find_with_offset() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users LIMIT 5 OFFSET 10").unwrap();
    assert_eq!(r.sql, "SELECT * FROM \"users\" LIMIT 5 OFFSET 10;");
}

#[test]
fn test_add_record() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process(r#"ADD users { name: "Alex", age: 25 }"#).unwrap();
    assert_eq!(r.sql, "INSERT INTO \"users\" (\"name\", \"age\") VALUES ('Alex', 25);");
}

#[test]
fn test_update_record() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process(r#"UPDATE users SET name = "Bob" WHERE age > 20"#).unwrap();
    assert_eq!(r.sql, "UPDATE \"users\" SET \"name\" = 'Bob' WHERE \"age\" > 20;");
}

#[test]
fn test_delete_record() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("DELETE users WHERE age < 18").unwrap();
    assert_eq!(r.sql, "DELETE FROM \"users\" WHERE \"age\" < 18;");
}

#[test]
fn test_drop_table() {
    let mut h = HyperQL::new();
    h.register_table("users", vec![]);
    let r = h.process("DROP users").unwrap();
    assert_eq!(r.sql, "DROP TABLE IF EXISTS \"users\";");
}

#[test]
fn test_optimize_database() {
    let mut h = HyperQL::new();
    let r = h.process("OPTIMIZE DATABASE AUTO").unwrap();
    assert_eq!(r.sql, "VACUUM ANALYZE;");
}

#[test]
fn test_analyze() {
    let mut h = HyperQL::new();
    register_sales(&mut h);
    let r = h.process("ANALYZE sales").unwrap();
    assert_eq!(r.sql, "ANALYZE \"sales\";");
}

#[test]
fn test_allow_read() {
    let mut h = HyperQL::new();
    let r = h.process("ALLOW employee READ customers").unwrap();
    assert!(r.sql.contains("GRANT"));
    assert!(r.sql.contains("SELECT"));
}

#[test]
fn test_deny() {
    let mut h = HyperQL::new();
    let r = h.process("DENY employee salary").unwrap();
    assert!(r.sql.contains("REVOKE"));
}

#[test]
fn test_create_cluster() {
    let mut h = HyperQL::new();
    let r = h.process("CREATE CLUSTER NODE europe NODE asia NODE america").unwrap();
    assert!(r.sql.contains("europe"));
    assert!(r.sql.contains("asia"));
    assert!(r.sql.contains("america"));
}

// ============== ТЕСТЫ НА ОШИБКИ ==============

#[test]
fn test_empty_query_error() {
    let mut h = HyperQL::new();
    assert!(h.process("").is_err());
}

#[test]
fn test_unknown_command() {
    let mut h = HyperQL::new();
    let err = h.process("BLAH users").unwrap_err();
    assert!(err.message.contains("Неизвестная команда"));
}

#[test]
fn test_create_no_fields() {
    let mut h = HyperQL::new();
    let err = h.process("CREATE users {}").unwrap_err();
    assert!(err.message.contains("хотя бы одно поле"));
}

#[test]
fn test_add_no_values() {
    let mut h = HyperQL::new();
    h.register_table("users", vec![FieldDef { name: "name".into(), field_type: FieldType::Text }]);
    let err = h.process("ADD users {}").unwrap_err();
    assert!(err.message.contains("хотя бы одно значение"));
}

#[test]
fn test_cluster_no_nodes() {
    let mut h = HyperQL::new();
    let err = h.process("CREATE CLUSTER").unwrap_err();
    assert!(err.message.contains("хотя бы один NODE"));
}

#[test]
fn test_invalid_number() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let err = h.process("FIND users LIMIT abc").unwrap_err();
    assert!(err.message.contains("Ожидалось число"));
}

#[test]
fn test_complex_conditions() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE age > 18 AND name = \"Alex\" OR NOT active").unwrap();
    assert!(r.sql.contains("AND"));
    assert!(r.sql.contains("OR"));
    assert!(r.sql.contains("NOT"));
}

#[test]
fn test_between_condition() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE age BETWEEN 18 AND 65").unwrap();
    assert!(r.sql.contains("BETWEEN"));
}

#[test]
fn test_like_condition() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process(r#"FIND users WHERE name LIKE "A%""#).unwrap();
    assert!(r.sql.contains("LIKE"));
}

#[test]
fn test_in_condition() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE age IN (18, 21, 25)").unwrap();
    assert!(r.sql.contains("IN"));
}

#[test]
fn test_single_string() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE name = 'Alex'").unwrap();
    assert!(r.sql.contains("Alex"));
}

#[test]
fn test_bool_values() {
    let mut h = HyperQL::new();
    register_products(&mut h);
    let r = h.process("ADD products { name: \"Laptop\", available: true }").unwrap();
    assert!(r.sql.contains("TRUE"));
}

#[test]
fn test_null_value() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("ADD users { name: \"Test\", age: null }").unwrap();
    assert!(r.sql.contains("NULL"));
}

#[test]
fn test_allow_write() {
    let mut h = HyperQL::new();
    let r = h.process("ALLOW admin WRITE users").unwrap();
    assert!(r.sql.contains("INSERT"));
    assert!(r.sql.contains("UPDATE"));
    assert!(r.sql.contains("DELETE"));
}

#[test]
fn test_sort_default_asc() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users SORT name").unwrap();
    assert_eq!(r.sql, "SELECT * FROM \"users\" ORDER BY \"name\" ASC;");
}

#[test]
fn test_sort_desc() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users SORT created DESC").unwrap();
    assert_eq!(r.sql, "SELECT * FROM \"users\" ORDER BY \"created\" DESC;");
}

#[test]
fn test_multiple_statements() {
    let mut h = HyperQL::new();
    let results = h.process_multiple(
        "CREATE users { name: text }; ADD users { name: \"Alex\" }"
    ).unwrap();
    assert_eq!(results.len(), 2);
    assert!(results[0].sql.contains("CREATE TABLE"));
    assert!(results[1].sql.contains("INSERT INTO"));
}

#[test]
fn test_duplicate_field_error() {
    let mut h = HyperQL::new();
    let err = h.process("CREATE users { name: text, name: number }").unwrap_err();
    assert!(err.message.contains("Дубликат"));
}

#[test]
fn test_invalid_type() {
    let mut h = HyperQL::new();
    let err = h.process("CREATE users { name: blob }").unwrap_err();
    assert!(err.message.contains("Неизвестный тип данных"));
}

#[test]
fn test_alter_table() {
    let mut h = HyperQL::new();
    h.register_table("users", vec![FieldDef { name: "name".into(), field_type: FieldType::Text }]);
    let r = h.process("ALTER users ADD age: number").unwrap();
    assert!(r.sql.contains("ALTER TABLE"));
    assert!(r.sql.contains("ADD COLUMN"));
}

#[test]
fn test_show_all_fields() {
    let mut h = HyperQL::new();
    register_users(&mut h);
    let r = h.process("FIND users WHERE active SHOW name").unwrap();
    assert_eq!(r.sql, "SELECT \"name\" FROM \"users\" WHERE \"active\" = TRUE;");
}

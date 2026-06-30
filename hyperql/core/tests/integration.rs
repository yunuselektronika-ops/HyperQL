use hyperql_core::executor::ExecutionEngine;
use hyperql_core::executor::operators::{DataChunk, DataValue};
use hyperql_core::executor::evaluator::FilterValue;
use hyperql_core::executor::explain::ExplainPlan;
use hyperql_core::storage::{InMemoryStorage, StorageEngine};
use hyperql_core::query_plan::*;

fn setup_engine_with_users() -> (ExecutionEngine, Vec<DdlField>) {
    let fields = vec![
DdlField { name: "id".into(), field_type: "number".into(), native_type: None, constraints: vec!["PK".into()] },

        DdlField { name: "name".into(), field_type: "text".into(), native_type: None, constraints: vec![] },

        DdlField { name: "age".into(), field_type: "number".into(), native_type: None, constraints: vec![] },

        DdlField { name: "email".into(), field_type: "email".into(), native_type: None, constraints: vec![] },

        DdlField { name: "active".into(), field_type: "bool".into(), native_type: None, constraints: vec![] },
    ];

    let mut storage = Box::new(InMemoryStorage::new());
    storage.create_table("users", &fields).unwrap();

    let mut engine = ExecutionEngine::new(storage);

    for row in vec![
        vec![DataValue::Number(1.0), DataValue::Text("Alice".into()), DataValue::Number(30.0), DataValue::Text("alice@test.com".into()), DataValue::Bool(true)],
        vec![DataValue::Number(2.0), DataValue::Text("Bob".into()), DataValue::Number(25.0), DataValue::Text("bob@test.com".into()), DataValue::Bool(true)],
        vec![DataValue::Number(3.0), DataValue::Text("Charlie".into()), DataValue::Number(35.0), DataValue::Text("charlie@test.com".into()), DataValue::Bool(false)],
        vec![DataValue::Number(4.0), DataValue::Text("Diana".into()), DataValue::Number(28.0), DataValue::Text("diana@test.com".into()), DataValue::Bool(true)],
    ] {
        engine.storage_mut().insert_raw("users", row).unwrap();
    }

    (engine, fields)
}

fn read_plan(
    table: &str,
    fields: Vec<&str>,
    filter: Option<(&str, f64)>,
    sort: Option<(&str, SortDirection)>,
    limit: Option<u64>,
) -> QueryPlan {
    QueryPlan::new(1, PlanStatement::Read(ReadPlan {
        table: table.to_string(),
        fields: fields.into_iter().map(|s| s.to_string()).collect(),
        filter: filter.map(|(expr, sel)| FilterNode {
            expression: expr.to_string(),
            estimated_selectivity: sel,
            can_use_index: false,
            suggested_index: None,
            children: vec![],
        }),
        sort: sort.map(|(field, dir)| SortNode {
            field: field.to_string(),
            direction: dir,
            estimated_cost: 0.0,
        }),
        limit,
        offset: None,
        join: vec![],
        scan_type: ScanType::SequentialScan,
        index_used: None,
    }))
}

#[test]
fn test_e2e_sequential_scan() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name", "age"], None, None, None);
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 4);
    assert_eq!(result.data.columns, vec!["name", "age"]);
    assert_eq!(result.data.rows.len(), 4);
}

#[test]
fn test_e2e_filter_where() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name", "age"], Some(("age > 25", 0.5)), None, None);
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 3);
    let ages: Vec<f64> = result.data.rows.iter()
        .filter_map(|r| match r[1] { DataValue::Number(n) => Some(n), _ => None })
        .collect();
    assert!(ages.contains(&30.0));
    assert!(ages.contains(&35.0));
    assert!(ages.contains(&28.0));
    assert!(!ages.contains(&25.0));
}

#[test]
fn test_e2e_filter_eq() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name", "age"], Some(("age = 25", 0.25)), None, None);
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 1);
    let names: Vec<String> = result.data.rows.iter()
        .filter_map(|r| match &r[0] { DataValue::Text(s) => Some(s.clone()), _ => None })
        .collect();
    assert_eq!(names[0], "Bob");
}

#[test]
fn test_e2e_sort_desc() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name", "age"], None, Some(("age", SortDirection::Desc)), None);
    let result = engine.execute(&plan).unwrap();
    let ages: Vec<f64> = result.data.rows.iter()
        .filter_map(|r| match r[1] { DataValue::Number(n) => Some(n), _ => None })
        .collect();
    assert_eq!(ages, vec![35.0, 30.0, 28.0, 25.0]);
}

#[test]
fn test_e2e_sort_asc() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name", "age"], None, Some(("age", SortDirection::Asc)), None);
    let result = engine.execute(&plan).unwrap();
    let ages: Vec<f64> = result.data.rows.iter()
        .filter_map(|r| match r[1] { DataValue::Number(n) => Some(n), _ => None })
        .collect();
    assert_eq!(ages, vec![25.0, 28.0, 30.0, 35.0]);
}

#[test]
fn test_e2e_limit() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name"], None, None, Some(2));
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 2);
    assert_eq!(result.data.rows.len(), 2);
}

#[test]
fn test_e2e_filter_sort_limit() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan(
        "users",
        vec!["name", "age"],
        Some(("age > 25", 0.5)),
        Some(("age", SortDirection::Desc)),
        Some(2),
    );
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 2);
    let ages: Vec<f64> = result.data.rows.iter()
        .filter_map(|r| match r[1] { DataValue::Number(n) => Some(n), _ => None })
        .collect();
    assert_eq!(ages, vec![35.0, 30.0]);
}

#[test]
fn test_e2e_project_columns() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["email"], None, None, None);
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 4);
    assert_eq!(result.data.columns, vec!["email"]);
    assert_eq!(result.data.rows.len(), 4);
    assert_eq!(result.data.rows[0][0], DataValue::Text("alice@test.com".into()));
}

#[test]
fn test_e2e_empty_result() {
    let (mut engine, _) = setup_engine_with_users();
    let plan = read_plan("users", vec!["name"], Some(("age > 100", 0.0)), None, None);
    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 0);
    assert_eq!(result.data.rows.len(), 0);
}

#[test]
fn test_e2e_create_and_drop_table() {
    let mut storage = Box::new(InMemoryStorage::new());
    let mut engine = ExecutionEngine::new(storage);

    let fields = vec![
        DdlField { name: "id".into(), field_type: "number".into(), native_type: None, constraints: vec![] },

        DdlField { name: "title".into(), field_type: "text".into(), native_type: None, constraints: vec![] },

        DdlField { name: "x".into(), field_type: "number".into(), native_type: None, constraints: vec![] },
    ];
    engine.storage_mut().create_table("test", &fields).unwrap();
    engine.storage_mut().insert_raw("test", vec![
        DataValue::Number(1.0),
        DataValue::Text("hello".into()),
        DataValue::Number(42.0),
    ]).unwrap();

    let chunk = engine.storage().scan("test", &ScanType::SequentialScan, None).unwrap();
    assert_eq!(chunk.rows.len(), 1);
    assert_eq!(chunk.rows[0][0], DataValue::Number(1.0));
}

#[test]
fn test_e2e_explain_plan() {
    let plan = read_plan("users", vec!["name"], Some(("age > 20", 0.8)), None, Some(5));
    let explain = ExplainPlan::from_query_plan(&plan);
    let display = explain.display();
    assert!(display.contains("Seq Scan"));
    assert!(display.contains("Filter"));
    assert!(display.contains("age > 20"));
    assert!(display.contains("Limit"));
    assert!(explain.pipeline.len() >= 3);
}

#[test]
fn test_e2e_index_scan() {
    let (mut engine, _) = setup_engine_with_users();

    engine.index_store_mut().create_index("idx_users_age", "users", "age", false);
    for (i, age) in [30.0, 25.0, 35.0, 28.0].iter().enumerate() {
        engine.index_store_mut().index_row("idx_users_age", i, &FilterValue::Number(*age));
    }

    let plan = QueryPlan::new(1, PlanStatement::Read(ReadPlan {
        table: "users".into(),
        fields: vec!["name".into(), "age".into()],
        filter: Some(FilterNode {
            expression: "age = 30".into(),
            estimated_selectivity: 0.25,
            can_use_index: true,
            suggested_index: Some("idx_users_age".into()),
            children: vec![],
        }),
        sort: None,
        limit: None,
        offset: None,
        join: vec![],
        scan_type: ScanType::IndexScan("idx_users_age".into()),
        index_used: Some("idx_users_age".into()),
    }));

    let result = engine.execute(&plan).unwrap();
    assert_eq!(result.rows_affected, 1);
    let names: Vec<String> = result.data.rows.iter()
        .filter_map(|r| match &r[0] { DataValue::Text(s) => Some(s.clone()), _ => None })
        .collect();
    assert_eq!(names[0], "Alice");
}

#[test]
fn test_e2e_index_advisor() {
    let (mut engine, _) = setup_engine_with_users();

    let plan = read_plan("users", vec!["name"], Some(("email = 'test'", 0.25)), None, None);
    for _ in 0..10 { engine.execute(&plan).unwrap(); }

    let recs = engine.get_index_recommendations();
    let email_rec = recs.iter().find(|r| r.column == "email");
    assert!(email_rec.is_some(), "Index advisor should recommend an index on 'email' after 10+ filters");
    assert!(email_rec.unwrap().filter_count >= 10);
}

#[test]
fn test_e2e_execution_stats() {
    let (mut engine, _) = setup_engine_with_users();

    let plan = read_plan("users", vec!["name", "age"], Some(("age > 25", 0.5)), Some(("age", SortDirection::Desc)), Some(2));
    engine.execute(&plan).unwrap();

    let stats = engine.stats();
    assert_eq!(stats.total_queries, 1);
    assert!(stats.total_time_ms > 0.0);
    assert_eq!(stats.rows_processed, 2);
    assert_eq!(stats.seq_scans, 1);
    assert_eq!(stats.filters_applied, 1);
}

#[test]
fn test_e2e_execute_twice_different_stats() {
    let (mut engine, _) = setup_engine_with_users();

    let plan1 = read_plan("users", vec!["name"], Some(("age > 25", 0.5)), None, None);
    let plan2 = read_plan("users", vec!["name"], Some(("age > 30", 0.25)), None, None);

    engine.execute(&plan1).unwrap();
    engine.execute(&plan2).unwrap();

    let stats = engine.stats();
    assert_eq!(stats.total_queries, 2);
    assert_eq!(stats.filters_applied, 2);
}

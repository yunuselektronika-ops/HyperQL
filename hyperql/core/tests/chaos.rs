use hyperql_core::HyperQL;

fn setup() -> HyperQL {
    let mut hql = HyperQL::new();
    // Register tables via process
    let r = hql.process("CREATE users { id: number, name: text, email: email, age: number, active: bool, score: number, tags: json }");
    assert!(r.is_ok(), "Setup CREATE users failed: {:?}", r.err());
    let r = hql.process("CREATE orders { id: number, user_id: number, total: number, status: text, items_count: number }");
    assert!(r.is_ok(), "Setup CREATE orders failed: {:?}", r.err());
    let r = hql.process("CREATE products { id: number, name: text, price: number, category: text, available: bool }");
    assert!(r.is_ok(), "Setup CREATE products failed: {:?}", r.err());
    hql
}

fn ok(hql: &mut HyperQL, input: &str) {
    let r = hql.process(input);
    assert!(r.is_ok(), "Expected OK: `{}`, got: {:?}", input, r.err());
}

fn err(hql: &mut HyperQL, input: &str) {
    let r = hql.process(input);
    assert!(r.is_err(), "Expected ERR: `{}`, got: {:?}", input, r.ok());
}

fn explain_ok(hql: &mut HyperQL, input: &str) {
    let r = hql.explain(input);
    assert!(r.is_ok(), "Expected OK explain: `{}`, got: {:?}", input, r.err());
}

#[test] fn chaos_01_find_all() { let mut h = setup(); ok(&mut h, "FIND users SHOW name, email, age"); }
#[test] fn chaos_02_find_where_eq() { let mut h = setup(); ok(&mut h, "FIND users WHERE age = 25 SHOW name"); }
#[test] fn chaos_03_find_where_gt() { let mut h = setup(); ok(&mut h, "FIND users WHERE age > 18 SHOW name, email"); }
#[test] fn chaos_04_find_where_gte() { let mut h = setup(); ok(&mut h, "FIND users WHERE age >= 21 SHOW name"); }
#[test] fn chaos_05_find_where_lt() { let mut h = setup(); ok(&mut h, "FIND users WHERE age < 65 SHOW name"); }
#[test] fn chaos_06_find_where_lte() { let mut h = setup(); ok(&mut h, "FIND users WHERE age <= 18 SHOW name"); }
#[test] fn chaos_07_find_where_neq() { let mut h = setup(); ok(&mut h, "FIND users WHERE name != 'admin' SHOW name, age"); }
#[test] fn chaos_08_find_and() { let mut h = setup(); ok(&mut h, "FIND users WHERE age > 18 AND active = true SHOW name"); }
#[test] fn chaos_09_find_or() { let mut h = setup(); ok(&mut h, "FIND users WHERE age < 18 OR age > 60 SHOW name"); }
#[test] fn chaos_10_find_sort_asc() { let mut h = setup(); ok(&mut h, "FIND users SORT name ASC SHOW name, age"); }
#[test] fn chaos_11_find_sort_desc() { let mut h = setup(); ok(&mut h, "FIND users SORT age DESC SHOW name"); }
#[test] fn chaos_12_find_limit() { let mut h = setup(); ok(&mut h, "FIND users LIMIT 10 SHOW name"); }
#[test] fn chaos_13_find_sort_limit() { let mut h = setup(); ok(&mut h, "FIND users SORT score DESC LIMIT 5 SHOW name, score"); }
#[test] fn chaos_14_find_where_sort_limit() { let mut h = setup(); ok(&mut h, "FIND users WHERE active = true SORT age ASC LIMIT 3 SHOW name, age"); }
#[test] fn chaos_15_find_no_show() { let mut h = setup(); ok(&mut h, "FIND users WHERE age > 18"); }
#[test] fn chaos_16_find_string_field() { let mut h = setup(); ok(&mut h, "FIND users WHERE email = 'test@example.com' SHOW name"); }
#[test] fn chaos_17_find_bool_field() { let mut h = setup(); ok(&mut h, "FIND users WHERE active = false SHOW name"); }
#[test] fn chaos_18_find_json_field() { let mut h = setup(); ok(&mut h, "FIND users WHERE tags = '{}' SHOW name"); }
#[test] fn chaos_19_find_no_where() { let mut h = setup(); ok(&mut h, "FIND users SORT name SHOW name"); }
#[test] fn chaos_20_find_no_sort() { let mut h = setup(); ok(&mut h, "FIND users LIMIT 5 SHOW name, email"); }
#[test] fn chaos_21_create_minimal() { let mut h = setup(); ok(&mut h, "CREATE logs { message: text }"); }
#[test] fn chaos_22_create_multi() { let mut h = setup(); ok(&mut h, "CREATE documents { id: number, title: text, body: text, author: text, created: datetime }"); }
#[test] fn chaos_23_create_all_types() { let mut h = setup(); ok(&mut h, "CREATE config { key: text, value: json, enabled: bool, priority: number, note: text }"); }
#[test] fn chaos_24_add_simple() { let mut h = setup(); ok(&mut h, "ADD users { name: 'Test', age: 30, email: 'test@test.com', active: true, score: 100 }"); }
#[test] fn chaos_25_add_order() { let mut h = setup(); ok(&mut h, "ADD orders { user_id: 1, total: 99.99, status: 'pending', items_count: 3 }"); }
#[test] fn chaos_26_add_product() { let mut h = setup(); ok(&mut h, "ADD products { name: 'Widget', price: 19.99, category: 'tools', available: true }"); }
#[test] fn chaos_27_add_all_fields() { let mut h = setup(); ok(&mut h, "ADD users { name: 'Alice', email: 'alice@example.com', age: 28, active: true, score: 95.5, tags: '{\"role\": \"admin\"}' }"); }
#[test] fn chaos_28_update_where() { let mut h = setup(); ok(&mut h, "UPDATE users SET active = false WHERE age > 60"); }
#[test] fn chaos_29_update_all() { let mut h = setup(); ok(&mut h, "UPDATE users SET score = 0"); }
#[test] fn chaos_30_update_multi() { let mut h = setup(); ok(&mut h, "UPDATE products SET available = false, price = 0 WHERE category = 'discontinued'"); }
#[test] fn chaos_31_delete_where() { let mut h = setup(); ok(&mut h, "DELETE users WHERE active = false"); }
#[test] fn chaos_32_delete_all() { let mut h = setup(); ok(&mut h, "DELETE users"); }
#[test] fn chaos_33_drop_table() { let mut h = setup(); ok(&mut h, "CREATE temp_data { x: number }"); ok(&mut h, "DROP temp_data"); }
#[test] fn chaos_34_allow_read() { let mut h = setup(); ok(&mut h, "ALLOW viewer READ users"); }
#[test] fn chaos_35_allow_write() { let mut h = setup(); ok(&mut h, "ALLOW editor WRITE products"); }
#[test] fn chaos_36_deny() { let mut h = setup(); ok(&mut h, "DENY anonymous users"); }
#[test] fn chaos_37_find_empty_string() { let mut h = setup(); ok(&mut h, "FIND users WHERE name = '' SHOW name"); }
#[test] fn chaos_38_find_not_condition() { let mut h = setup(); ok(&mut h, "FIND users WHERE NOT active = true SHOW name"); }
#[test] fn chaos_39_find_complex() { let mut h = setup(); ok(&mut h, "FIND orders WHERE total > 100 AND status = 'completed' OR items_count > 5 SORT total DESC LIMIT 20"); }
#[test] fn chaos_40_find_where_and_not() { let mut h = setup(); ok(&mut h, "FIND users WHERE age > 20 AND age < 40 AND active = true SHOW name, age"); }

// Error cases
#[test] fn chaos_41_err_unknown_table() { let mut h = setup(); err(&mut h, "FIND nonexistent SHOW id"); }
#[test] fn chaos_42_err_unknown_field() { let mut h = setup(); err(&mut h, "FIND users SHOW nonexistent_field"); }
#[test] fn chaos_43_err_garbage() { let mut h = setup(); err(&mut h, "FIND @@@ ILLEGAL ###"); }
#[test] fn chaos_44_err_unclosed_string() { let mut h = setup(); err(&mut h, "FIND users WHERE name = 'unclosed SHOW id"); }
#[test] fn chaos_45_err_add_wrong_field() { let mut h = setup(); err(&mut h, "ADD users { wrongfield: 'value' }"); }
#[test] fn chaos_46_err_create_duplicate() { let mut h = setup(); err(&mut h, "CREATE users { x: text }"); }
#[test] fn chaos_47_err_empty() { let mut h = setup(); err(&mut h, ""); }
#[test] fn chaos_48_err_random_chars() { let mut h = setup(); err(&mut h, "!@#$%^&*()_+{}|:\"<>?`~"); }
#[test] fn chaos_49_err_bad_where() { let mut h = setup(); err(&mut h, "FIND users WHERE === 25 SHOW name"); }
#[test] fn chaos_50_err_bad_sort() { let mut h = setup(); err(&mut h, "FIND users SORT 123 ASC SHOW name"); }

// Explain tests
#[test] fn chaos_51_explain_complex() { let mut h = setup(); explain_ok(&mut h, "FIND users WHERE age > 18 AND active = true SORT score DESC LIMIT 10 SHOW name, email, score"); }
#[test] fn chaos_52_explain_with_sort() { let mut h = setup(); explain_ok(&mut h, "FIND orders WHERE total > 50 SORT total SHOW id, total, status"); }
#[test] fn chaos_53_explain_or() { let mut h = setup(); explain_ok(&mut h, "FIND products WHERE category = 'electronics' OR category = 'books' SORT price ASC SHOW name, price"); }
#[test] fn chaos_54_explain_delete() { let mut h = setup(); explain_ok(&mut h, "DELETE orders WHERE status = 'cancelled'"); }
#[test] fn chaos_55_explain_update() { let mut h = setup(); explain_ok(&mut h, "UPDATE users SET active = false, score = 0 WHERE age > 70"); }
#[test] fn chaos_56_find_comment() { let mut h = setup(); ok(&mut h, "FIND users WHERE age > 18 SHOW name -- comment"); }
#[test] fn chaos_57_find_multiline() { let mut h = setup(); ok(&mut h, "FIND users\nWHERE age > 18\nSHOW name, email\nSORT age ASC\nLIMIT 5"); }
#[test] fn chaos_58_create_large() { let mut h = setup(); ok(&mut h, "CREATE events { id: number, title: text, description: text, date: datetime, location: json, organizer: text, capacity: number }"); }
#[test] fn chaos_59_add_then_find() { let mut h = setup(); ok(&mut h, "ADD users { name: 'Bob', email: 'bob@test.com', age: 35, active: true, score: 88, tags: '{}' }"); ok(&mut h, "FIND users WHERE name = 'Bob' SHOW name, age"); }
#[test] fn chaos_60_find_range_age() { let mut h = setup(); ok(&mut h, "FIND users WHERE age > 20 AND age < 40 SHOW name, age"); }

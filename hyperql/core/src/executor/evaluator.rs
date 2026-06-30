use crate::ast::{Condition, ComparisonOp, Value};

// ======================================================================
// Filter Expression Evaluator — выполняет WHERE условия
// ======================================================================

#[derive(Debug, Clone)]
pub enum FilterExpr {
    Column(String),
    Literal(FilterValue),
    Comparison {
        op: ComparisonOp,
        left: Box<FilterExpr>,
        right: Box<FilterExpr>,
    },
    And(Box<FilterExpr>, Box<FilterExpr>),
    Or(Box<FilterExpr>, Box<FilterExpr>),
    Not(Box<FilterExpr>),
    In {
        column: String,
        values: Vec<FilterValue>,
    },
    Between {
        column: String,
        low: FilterValue,
        high: FilterValue,
    },
    Like {
        column: String,
        pattern: String,
    },
    NullCheck {
        column: String,
        is_null: bool,
    },
    True,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FilterValue {
    String(String),
    Number(f64),
    Bool(bool),
    Null,
}

impl FilterValue {
    pub fn from_ast(value: &Value) -> Self {
        match value {
            Value::String(s) => FilterValue::String(s.clone()),
            Value::Number(n) => FilterValue::Number(*n),
            Value::Bool(b) => FilterValue::Bool(*b),
            Value::Null => FilterValue::Null,
        }
    }
}

/// Row — одна строка данных для evaluator
#[derive(Debug, Clone)]
pub struct Row {
    pub columns: Vec<String>,
    pub values: Vec<FilterValue>,
}

impl Row {
    pub fn get(&self, column: &str) -> Option<&FilterValue> {
        self.columns.iter()
            .position(|c| c == column)
            .and_then(|i| self.values.get(i))
    }
}

/// Построить FilterExpr из AST Condition
pub fn build_filter_expr(condition: &Condition) -> FilterExpr {
    match condition {
        Condition::Comparison { field, op, value } => {
            let left = FilterExpr::Column(field.clone());
            let right = FilterExpr::Literal(FilterValue::from_ast(value));
            FilterExpr::Comparison {
                op: op.clone(),
                left: Box::new(left),
                right: Box::new(right),
            }
        }
        Condition::And(l, r) => {
            FilterExpr::And(
                Box::new(build_filter_expr(l)),
                Box::new(build_filter_expr(r)),
            )
        }
        Condition::Or(l, r) => {
            FilterExpr::Or(
                Box::new(build_filter_expr(l)),
                Box::new(build_filter_expr(r)),
            )
        }
        Condition::Not(c) => {
            FilterExpr::Not(Box::new(build_filter_expr(c)))
        }
        Condition::In { field, values } => {
            FilterExpr::In {
                column: field.clone(),
                values: values.iter().map(FilterValue::from_ast).collect(),
            }
        }
        Condition::Between { field, low, high } => {
            FilterExpr::Between {
                column: field.clone(),
                low: FilterValue::from_ast(low),
                high: FilterValue::from_ast(high),
            }
        }
        Condition::Like { field, pattern } => {
            FilterExpr::Like {
                column: field.clone(),
                pattern: pattern.clone(),
            }
        }
        Condition::NullCheck { field, is_null } => {
            FilterExpr::NullCheck {
                column: field.clone(),
                is_null: *is_null,
            }
        }
    }
}

/// Парсинг строки фильтра в FilterExpr
/// Поддерживает: =, !=, <, >, <=, >=, AND, OR, NOT, IN, BETWEEN, LIKE, IS NULL
/// Примеры: "age > 25", "age >= 28 AND age <= 35", "name = 'Alice'"
impl FilterExpr {
    pub fn from_string(input: &str) -> Self {
        let trimmed = input.trim();

        // Split on OR (lowest precedence)
        if let Some(pos) = find_outer_operator(trimmed, "OR") {
            let left = Self::from_string(&trimmed[..pos]);
            let right = Self::from_string(&trimmed[pos + 2..]);
            return FilterExpr::Or(Box::new(left), Box::new(right));
        }

        // BETWEEN (check before AND due to "BETWEEN x AND y" containing AND)
        let upper = trimmed.to_uppercase();
        if let Some(pos) = upper.find(" BETWEEN ") {
            let column = trimmed[..pos].trim().to_string();
            let rest = trimmed[pos + 9..].trim();
            if let Some(and_pos) = rest.to_uppercase().find(" AND ") {
                let low = parse_filter_value(rest[..and_pos].trim());
                let high = parse_filter_value(rest[and_pos + 5..].trim());
                return FilterExpr::Between { column, low, high };
            }
        }

        // Split on AND
        if let Some(pos) = find_outer_operator(trimmed, "AND") {
            let left = Self::from_string(&trimmed[..pos]);
            let right = Self::from_string(&trimmed[pos + 3..]);
            return FilterExpr::And(Box::new(left), Box::new(right));
        }

        // NOT
        if trimmed.to_uppercase().starts_with("NOT ") {
            let inner = Self::from_string(&trimmed[4..]);
            return FilterExpr::Not(Box::new(inner));
        }

        // IS NULL / IS NOT NULL
        let upper = trimmed.to_uppercase();
        if upper.ends_with(" IS NULL") {
            let col = trimmed[..trimmed.len() - 8].trim().to_string();
            return FilterExpr::NullCheck { column: col, is_null: true };
        }
        if upper.ends_with(" IS NOT NULL") {
            let col = trimmed[..trimmed.len() - 12].trim().to_string();
            return FilterExpr::NullCheck { column: col, is_null: false };
        }

        // IN (val1, val2, ...)
        if let Some(start) = trimmed.find(" IN (") {
            let column = trimmed[..start].trim().to_string();
            let inner = &trimmed[start + 5..];
            if let Some(end) = inner.rfind(')') {
                let values: Vec<FilterValue> = inner[..end].split(',')
                    .map(|s| parse_filter_value(s.trim()))
                    .collect();
                return FilterExpr::In { column, values };
            }
        }

        // LIKE
        if let Some(pos) = trimmed.find(" LIKE ") {
            let column = trimmed[..pos].trim().to_string();
            let pattern = parse_filter_value(trimmed[pos + 6..].trim());
            if let FilterValue::String(s) = pattern {
                return FilterExpr::Like { column, pattern: s };
            }
        }

        // Comparison: column op value
        let ops = ["<=", ">=", "!=", "=", "<", ">"];
        for op_str in &ops {
            if let Some(pos) = trimmed.find(op_str) {
                let column = trimmed[..pos].trim().to_string();
                let value_str = trimmed[pos + op_str.len()..].trim();
                let value = parse_filter_value(value_str);
                let op = match *op_str {
                    "=" => ComparisonOp::Eq,
                    "!=" => ComparisonOp::Neq,
                    "<" => ComparisonOp::Lt,
                    ">" => ComparisonOp::Gt,
                    "<=" => ComparisonOp::Le,
                    ">=" => ComparisonOp::Ge,
                    _ => ComparisonOp::Eq,
                };
                return FilterExpr::Comparison {
                    op,
                    left: Box::new(FilterExpr::Column(column)),
                    right: Box::new(FilterExpr::Literal(value)),
                };
            }
        }

        FilterExpr::True
    }
}

fn find_outer_operator(input: &str, op: &str) -> Option<usize> {
    let upper = input.to_uppercase();
    let mut depth = 0;
    let mut i = 0;
    let bytes = upper.as_bytes();
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => { if depth > 0 { depth -= 1 } },
            _ => {}
        }
        if depth == 0 && i + op.len() <= bytes.len() {
            if &upper[i..i + op.len()] == op
                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
                && (i + op.len() >= bytes.len() || !bytes[i + op.len()].is_ascii_alphanumeric())
            {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn parse_filter_value(s: &str) -> FilterValue {
    let s = s.trim();
    if s.eq_ignore_ascii_case("null") { return FilterValue::Null; }
    if s.eq_ignore_ascii_case("true") { return FilterValue::Bool(true); }
    if s.eq_ignore_ascii_case("false") { return FilterValue::Bool(false); }
    if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        return FilterValue::String(s[1..s.len()-1].to_string());
    }
    if let Ok(n) = s.parse::<f64>() {
        return FilterValue::Number(n);
    }
    FilterValue::String(s.to_string())
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    #[test]
    fn test_parse_comparison_eq() {
        let expr = FilterExpr::from_string("age = 25");
        assert!(matches!(expr, FilterExpr::Comparison { .. }));
    }

    #[test]
    fn test_parse_comparison_gt() {
        let expr = FilterExpr::from_string("age > 25");
        assert!(matches!(expr, FilterExpr::Comparison { .. }));
    }

    #[test]
    fn test_parse_comparison_gte() {
        let expr = FilterExpr::from_string("age >= 28");
        assert!(matches!(expr, FilterExpr::Comparison { .. }));
    }

    #[test]
    fn test_parse_and() {
        let expr = FilterExpr::from_string("age >= 28 AND age <= 35");
        assert!(matches!(expr, FilterExpr::And(..)));
    }

    #[test]
    fn test_parse_or() {
        let expr = FilterExpr::from_string("age = 25 OR age = 30");
        assert!(matches!(expr, FilterExpr::Or(..)));
    }

    #[test]
    fn test_parse_string_eq() {
        let expr = FilterExpr::from_string("name = 'Alice'");
        if let FilterExpr::Comparison { op, left, right } = &expr {
            assert_eq!(*op, ComparisonOp::Eq);
            assert!(matches!(**left, FilterExpr::Column(_)));
            assert!(matches!(**right, FilterExpr::Literal(FilterValue::String(_))));
        } else {
            assert!(false, "Expected Comparison, got {:?}", expr);
        }
    }

    #[test]
    fn test_parse_in() {
        let expr = FilterExpr::from_string("age IN (1, 2, 3)");
        assert!(matches!(expr, FilterExpr::In { .. }));
    }

    #[test]
    fn test_parse_between() {
        let expr = FilterExpr::from_string("age BETWEEN 10 AND 20");
        assert!(matches!(expr, FilterExpr::Between { .. }));
    }

    #[test]
    fn test_parse_like() {
        let expr = FilterExpr::from_string("name LIKE '%test%'");
        assert!(matches!(expr, FilterExpr::Like { .. }));
    }

    #[test]
    fn test_parse_is_null() {
        let expr = FilterExpr::from_string("email IS NULL");
        assert!(matches!(expr, FilterExpr::NullCheck { is_null: true, .. }));
    }

    #[test]
    fn test_parse_is_not_null() {
        let expr = FilterExpr::from_string("email IS NOT NULL");
        assert!(matches!(expr, FilterExpr::NullCheck { is_null: false, .. }));
    }
}

/// Вычислить FilterExpr для одной строки
pub fn evaluate_filter(expr: &FilterExpr, row: &Row) -> bool {
    match expr {
        FilterExpr::True => true,

        FilterExpr::Column(name) => {
            // Boolean shorthand: column name alone = column is true
            row.get(name).map_or(false, |v| match v {
                FilterValue::Bool(b) => *b,
                _ => false,
            })
        }

        FilterExpr::Literal(_) => true,

        FilterExpr::Comparison { op, left, right } => {
            let lv = resolve_value(left, row);
            let rv = resolve_value(right, row);
            compare_values(&lv, op, &rv)
        }

        FilterExpr::And(l, r) => {
            evaluate_filter(l, row) && evaluate_filter(r, row)
        }

        FilterExpr::Or(l, r) => {
            evaluate_filter(l, row) || evaluate_filter(r, row)
        }

        FilterExpr::Not(c) => {
            !evaluate_filter(c, row)
        }

        FilterExpr::In { column, values } => {
            let val = resolve_column(column, row);
            values.iter().any(|v| values_equal(&val, v))
        }

        FilterExpr::Between { column, low, high } => {
            let val = resolve_column(column, row);
            match (&val, low, high) {
                (FilterValue::Number(n), FilterValue::Number(lo), FilterValue::Number(hi)) => {
                    *n >= *lo && *n <= *hi
                }
                _ => false,
            }
        }

        FilterExpr::Like { column, pattern } => {
            let val = resolve_column(column, row);
            if let FilterValue::String(s) = &val {
                simple_glob_match(s, pattern)
            } else {
                false
            }
        }

        FilterExpr::NullCheck { column, is_null } => {
            let val = resolve_column(column, row);
            match (&val, is_null) {
                (FilterValue::Null, true) => true,
                (FilterValue::Null, false) => false,
                (_, true) => false,
                (_, false) => true,
            }
        }
    }
}

fn resolve_value(expr: &FilterExpr, row: &Row) -> FilterValue {
    match expr {
        FilterExpr::Column(name) => {
            resolve_column(name, row)
        }
        FilterExpr::Literal(val) => val.clone(),
        _ => FilterValue::Null,
    }
}

fn resolve_column(name: &str, row: &Row) -> FilterValue {
    row.get(name).cloned().unwrap_or(FilterValue::Null)
}

fn compare_values(left: &FilterValue, op: &ComparisonOp, right: &FilterValue) -> bool {
    match op {
        ComparisonOp::Eq => values_equal(left, right),
        ComparisonOp::Neq => !values_equal(left, right),
        ComparisonOp::Lt => value_ord(left) < value_ord(right),
        ComparisonOp::Gt => value_ord(left) > value_ord(right),
        ComparisonOp::Le => value_ord(left) <= value_ord(right),
        ComparisonOp::Ge => value_ord(left) >= value_ord(right),
    }
}

fn values_equal(a: &FilterValue, b: &FilterValue) -> bool {
    match (a, b) {
        (FilterValue::Null, _) | (_, FilterValue::Null) => false,
        (FilterValue::String(a), FilterValue::String(b)) => a == b,
        (FilterValue::Number(a), FilterValue::Number(b)) => (a - b).abs() < f64::EPSILON,
        (FilterValue::Bool(a), FilterValue::Bool(b)) => a == b,
        _ => false,
    }
}

fn value_ord(v: &FilterValue) -> f64 {
    match v {
        FilterValue::Number(n) => *n,
        FilterValue::String(s) => s.len() as f64,
        FilterValue::Bool(b) => if *b { 1.0 } else { 0.0 },
        FilterValue::Null => f64::NEG_INFINITY,
    }
}

/// Простой glob-матчинг для LIKE: % = any, _ = single char
fn simple_glob_match(s: &str, pattern: &str) -> bool {
    let s_chars: Vec<char> = s.chars().collect();
    let p_chars: Vec<char> = pattern.chars().collect();
    glob_match_helper(&s_chars, 0, &p_chars, 0)
}

fn glob_match_helper(s: &[char], si: usize, p: &[char], pi: usize) -> bool {
    if pi == p.len() {
        return si == s.len();
    }
    if p[pi] == '%' {
        if pi + 1 == p.len() {
            return true;
        }
        for i in si..=s.len() {
            if glob_match_helper(s, i, p, pi + 1) {
                return true;
            }
        }
        false
    } else if si < s.len() && (p[pi] == '_' || p[pi] == s[si]) {
        glob_match_helper(s, si + 1, p, pi + 1)
    } else {
        false
    }
}

// ======================================================================
// Tests
// ======================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_row(cols: &[(&str, FilterValue)]) -> Row {
        let columns: Vec<String> = cols.iter().map(|(n, _)| n.to_string()).collect();
        let values: Vec<FilterValue> = cols.iter().map(|(_, v)| v.clone()).collect();
        Row { columns, values }
    }

    #[test]
    fn test_comparison_eq() {
        let row = make_row(&[("age", FilterValue::Number(25.0))]);
        let expr = FilterExpr::Comparison {
            op: ComparisonOp::Eq,
            left: Box::new(FilterExpr::Column("age".into())),
            right: Box::new(FilterExpr::Literal(FilterValue::Number(25.0))),
        };
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_comparison_gt() {
        let row = make_row(&[("age", FilterValue::Number(30.0))]);
        let expr = FilterExpr::Comparison {
            op: ComparisonOp::Gt,
            left: Box::new(FilterExpr::Column("age".into())),
            right: Box::new(FilterExpr::Literal(FilterValue::Number(18.0))),
        };
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_and_condition() {
        let row = make_row(&[
            ("age", FilterValue::Number(25.0)),
            ("country", FilterValue::String("Sweden".into())),
        ]);
        let age_check = FilterExpr::Comparison {
            op: ComparisonOp::Gt,
            left: Box::new(FilterExpr::Column("age".into())),
            right: Box::new(FilterExpr::Literal(FilterValue::Number(18.0))),
        };
        let country_check = FilterExpr::Comparison {
            op: ComparisonOp::Eq,
            left: Box::new(FilterExpr::Column("country".into())),
            right: Box::new(FilterExpr::Literal(FilterValue::String("Sweden".into()))),
        };
        let expr = FilterExpr::And(Box::new(age_check), Box::new(country_check));
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_or_condition() {
        let row = make_row(&[("role", FilterValue::String("admin".into()))]);
        let is_admin = FilterExpr::Comparison {
            op: ComparisonOp::Eq,
            left: Box::new(FilterExpr::Column("role".into())),
            right: Box::new(FilterExpr::Literal(FilterValue::String("admin".into()))),
        };
        let is_mod = FilterExpr::Comparison {
            op: ComparisonOp::Eq,
            left: Box::new(FilterExpr::Column("role".into())),
            right: Box::new(FilterExpr::Literal(FilterValue::String("mod".into()))),
        };
        let expr = FilterExpr::Or(Box::new(is_admin), Box::new(is_mod));
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_not_condition() {
        let row = make_row(&[("active", FilterValue::Bool(false))]);
        let active = FilterExpr::Column("active".into());
        let expr = FilterExpr::Not(Box::new(active));
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_in_condition() {
        let row = make_row(&[("status", FilterValue::String("active".into()))]);
        let expr = FilterExpr::In {
            column: "status".into(),
            values: vec![
                FilterValue::String("active".into()),
                FilterValue::String("pending".into()),
            ],
        };
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_between_condition() {
        let row = make_row(&[("age", FilterValue::Number(25.0))]);
        let expr = FilterExpr::Between {
            column: "age".into(),
            low: FilterValue::Number(18.0),
            high: FilterValue::Number(65.0),
        };
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_like_match() {
        let row = make_row(&[("name", FilterValue::String("Alexander".into()))]);
        let expr = FilterExpr::Like {
            column: "name".into(),
            pattern: "A%".into(),
        };
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_bool_shorthand() {
        let row = make_row(&[("active", FilterValue::Bool(true))]);
        let expr = FilterExpr::Column("active".into());
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_filter_from_ast() {
        use crate::ast::{Condition, ComparisonOp, Value};
        let cond = Condition::Comparison {
            field: "age".into(),
            op: ComparisonOp::Gt,
            value: Value::Number(18.0),
        };
        let expr = build_filter_expr(&cond);
        let row = make_row(&[("age", FilterValue::Number(25.0))]);
        assert!(evaluate_filter(&expr, &row));
    }

    #[test]
    fn test_complex_filter() {
        use crate::ast::{Condition, ComparisonOp, Value};
        let cond = Condition::And(
            Box::new(Condition::Comparison {
                field: "age".into(), op: ComparisonOp::Gt, value: Value::Number(18.0),
            }),
            Box::new(Condition::Or(
                Box::new(Condition::Comparison {
                    field: "country".into(), op: ComparisonOp::Eq, value: Value::String("Sweden".into()),
                }),
                Box::new(Condition::Comparison {
                    field: "vip".into(), op: ComparisonOp::Eq, value: Value::Bool(true),
                }),
            )),
        );
        let expr = build_filter_expr(&cond);
        let row1 = make_row(&[
            ("age", FilterValue::Number(25.0)),
            ("country", FilterValue::String("Sweden".into())),
            ("vip", FilterValue::Bool(false)),
        ]);
        assert!(evaluate_filter(&expr, &row1));

        let row2 = make_row(&[
            ("age", FilterValue::Number(25.0)),
            ("country", FilterValue::String("Finland".into())),
            ("vip", FilterValue::Bool(true)),
        ]);
        assert!(evaluate_filter(&expr, &row2));

        let row3 = make_row(&[
            ("age", FilterValue::Number(15.0)),
            ("country", FilterValue::String("Finland".into())),
            ("vip", FilterValue::Bool(false)),
        ]);
        assert!(!evaluate_filter(&expr, &row3));
    }
}

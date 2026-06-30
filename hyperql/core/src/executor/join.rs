use crate::executor::evaluator::{FilterValue, Row, evaluate_filter, build_filter_expr, FilterExpr};

// ======================================================================
// HyperQL JOIN Engine
// ======================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum JoinMethod {
    NestedLoop,
    HashJoin,
    MergeJoin,
}

#[derive(Debug, Clone)]
pub struct JoinOp {
    pub left_table: String,
    pub right_table: String,
    pub join_type: JoinType,
    pub condition: Option<FilterExpr>,
    pub method: JoinMethod,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    Cross,
}

/// Выполнить JOIN двух наборов строк
pub fn perform_join(
    left_rows: &[Row],
    right_rows: &[Row],
    join: &JoinOp,
) -> Vec<Row> {
    match join.method {
        JoinMethod::NestedLoop => nested_loop_join(left_rows, right_rows, join),
        JoinMethod::HashJoin => hash_join(left_rows, right_rows, join),
        JoinMethod::MergeJoin => merge_join(left_rows, right_rows, join),
    }
}

/// Nested Loop Join
fn nested_loop_join(left: &[Row], right: &[Row], join: &JoinOp) -> Vec<Row> {
    let mut result = Vec::new();

    for l in left {
        for r in right {
            let merged = merge_rows(l, r);
            let matched = match &join.condition {
                Some(cond) => evaluate_filter(cond, &merged),
                None => true, // CROSS JOIN
            };

            if matched {
                result.push(merged);
            } else if join.join_type == JoinType::Left {
                // LEFT JOIN: keep left row with nulls on right
                let mut null_row = l.clone();
                for col in &r.columns {
                    if !null_row.columns.contains(col) {
                        null_row.columns.push(col.clone());
                        null_row.values.push(FilterValue::Null);
                    }
                }
                if !result.iter().any(|res| res.columns == null_row.columns && res.values == null_row.values) {
                    result.push(null_row);
                }
            }
        }
    }

    result
}

/// Hash Join
fn hash_join(left: &[Row], right: &[Row], join: &JoinOp) -> Vec<Row> {
    // Extract join column from condition
    let join_col = extract_join_column(join);
    if join_col.is_none() {
        return nested_loop_join(left, right, join);
    }
    let col = join_col.unwrap();

    // Build hash table on smaller side (right)
    use std::collections::HashMap;
    let mut hash_table: HashMap<String, Vec<&Row>> = HashMap::new();

    for r in right {
        let key = r.get(&col).map(|v| format!("{:?}", v)).unwrap_or_default();
        hash_table.entry(key).or_insert_with(Vec::new).push(r);
    }

    // Probe
    let mut result = Vec::new();
    for l in left {
        let key = l.get(&col).map(|v| format!("{:?}", v)).unwrap_or_default();
        if let Some(matched) = hash_table.get(&key) {
            for r in matched {
                result.push(merge_rows(l, r));
            }
        } else if join.join_type == JoinType::Left {
            let mut null_row = l.clone();
            for col in right.first().map(|r| &r.columns).unwrap_or(&vec![]) {
                if !null_row.columns.contains(col) {
                    null_row.columns.push(col.clone());
                    null_row.values.push(FilterValue::Null);
                }
            }
            result.push(null_row);
        }
    }

    result
}

/// Merge Join (требует отсортированных входов)
fn merge_join(left: &[Row], right: &[Row], join: &JoinOp) -> Vec<Row> {
    // Fallback to nested loop for now
    nested_loop_join(left, right, join)
}

fn merge_rows(left: &Row, right: &Row) -> Row {
    let mut columns = left.columns.clone();
    let mut values = left.values.clone();

    for (i, col) in right.columns.iter().enumerate() {
        if !columns.contains(col) {
            columns.push(col.clone());
            values.push(right.values[i].clone());
        }
    }

    Row { columns, values }
}

fn extract_join_column(join: &JoinOp) -> Option<String> {
    // Извлекаем колонку из условия JOIN (упрощённо)
    match &join.condition {
        Some(FilterExpr::Comparison { left, .. }) => {
            match left.as_ref() {
                FilterExpr::Column(c) => Some(c.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::evaluator::FilterValue;

    fn row(cols: &[(&str, FilterValue)]) -> Row {
        let columns: Vec<String> = cols.iter().map(|(n, _)| n.to_string()).collect();
        let values: Vec<FilterValue> = cols.iter().map(|(_, v)| v.clone()).collect();
        Row { columns, values }
    }

    #[test]
    fn test_cross_join() {
        let left = vec![row(&[("a", FilterValue::Number(1.0))])];
        let right = vec![row(&[("b", FilterValue::Number(2.0))])];

        let join = JoinOp {
            left_table: "t1".into(),
            right_table: "t2".into(),
            join_type: JoinType::Cross,
            condition: None,
            method: JoinMethod::NestedLoop,
        };

        let result = perform_join(&left, &right, &join);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].columns.len(), 2);
    }

    #[test]
    fn test_inner_join() {
        let left = vec![
            row(&[("id", FilterValue::Number(1.0)), ("name", FilterValue::String("Alice".into()))]),
        ];
        let right = vec![
            row(&[("id", FilterValue::Number(1.0)), ("order", FilterValue::String("book".into()))]),
        ];

        let join = JoinOp {
            left_table: "users".into(),
            right_table: "orders".into(),
            join_type: JoinType::Inner,
            condition: Some(FilterExpr::Comparison {
                op: crate::ast::ComparisonOp::Eq,
                left: Box::new(FilterExpr::Column("id".into())),
                right: Box::new(FilterExpr::Column("id".into())),
            }),
            method: JoinMethod::NestedLoop,
        };

        let result = perform_join(&left, &right, &join);
        assert!(!result.is_empty());
    }
}

use std::collections::HashMap;
use crate::executor::evaluator::{FilterValue, Row};

// ======================================================================
// HyperQL Aggregate Engine
// ======================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum AggregateFunc {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

#[derive(Debug, Clone)]
pub struct AggregateOp {
    pub function: AggregateFunc,
    pub column: Option<String>, // None = COUNT(*)
    pub alias: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GroupByOp {
    pub columns: Vec<String>,
}

/// Состояние агрегации
enum AggState {
    Count(u64),
    Sum { count: u64, total: f64 },
    MinMax { count: u64, current: Option<f64> },
}

/// Выполнить агрегацию над строками
pub fn aggregate_rows(
    rows: &[Row],
    aggregates: &[AggregateOp],
    group_by: Option<&GroupByOp>,
) -> Vec<Row> {
    if let Some(gb) = group_by {
        // GROUP BY агрегация
        let mut groups: HashMap<String, Vec<Row>> = HashMap::new();

        for row in rows {
            let key = gb.columns.iter()
                .map(|c| row.get(c).map(|v| format!("{:?}", v)).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("|");
            groups.entry(key).or_insert_with(Vec::new).push(row.clone());
        }

        let mut result = Vec::new();
        for (_key, group_rows) in groups {
            let mut row_values = Vec::new();
            let mut col_names = Vec::new();

            // Добавляем GROUP BY колонки
            for col in &gb.columns {
                col_names.push(col.clone());
                row_values.push(
                    group_rows.first()
                        .and_then(|r| r.get(col))
                        .cloned()
                        .unwrap_or(FilterValue::Null)
                );
            }

            // Добавляем агрегаты
            for agg in aggregates {
                col_names.push(agg.alias.clone().unwrap_or_else(|| format!("{:?}", agg.function)));
                row_values.push(evaluate_aggregate(&group_rows, agg));
            }

            result.push(Row { columns: col_names, values: row_values });
        }
        result
    } else {
        // Без GROUP BY — одна строка результата
        let mut col_names = Vec::new();
        let mut row_values = Vec::new();

        for agg in aggregates {
            col_names.push(agg.alias.clone().unwrap_or_else(|| format!("{:?}", agg.function)));
            row_values.push(evaluate_aggregate(rows, agg));
        }

        vec![Row { columns: col_names, values: row_values }]
    }
}

fn evaluate_aggregate(rows: &[Row], agg: &AggregateOp) -> FilterValue {
    match agg.function {
        AggregateFunc::Count => {
            FilterValue::Number(rows.len() as f64)
        }
        AggregateFunc::Sum => {
            let total: f64 = rows.iter()
                .filter_map(|r| agg.column.as_ref().and_then(|c| r.get(c)))
                .filter_map(|v| match v {
                    FilterValue::Number(n) => Some(*n),
                    _ => None,
                })
                .sum();
            FilterValue::Number(total)
        }
        AggregateFunc::Avg => {
            let nums: Vec<f64> = rows.iter()
                .filter_map(|r| agg.column.as_ref().and_then(|c| r.get(c)))
                .filter_map(|v| match v {
                    FilterValue::Number(n) => Some(*n),
                    _ => None,
                })
                .collect();
            if nums.is_empty() {
                FilterValue::Null
            } else {
                FilterValue::Number(nums.iter().sum::<f64>() / nums.len() as f64)
            }
        }
        AggregateFunc::Min => {
            let min = rows.iter()
                .filter_map(|r| agg.column.as_ref().and_then(|c| r.get(c)))
                .filter_map(|v| match v {
                    FilterValue::Number(n) => Some(*n),
                    _ => None,
                })
                .min_by(|a, b| a.partial_cmp(b).unwrap());
            min.map(FilterValue::Number).unwrap_or(FilterValue::Null)
        }
        AggregateFunc::Max => {
            let max = rows.iter()
                .filter_map(|r| agg.column.as_ref().and_then(|c| r.get(c)))
                .filter_map(|v| match v {
                    FilterValue::Number(n) => Some(*n),
                    _ => None,
                })
                .max_by(|a, b| a.partial_cmp(b).unwrap());
            max.map(FilterValue::Number).unwrap_or(FilterValue::Null)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cols: &[(&str, f64)]) -> Row {
        let columns: Vec<String> = cols.iter().map(|(n, _)| n.to_string()).collect();
        let values: Vec<FilterValue> = cols.iter().map(|(_, v)| FilterValue::Number(*v)).collect();
        Row { columns, values }
    }

    #[test]
    fn test_count() {
        let rows = vec![row(&[("id", 1.0)]), row(&[("id", 2.0)]), row(&[("id", 3.0)])];
        let result = aggregate_rows(&rows, &[AggregateOp {
            function: AggregateFunc::Count, column: None, alias: None,
        }], None);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].get("Count"), Some(&FilterValue::Number(3.0)));
    }

    #[test]
    fn test_sum() {
        let rows = vec![row(&[("price", 10.0)]), row(&[("price", 20.0)]), row(&[("price", 30.0)])];
        let result = aggregate_rows(&rows, &[AggregateOp {
            function: AggregateFunc::Sum, column: Some("price".into()), alias: Some("total".into()),
        }], None);
        assert_eq!(result[0].get("total"), Some(&FilterValue::Number(60.0)));
    }

    #[test]
    fn test_avg() {
        let rows = vec![row(&[("age", 20.0)]), row(&[("age", 30.0)]), row(&[("age", 40.0)])];
        let result = aggregate_rows(&rows, &[AggregateOp {
            function: AggregateFunc::Avg, column: Some("age".into()), alias: None,
        }], None);
        assert_eq!(result[0].get("Avg"), Some(&FilterValue::Number(30.0)));
    }

    #[test]
    fn test_min_max() {
        let rows = vec![row(&[("val", 5.0)]), row(&[("val", 3.0)]), row(&[("val", 8.0)])];
        let result = aggregate_rows(&rows, &[
            AggregateOp { function: AggregateFunc::Min, column: Some("val".into()), alias: Some("min".into()) },
            AggregateOp { function: AggregateFunc::Max, column: Some("val".into()), alias: Some("max".into()) },
        ], None);
        assert_eq!(result[0].get("min"), Some(&FilterValue::Number(3.0)));
        assert_eq!(result[0].get("max"), Some(&FilterValue::Number(8.0)));
    }

    #[test]
    fn test_group_by() {
        let rows = vec![
            row(&[("dept", 1.0), ("salary", 100.0)]),
            row(&[("dept", 1.0), ("salary", 200.0)]),
            row(&[("dept", 2.0), ("salary", 300.0)]),
        ];
        // Для group by с number нужно преобразовать
        let rows: Vec<Row> = rows.into_iter().map(|r| Row {
            columns: vec!["dept".into(), "salary".into()],
            values: vec![
                r.values[0].clone(),
                r.values[1].clone(),
            ],
        }).collect();

        let result = aggregate_rows(&rows, &[
            AggregateOp { function: AggregateFunc::Sum, column: Some("salary".into()), alias: Some("total".into()) },
        ], Some(&GroupByOp { columns: vec!["dept".into()] }));

        assert_eq!(result.len(), 2); // 2 groups
    }
}

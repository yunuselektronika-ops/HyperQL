use crate::query_plan::*;
use crate::executor::engine::ExecutionEngine;

// ======================================================================
// Enhanced EXPLAIN Engine v2 — реальный cost-based explain
// ======================================================================

#[derive(Debug, Clone)]
pub struct ExplainPlan {
    pub pipeline: Vec<ExplainStep>,
    pub estimated_cost: f64,
    pub estimated_rows: u64,
    pub estimated_time_ms: f64,
}

#[derive(Debug, Clone)]
pub struct ExplainStep {
    pub id: usize,
    pub name: String,
    pub description: String,
    pub cost: f64,
    pub rows: u64,
    pub width: u64,
    pub actual_time_ms: Option<f64>,
    pub details: Vec<String>,
}

impl ExplainPlan {
    /// Построить EXPLAIN из QueryPlan
    pub fn from_query_plan(plan: &QueryPlan) -> Self {
        let mut steps = Vec::new();
        let mut step_id = 0;

        match &plan.statement {
            PlanStatement::Read(read) => {
                // SCAN
                let scan_name = match &read.scan_type {
                    ScanType::SequentialScan => "Seq Scan",
                    ScanType::IndexScan(ref idx) => "Index Scan",
                    ScanType::BitmapScan(ref idx) => "Bitmap Scan",
                    ScanType::FullScan => "Full Scan",
                };
                step_id += 1;
                let mut scan_details = vec![
                    format!("Table: {}", read.table),
                ];
                if let Some(ref idx) = read.index_used {
                    scan_details.push(format!("Index: {}", idx));
                }
                steps.push(ExplainStep {
                    id: step_id,
                    name: scan_name.to_string(),
                    description: format!("Scan table \"{}\"", read.table),
                    cost: plan.estimated_cost * 0.4,
                    rows: plan.estimated_rows,
                    width: read.fields.len() as u64,
                    actual_time_ms: None,
                    details: scan_details,
                });

                // FILTER
                if let Some(ref filter) = read.filter {
                    step_id += 1;
                    steps.push(ExplainStep {
                        id: step_id,
                        name: "Filter".into(),
                        description: format!("WHERE {}", filter.expression),
                        cost: plan.estimated_cost * 0.2,
                        rows: (plan.estimated_rows as f64 * filter.estimated_selectivity) as u64,
                        width: 0,
                        actual_time_ms: None,
                        details: vec![
                            format!("Selectivity: {:.1}%", filter.estimated_selectivity * 100.0),
                            if filter.can_use_index { "Index supported".into() } else { "No index".into() },
                        ],
                    });
                }

                // SORT
                if let Some(ref sort) = read.sort {
                    step_id += 1;
                    steps.push(ExplainStep {
                        id: step_id,
                        name: "Sort".into(),
                        description: format!("ORDER BY {} {:?}", sort.field, sort.direction),
                        cost: plan.estimated_cost * 0.3,
                        rows: plan.estimated_rows,
                        width: 0,
                        actual_time_ms: None,
                        details: vec![
                            format!("Sort key: {}", sort.field),
                            format!("Memory: {}kB", plan.estimated_rows as u64 * 32 / 1000),
                        ],
                    });
                }

                // LIMIT
                if read.limit.is_some() || read.offset.is_some() {
                    step_id += 1;
                    let limit = read.limit.unwrap_or(u64::MAX);
                    let offset = read.offset.unwrap_or(0);
                    steps.push(ExplainStep {
                        id: step_id,
                        name: "Limit".into(),
                        description: format!("LIMIT {} OFFSET {}", limit, offset),
                        cost: 0.01,
                        rows: limit.min(plan.estimated_rows),
                        width: 0,
                        actual_time_ms: None,
                        details: vec![],
                    });
                }
            }
            PlanStatement::Write(write) => {
                step_id += 1;
                let (name, desc) = match &write.write_type {
                    WriteType::Insert { .. } => ("Insert", "INSERT"),
                    WriteType::Update { .. } => ("Update", "UPDATE"),
                    WriteType::Delete { .. } => ("Delete", "DELETE"),
                };
                steps.push(ExplainStep {
                    id: step_id,
                    name: name.to_string(),
                    description: format!("{} on \"{}\"", desc, write.table),
                    cost: plan.estimated_cost,
                    rows: write.estimated_rows_affected,
                    width: 0,
                    actual_time_ms: None,
                    details: vec![format!("Estimated affected: {}", write.estimated_rows_affected)],
                });
            }
            _ => {
                steps.push(ExplainStep {
                    id: 1,
                    name: "Other".into(),
                    description: "Non-read/write operation".into(),
                    cost: 0.0,
                    rows: 0,
                    width: 0,
                    actual_time_ms: None,
                    details: vec![],
                });
            }
        }

        let total_cost: f64 = steps.iter().map(|s| s.cost).sum();
        let max_rows = steps.iter().map(|s| s.rows).max().unwrap_or(0);

        ExplainPlan {
            pipeline: steps,
            estimated_cost: total_cost,
            estimated_rows: max_rows,
            estimated_time_ms: total_cost * 0.1, // simplified: cost → ms
        }
    }

    /// Отобразить EXPLAIN
    pub fn display(&self) -> String {
        let mut out = String::new();

        out.push_str("╔══════════════════════════════════════════════╗\n");
        out.push_str("║        HyperQL EXPLAIN (Engine v2)          ║\n");
        out.push_str("╚══════════════════════════════════════════════╝\n\n");

        out.push_str("  Query Plan:\n\n");

        for (i, step) in self.pipeline.iter().enumerate() {
            let prefix = if i == self.pipeline.len() - 1 {
                "     └──"
            } else {
                "     ├──"
            };

            out.push_str(&format!("{} {}  (cost={:.2} rows={})\n", prefix, step.name, step.cost, step.rows));
            out.push_str(&format!("     │   {}\n", step.description));

            for detail in &step.details {
                out.push_str(&format!("     │   • {}\n", detail));
            }

            if let Some(actual) = step.actual_time_ms {
                out.push_str(&format!("     │   ⏱ Actual: {:.2} ms\n", actual));
            }

            out.push_str("\n");
        }

        out.push_str(&format!("  Estimated:\n"));
        out.push_str(&format!("     Total cost: {:.2}\n", self.estimated_cost));
        out.push_str(&format!("     Total rows: {}\n", self.estimated_rows));
        out.push_str(&format!("     Est. time: {:.2} ms\n", self.estimated_time_ms));

        // Scan recommendation
        for step in &self.pipeline {
            if step.name == "Seq Scan" || step.name == "Full Scan" {
                out.push_str("\n  ⚠ Recommendation:\n");
                out.push_str(&format!("     Sequential scan on step {} — consider adding an index\n", step.id));
            }
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_explain_basic() {
        use crate::query_plan::*;
        let read = ReadPlan {
            table: "users".into(),
            fields: vec!["name".into()],
            filter: Some(FilterNode {
                expression: "age > 18".into(),
                estimated_selectivity: 0.1,
                can_use_index: false,
                suggested_index: None,
                children: vec![],
            }),
            sort: Some(SortNode { field: "name".into(), direction: SortDirection::Asc, estimated_cost: 0.0 }),
            limit: Some(10),
            offset: Some(0),
            join: vec![],
            scan_type: ScanType::SequentialScan,
            index_used: None,
        };

        let plan = QueryPlan::new(1, PlanStatement::Read(read));
        let explain = ExplainPlan::from_query_plan(&plan);

        assert!(explain.pipeline.len() >= 3);
        assert_eq!(explain.pipeline[0].name, "Seq Scan");
        assert_eq!(explain.pipeline[1].name, "Filter");
        assert_eq!(explain.pipeline[2].name, "Sort");
    }
}

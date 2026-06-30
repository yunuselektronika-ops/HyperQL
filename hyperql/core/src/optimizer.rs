use crate::query_plan::*;
use std::collections::HashMap;

/// HyperQL Optimizer — анализирует запросы и даёт рекомендации
pub struct HyperQLOptimizer {
    statistics: TableStatistics,
}

#[derive(Debug, Clone, Default)]
pub struct TableStatistics {
    tables: HashMap<String, TableStat>,
}

#[derive(Debug, Clone)]
pub struct TableStat {
    pub row_count: u64,
    pub size_bytes: u64,
    pub indexes: Vec<String>,
    pub frequent_queries: Vec<String>,
}

impl TableStatistics {
    pub fn new() -> Self {
        let mut tables = HashMap::new();

        tables.insert("users".into(), TableStat {
            row_count: 10000,
            size_bytes: 2_000_000,
            indexes: vec!["users_pkey".into()],
            frequent_queries: vec![
                "FIND users WHERE email = ?".into(),
                "FIND users WHERE age > ?".into(),
            ],
        });

        tables.insert("orders".into(), TableStat {
            row_count: 50000,
            size_bytes: 15_000_000,
            indexes: vec!["orders_pkey".into()],
            frequent_queries: vec![
                "FIND orders WHERE customer_id = ?".into(),
                "FIND orders WHERE created > ?".into(),
            ],
        });

        tables.insert("products".into(), TableStat {
            row_count: 5000,
            size_bytes: 1_000_000,
            indexes: vec!["products_pkey".into()],
            frequent_queries: vec![
                "FIND products WHERE category = ?".into(),
            ],
        });

        TableStatistics { tables }
    }

    pub fn get(&self, name: &str) -> Option<&TableStat> {
        self.tables.get(name)
    }

    pub fn add_table(&mut self, name: &str, stat: TableStat) {
        self.tables.insert(name.to_string(), stat);
    }
}

impl HyperQLOptimizer {
    pub fn new() -> Self {
        HyperQLOptimizer {
            statistics: TableStatistics::new(),
        }
    }

    pub fn with_statistics(stats: TableStatistics) -> Self {
        HyperQLOptimizer { statistics: stats }
    }

    /// Оптимизировать QueryPlan
    pub fn optimize(&mut self, plan: &mut QueryPlan) -> OptimizerReport {
        let mut report = OptimizerReport::new(plan.id);

        match &plan.statement {
            PlanStatement::Read(_) => {
                // Сначала собираем данные из read
                let (table, filter) = if let PlanStatement::Read(read) = &plan.statement {
                    (read.table.clone(), read.filter.clone())
                } else {
                    unreachable!()
                };
                self.optimize_read(plan, &table, &filter, &mut report);
            }
            _ => {}
        }

        for rec in &plan.recommendations {
            report.recommendations.push(rec.clone());
        }

        report.analyzed = true;
        report
    }

    fn optimize_read(&self, plan: &mut QueryPlan, table_name: &str, filter: &Option<FilterNode>, report: &mut OptimizerReport) {
        if let Some(stats) = self.statistics.get(table_name) {
            plan.estimated_rows = stats.row_count;

            report.table_name = table_name.to_string();
            report.table_size = Some(format!("{} rows ({} MB)", stats.row_count, stats.size_bytes / 1_000_000));
            report.indexes = stats.indexes.clone();

            let selectivity = filter.as_ref().map_or(1.0, |f| f.estimated_selectivity);
            plan.estimated_cost = stats.row_count as f64 * selectivity;

            if let Some(ref f) = filter {
                self.analyze_filter_coverage(f, stats, report, table_name);
            }

            for q in &stats.frequent_queries {
                report.frequent_queries.push(q.clone());
            }
        }
    }

    fn analyze_filter_coverage(
        &self,
        filter: &FilterNode,
        stats: &TableStat,
        report: &mut OptimizerReport,
        table: &str,
    ) {
        let field = filter.expression
            .split(&[' ', '=', '<', '>', '!'])
            .find(|s| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .unwrap_or("unknown")
            .to_string();

        let has_index = stats.indexes.iter().any(|idx| idx.contains(&field));
        if !has_index && field != "unknown" {
            let improvement = format!("+{}%", 200 + (stats.row_count / 1000) * 5);
            report.recommendations.push(OptimizerRecommendation {
                priority: RecommendationPriority::High,
                category: RecommendationCategory::Index,
                title: format!("Missing index: {}.{}", table, field),
                description: format!(
                    "Frequent query filters on '{}'. No index found.",
                    field
                ),
                expected_improvement: improvement,
                sql: Some(format!(
                    "CREATE INDEX idx_{}_{} ON \"{}\" (\"{}\");",
                    table, field, table, field
                )),
            });
        }
    }
}

// ======================================================================
// Optimizer Report
// ======================================================================

#[derive(Debug, Clone)]
pub struct OptimizerReport {
    pub plan_id: u64,
    pub analyzed: bool,
    pub table_name: String,
    pub table_size: Option<String>,
    pub indexes: Vec<String>,
    pub recommendations: Vec<OptimizerRecommendation>,
    pub frequent_queries: Vec<String>,
    pub execution_time_ms: Option<f64>,
    pub warnings: Vec<String>,
}

impl OptimizerReport {
    pub fn new(plan_id: u64) -> Self {
        OptimizerReport {
            plan_id,
            analyzed: false,
            table_name: String::new(),
            table_size: None,
            indexes: Vec::new(),
            recommendations: Vec::new(),
            frequent_queries: Vec::new(),
            execution_time_ms: None,
            warnings: Vec::new(),
        }
    }

    /// Показать EXPLAIN для запроса
    pub fn explain(&self) -> String {
        let mut out = String::new();

        out.push_str("╔══════════════════════════════════════════════════════╗\n");
        out.push_str("║           HyperQL EXPLAIN                           ║\n");
        out.push_str("╚══════════════════════════════════════════════════════╝\n\n");

        out.push_str(&format!("📊 Table: {}\n", self.table_name));
        if let Some(ref size) = self.table_size {
            out.push_str(&format!("   Size: {}\n", size));
        }

        if !self.indexes.is_empty() {
            out.push_str(&format!("   Indexes: {}\n", self.indexes.join(", ")));
        }

        if !self.frequent_queries.is_empty() {
            out.push_str("\n📈 Frequent queries:\n");
            for q in &self.frequent_queries {
                out.push_str(&format!("   • {}\n", q));
            }
        }

        if !self.recommendations.is_empty() {
            out.push_str("\n💡 Recommendations:\n");
            for rec in &self.recommendations {
                let tag = match rec.priority {
                    RecommendationPriority::Critical => "🔴 CRITICAL",
                    RecommendationPriority::High => "🟠 HIGH",
                    RecommendationPriority::Medium => "🟡 MEDIUM",
                    RecommendationPriority::Low => "🔵 LOW",
                    RecommendationPriority::Info => "⚪ INFO",
                    RecommendationPriority::Warning => "⚠️  WARNING",
                };
                out.push_str(&format!("\n   {} {}\n", tag, rec.title));
                out.push_str(&format!("      {}\n", rec.description));
                out.push_str(&format!("      ⚡ {}\n", rec.expected_improvement));
                if let Some(ref sql) = rec.sql {
                    out.push_str(&format!("      $ {}\n", sql));
                }
            }
        }

        if !self.warnings.is_empty() {
            out.push_str("\n⚠️  Warnings:\n");
            for w in &self.warnings {
                out.push_str(&format!("   • {}\n", w));
            }
        }

        if let Some(ms) = self.execution_time_ms {
            out.push_str(&format!("\n⏱  Estimated execution: {:.2} ms\n", ms));
        }

        out
    }
}

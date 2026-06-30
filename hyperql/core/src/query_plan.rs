// ======================================================================
// HyperQL Query Plan — план выполнения запроса
// ======================================================================
use crate::types::HyperQLType;

#[derive(Debug, Clone)]
pub struct QueryPlan {
    pub id: u64,
    pub statement: PlanStatement,
    pub estimated_cost: f64,
    pub estimated_rows: u64,
    pub strategy: ExecutionStrategy,
    pub recommendations: Vec<OptimizerRecommendation>,
}

#[derive(Debug, Clone)]
pub enum PlanStatement {
    Read(ReadPlan),
    Write(WritePlan),
    Ddl(DdlPlan),
    Security(SecurityPlan),
    Cluster(ClusterPlan),
}

// ======================================================================
// READ — SELECT / FIND
// ======================================================================
#[derive(Debug, Clone)]
pub struct ReadPlan {
    pub table: String,
    pub fields: Vec<String>,
    pub filter: Option<FilterNode>,
    pub sort: Option<SortNode>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
    pub join: Vec<JoinNode>,
    pub scan_type: ScanType,
    pub index_used: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ScanType {
    SequentialScan,
    IndexScan(String),
    BitmapScan(String),
    FullScan,
}

#[derive(Debug, Clone)]
pub struct FilterNode {
    pub expression: String,
    pub estimated_selectivity: f64,
    pub can_use_index: bool,
    pub suggested_index: Option<String>,
    pub children: Vec<FilterNode>,
}

#[derive(Debug, Clone)]
pub struct SortNode {
    pub field: String,
    pub direction: SortDirection,
    pub estimated_cost: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone)]
pub struct JoinNode {
    pub table: String,
    pub join_type: JoinType,
    pub condition: String,
}

#[derive(Debug, Clone)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    Cross,
}

// ======================================================================
// WRITE — INSERT / UPDATE / DELETE
// ======================================================================
#[derive(Debug, Clone)]
pub struct WritePlan {
    pub table: String,
    pub write_type: WriteType,
    pub estimated_rows_affected: u64,
}

#[derive(Debug, Clone)]
pub enum WriteType {
    Insert { fields: Vec<String>, values_count: usize },
    Update { fields: Vec<(String, String)>, filter: Option<FilterNode> },
    Delete { filter: Option<FilterNode> },
}

// ======================================================================
// DDL
// ======================================================================
#[derive(Debug, Clone)]
pub struct DdlPlan {
    pub object: String,
    pub ddl_type: DdlType,
}

#[derive(Debug, Clone)]
pub enum DdlType {
    CreateTable { fields: Vec<DdlField> },
    DropTable,
    AlterTable { action: String },
}

#[derive(Debug, Clone)]
pub struct DdlField {
    pub name: String,
    pub field_type: String,
    pub native_type: Option<HyperQLType>,
    pub constraints: Vec<String>,
}

// ======================================================================
// Security
// ======================================================================
#[derive(Debug, Clone)]
pub struct SecurityPlan {
    pub role: String,
    pub target: String,
    pub action: SecurityAction,
}

#[derive(Debug, Clone)]
pub enum SecurityAction {
    GrantRead,
    GrantWrite,
    Deny,
}

// ======================================================================
// Cluster
// ======================================================================
#[derive(Debug, Clone)]
pub struct ClusterPlan {
    pub nodes: Vec<String>,
}

// ======================================================================
// Execution Strategy
// ======================================================================
#[derive(Debug, Clone)]
pub enum ExecutionStrategy {
    DirectSQL(String),
    Planned(PlannedStrategy),
    Parallel(Vec<QueryPlan>),
}

#[derive(Debug, Clone)]
pub struct PlannedStrategy {
    pub steps: Vec<ExecutionStep>,
    pub total_estimated_time_ms: f64,
}

#[derive(Debug, Clone)]
pub enum ExecutionStep {
    ScanTable(String),
    UseIndex(String, String),
    Filter(String),
    Sort(String),
    Limit(u64),
    Join(String),
    Aggregate(String),
    Return(Vec<String>),
}

// ======================================================================
// Optimizer Recommendations
// ======================================================================
#[derive(Debug, Clone)]
pub struct OptimizerRecommendation {
    pub priority: RecommendationPriority,
    pub category: RecommendationCategory,
    pub title: String,
    pub description: String,
    pub expected_improvement: String,
    pub sql: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecommendationPriority {
    Critical,
    High,
    Medium,
    Low,
    Info,
    Warning,
}

#[derive(Debug, Clone)]
pub enum RecommendationCategory {
    Index,
    QueryOptimization,
    SchemaChange,
    Rewrite,
    Configuration,
}

// ======================================================================
// Estimated Cost
// ======================================================================
#[derive(Debug, Clone)]
pub struct EstimatedCost {
    pub startup: f64,
    pub total: f64,
    pub rows: u64,
    pub width: u64,
}

impl QueryPlan {
    pub fn new(id: u64, statement: PlanStatement) -> Self {
        QueryPlan {
            id,
            statement,
            estimated_cost: 0.0,
            estimated_rows: 0,
            strategy: ExecutionStrategy::DirectSQL(String::new()),
            recommendations: Vec::new(),
        }
    }

    pub fn add_recommendation(&mut self, rec: OptimizerRecommendation) {
        self.recommendations.push(rec);
    }

    pub fn display(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("Query Plan #{}:\n", self.id));

        match &self.statement {
            PlanStatement::Read(read) => {
                out.push_str(&format!("  Scan: {:?}\n", read.scan_type));
                if let Some(ref idx) = read.index_used {
                    out.push_str(&format!("  Index: {}\n", idx));
                }
                if let Some(ref filter) = read.filter {
                    out.push_str(&format!("  Filter: {}\n", filter.expression));
                }
            }
            PlanStatement::Write(write) => {
                out.push_str(&format!("  Write: {:?}\n", write.write_type));
            }
            PlanStatement::Ddl(ddl) => {
                out.push_str(&format!("  DDL: {:?}\n", ddl.ddl_type));
            }
            _ => {}
        }

        out.push_str(&format!("  Est. cost: {:.2}\n", self.estimated_cost));
        out.push_str(&format!("  Est. rows: {}\n", self.estimated_rows));

        if !self.recommendations.is_empty() {
            out.push_str("\n  ═══ Recommendations ═══\n");
            for rec in &self.recommendations {
                let priority = match rec.priority {
                    RecommendationPriority::Critical => "🔴 CRITICAL",
                    RecommendationPriority::High => "🟠 HIGH",
                    RecommendationPriority::Medium => "🟡 MEDIUM",
                    RecommendationPriority::Low => "🔵 LOW",
                    RecommendationPriority::Info => "⚪ INFO",
                    RecommendationPriority::Warning => "⚠️  WARNING",
                };
                out.push_str(&format!("\n  {}: {}\n", priority, rec.title));
                out.push_str(&format!("     {}\n", rec.description));
                out.push_str(&format!("     Improvement: {}\n", rec.expected_improvement));
                if let Some(ref sql) = rec.sql {
                    out.push_str(&format!("     SQL: {}\n", sql));
                }
            }
        }

        out
    }
}

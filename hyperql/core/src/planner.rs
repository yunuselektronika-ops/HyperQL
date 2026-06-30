use crate::ast::{self, Statement, FindStatement, AddStatement, UpdateStatement, DeleteStatement,
    CreateStatement, DropStatement, AlterStatement, AllowStatement, DenyStatement,
    OptimizeStatement, AnalyzeStatement, CreateClusterStatement, Condition, Permission};
use crate::query_plan::{
    QueryPlan, PlanStatement, ReadPlan, WritePlan, DdlPlan, SecurityPlan, ClusterPlan,
    WriteType, DdlType, DdlField, ScanType, FilterNode, SortNode, SortDirection,
    SecurityAction, OptimizerRecommendation, RecommendationPriority,
    RecommendationCategory,
};
use crate::types::HyperQLType;

/// Query Planner — преобразует AST в QueryPlan
pub struct HyperQLPlanner {
    next_id: u64,
}

impl HyperQLPlanner {
    pub fn new() -> Self {
        HyperQLPlanner { next_id: 1 }
    }

    pub fn plan(&mut self, stmt: &Statement) -> QueryPlan {
        let id = self.next_id;
        self.next_id += 1;

        match stmt {
            Statement::Find(s) => self.plan_find(id, s),
            Statement::Add(s) => self.plan_add(id, s),
            Statement::Update(s) => self.plan_update(id, s),
            Statement::Delete(s) => self.plan_delete(id, s),
            Statement::Create(s) => self.plan_create(id, s),
            Statement::Drop(s) => self.plan_drop(id, s),
            Statement::Alter(s) => self.plan_alter(id, s),
            Statement::Allow(s) => self.plan_allow(id, s),
            Statement::Deny(s) => self.plan_deny(id, s),
            Statement::Optimize(s) => self.plan_optimize(id, s),
            Statement::Analyze(s) => self.plan_analyze(id, s),
            Statement::CreateCluster(s) => self.plan_cluster(id, s),
        }
    }

    fn plan_find(&self, id: u64, stmt: &FindStatement) -> QueryPlan {
        let scan_type = if stmt.condition.is_some() {
            ScanType::SequentialScan
        } else {
            ScanType::FullScan
        };

        let filter = stmt.condition.as_ref().map(|c| FilterNode {
            expression: format!("{:?}", c),
            estimated_selectivity: 0.1,
            can_use_index: false,
            suggested_index: None,
            children: Vec::new(),
        });

        let sort = stmt.sort.as_ref().map(|s| {
            let dir = match s.direction {
                ast::SortDirection::Asc => SortDirection::Asc,
                ast::SortDirection::Desc => SortDirection::Desc,
            };
            SortNode {
                field: s.field.clone(),
                direction: dir,
                estimated_cost: 0.0,
            }
        });

        let fields = stmt.fields.clone().unwrap_or_default();

        let is_seq_scan = matches!(&scan_type, ScanType::SequentialScan);

        let mut plan = QueryPlan::new(id, PlanStatement::Read(ReadPlan {
            table: stmt.name.clone(),
            fields,
            filter,
            sort,
            limit: stmt.limit,
            offset: stmt.offset,
            join: Vec::new(),
            scan_type,
            index_used: None,
        }));

        plan.estimated_cost = 100.0;
        plan.estimated_rows = 1000;

        if is_seq_scan {
            plan.add_recommendation(OptimizerRecommendation {
                priority: RecommendationPriority::Medium,
                category: RecommendationCategory::Index,
                title: "Missing index detected".into(),
                description: format!(
                    "Sequential scan on '{}'. Consider adding an index.",
                    stmt.name
                ),
                expected_improvement: "+200-500%".into(),
                sql: stmt.condition.as_ref().map(|c| {
                    let field = match c {
                        Condition::Comparison { field, .. } => field.clone(),
                        _ => "id".into(),
                    };
                    format!("CREATE INDEX idx_{}_{} ON \"{}\" (\"{}\");", stmt.name, field, stmt.name, field)
                }),
            });
        }

        if stmt.limit.is_none() && stmt.fields.as_ref().map_or(true, |f| f.is_empty()) {
            plan.add_recommendation(OptimizerRecommendation {
                priority: RecommendationPriority::Low,
                category: RecommendationCategory::QueryOptimization,
                title: "Missing LIMIT clause".into(),
                description: "Query returns all rows. Consider adding LIMIT.".into(),
                expected_improvement: "variable".into(),
                sql: Some(format!("{} LIMIT 100", stmt.name)),
            });
        }

        plan
    }

    fn plan_add(&self, id: u64, stmt: &AddStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Write(WritePlan {
            table: stmt.name.clone(),
            write_type: WriteType::Insert {
                fields: stmt.values.iter().map(|(n, _)| n.clone()).collect(),
                values_count: stmt.values.len(),
            },
            estimated_rows_affected: 1,
        }))
    }

    fn plan_update(&self, id: u64, stmt: &UpdateStatement) -> QueryPlan {
        let filter = stmt.condition.as_ref().map(|c| FilterNode {
            expression: format!("{:?}", c),
            estimated_selectivity: 0.2,
            can_use_index: false,
            suggested_index: None,
            children: Vec::new(),
        });

        let mut plan = QueryPlan::new(id, PlanStatement::Write(WritePlan {
            table: stmt.name.clone(),
            write_type: WriteType::Update {
                fields: stmt.sets.iter().map(|(n, v)| (n.clone(), format!("{:?}", v))).collect(),
                filter,
            },
            estimated_rows_affected: 10,
        }));

        if stmt.condition.is_none() {
            plan.add_recommendation(OptimizerRecommendation {
                priority: RecommendationPriority::Warning,
                category: RecommendationCategory::QueryOptimization,
                title: "UPDATE without WHERE".into(),
                description: "This will update ALL rows in the table.".into(),
                expected_improvement: "prevents data loss".into(),
                sql: None,
            });
        }

        plan
    }

    fn plan_delete(&self, id: u64, stmt: &DeleteStatement) -> QueryPlan {
        let filter = stmt.condition.as_ref().map(|c| FilterNode {
            expression: format!("{:?}", c),
            estimated_selectivity: 0.2,
            can_use_index: false,
            suggested_index: None,
            children: Vec::new(),
        });

        let mut plan = QueryPlan::new(id, PlanStatement::Write(WritePlan {
            table: stmt.name.clone(),
            write_type: WriteType::Delete { filter },
            estimated_rows_affected: 5,
        }));

        if stmt.condition.is_none() {
            plan.add_recommendation(OptimizerRecommendation {
                priority: RecommendationPriority::Critical,
                category: RecommendationCategory::QueryOptimization,
                title: "DELETE without WHERE".into(),
                description: "This will DELETE ALL rows in the table!".into(),
                expected_improvement: "prevents catastrophic data loss".into(),
                sql: None,
            });
        }

        plan
    }

    fn plan_create(&self, id: u64, stmt: &CreateStatement) -> QueryPlan {
        let fields: Vec<DdlField> = stmt.fields.iter().map(|f| {
            let type_str = format!("{:?}", f.field_type);
            DdlField {
                name: f.name.clone(),
                native_type: HyperQLType::from_type_name(&type_str),
                field_type: type_str,
                constraints: Vec::new(),
            }
        }).collect();

        let mut plan = QueryPlan::new(id, PlanStatement::Ddl(DdlPlan {
            object: stmt.name.clone(),
            ddl_type: DdlType::CreateTable { fields },
        }));

        plan.add_recommendation(OptimizerRecommendation {
            priority: RecommendationPriority::High,
            category: RecommendationCategory::SchemaChange,
            title: "Add primary key".into(),
            description: format!("Table '{}' has no primary key.", stmt.name),
            expected_improvement: "+100-300% query performance".into(),
            sql: Some(format!(
                "ALTER TABLE \"{}\" ADD COLUMN \"id\" SERIAL PRIMARY KEY;",
                stmt.name
            )),
        });

        plan
    }

    fn plan_drop(&self, id: u64, stmt: &DropStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Ddl(DdlPlan {
            object: stmt.name.clone(),
            ddl_type: DdlType::DropTable,
        }))
    }

    fn plan_alter(&self, id: u64, stmt: &AlterStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Ddl(DdlPlan {
            object: stmt.name.clone(),
            ddl_type: DdlType::AlterTable {
                action: format!("{:?}", stmt.action),
            },
        }))
    }

    fn plan_allow(&self, id: u64, stmt: &AllowStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Security(SecurityPlan {
            role: stmt.role.clone(),
            target: stmt.target.clone(),
            action: match stmt.permission {
                Permission::Read => SecurityAction::GrantRead,
                Permission::Write => SecurityAction::GrantWrite,
            },
        }))
    }

    fn plan_deny(&self, id: u64, stmt: &DenyStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Security(SecurityPlan {
            role: stmt.role.clone(),
            target: stmt.target.clone(),
            action: SecurityAction::Deny,
        }))
    }

    fn plan_optimize(&self, id: u64, _stmt: &OptimizeStatement) -> QueryPlan {
        let mut plan = QueryPlan::new(id, PlanStatement::Ddl(DdlPlan {
            object: "database".into(),
            ddl_type: DdlType::AlterTable { action: "OPTIMIZE".into() },
        }));

        plan.add_recommendation(OptimizerRecommendation {
            priority: RecommendationPriority::Info,
            category: RecommendationCategory::Configuration,
            title: "Auto-vacuum configuration".into(),
            description: "Consider tuning autovacuum settings for better performance.".into(),
            expected_improvement: "+10-20% write throughput".into(),
            sql: Some("ALTER SYSTEM SET autovacuum_vacuum_scale_factor = 0.01;".into()),
        });

        plan
    }

    fn plan_analyze(&self, id: u64, _stmt: &AnalyzeStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Ddl(DdlPlan {
            object: "statistics".into(),
            ddl_type: DdlType::AlterTable { action: "ANALYZE".into() },
        }))
    }

    fn plan_cluster(&self, id: u64, stmt: &CreateClusterStatement) -> QueryPlan {
        QueryPlan::new(id, PlanStatement::Cluster(ClusterPlan {
            nodes: stmt.nodes.clone(),
        }))
    }
}

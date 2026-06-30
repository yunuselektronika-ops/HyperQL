use std::fmt;

// ======================================================================
// AST для HyperQL
// ======================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    // DDL
    Create(CreateStatement),
    Drop(DropStatement),
    Alter(AlterStatement),

    // DML
    Add(AddStatement),
    Update(UpdateStatement),
    Delete(DeleteStatement),

    // Query
    Find(FindStatement),

    // Security
    Allow(AllowStatement),
    Deny(DenyStatement),

    // Optimization
    Optimize(OptimizeStatement),

    // Analysis
    Analyze(AnalyzeStatement),

    // Cluster
    CreateCluster(CreateClusterStatement),
}

// ======================================================================
// CREATE users { name: text, age: number, email: email }
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct CreateStatement {
    pub name: String,
    pub fields: Vec<FieldDef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDef {
    pub name: String,
    pub field_type: FieldType,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldType {
    Text,
    Number,
    Bool,
    Email,
    Date,
    Datetime,
    Json,
    Table(Vec<FieldDef>),
}

// ======================================================================
// DROP users
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct DropStatement {
    pub name: String,
}

// ======================================================================
// ALTER users ADD age: number
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct AlterStatement {
    pub name: String,
    pub action: AlterAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlterAction {
    AddField(FieldDef),
    DropField(String),
}

// ======================================================================
// ADD users { name: "Alex", age: 25 }
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct AddStatement {
    pub name: String,
    pub values: Vec<(String, Value)>,
}

// ======================================================================
// UPDATE users SET name = "Bob" WHERE age > 20
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateStatement {
    pub name: String,
    pub sets: Vec<(String, Value)>,
    pub condition: Option<Condition>,
}

// ======================================================================
// DELETE users WHERE age < 18
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct DeleteStatement {
    pub name: String,
    pub condition: Option<Condition>,
}

// ======================================================================
// FIND users WHERE age > 20 SHOW name, email SORT age DESC LIMIT 10
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct FindStatement {
    pub name: String,
    pub fields: Option<Vec<String>>,
    pub condition: Option<Condition>,
    pub sort: Option<SortClause>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SortClause {
    pub field: String,
    pub direction: SortDirection,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SortDirection {
    Asc,
    Desc,
}

// ======================================================================
// Условия
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    Comparison {
        field: String,
        op: ComparisonOp,
        value: Value,
    },
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
    Not(Box<Condition>),
    In {
        field: String,
        values: Vec<Value>,
    },
    Between {
        field: String,
        low: Value,
        high: Value,
    },
    Like {
        field: String,
        pattern: String,
    },
    NullCheck {
        field: String,
        is_null: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ComparisonOp {
    Eq,
    Neq,
    Lt,
    Gt,
    Le,
    Ge,
}

// ======================================================================
// Значения
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Number(f64),
    Bool(bool),
    Null,
}

// ======================================================================
// ALLOW employee READ customers
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct AllowStatement {
    pub role: String,
    pub permission: Permission,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Permission {
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DenyStatement {
    pub role: String,
    pub target: String,
}

// ======================================================================
// OPTIMIZE DATABASE AUTO
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizeStatement {
    pub target: OptimizeTarget,
    pub mode: OptimizeMode,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OptimizeTarget {
    Database,
    Table(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum OptimizeMode {
    Auto,
    Analyze,
    Reindex,
}

// ======================================================================
// ANALYZE sales EXPLAIN revenue decline
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct AnalyzeStatement {
    pub target: String,
    pub analysis_type: Option<String>,
}

// ======================================================================
// CREATE CLUSTER NODE europe NODE asia
// ======================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct CreateClusterStatement {
    pub nodes: Vec<String>,
}

// ======================================================================
// Display impls
// ======================================================================
impl fmt::Display for Statement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Statement::Create(s) => write!(f, "CREATE {} {{ ... }}", s.name),
            Statement::Drop(s) => write!(f, "DROP {}", s.name),
            Statement::Alter(s) => write!(f, "ALTER {} ...", s.name),
            Statement::Add(s) => write!(f, "ADD {} {{ ... }}", s.name),
            Statement::Update(s) => write!(f, "UPDATE {} ...", s.name),
            Statement::Delete(s) => write!(f, "DELETE {} ...", s.name),
            Statement::Find(s) => {
                write!(f, "FIND {}", s.name)?;
                if let Some(ref fields) = s.fields {
                    write!(f, " SHOW {}", fields.join(", "))?;
                }
                if s.condition.is_some() {
                    write!(f, " WHERE ...")?;
                }
                if s.sort.is_some() {
                    write!(f, " SORT ...")?;
                }
                Ok(())
            }
            Statement::Allow(s) => write!(f, "ALLOW {} {:?} {}", s.role, s.permission, s.target),
            Statement::Deny(s) => write!(f, "DENY {} {}", s.role, s.target),
            Statement::Optimize(s) => write!(f, "OPTIMIZE {:?} {:?}", s.target, s.mode),
            Statement::Analyze(s) => write!(f, "ANALYZE {}", s.target),
            Statement::CreateCluster(s) => write!(f, "CREATE CLUSTER with {} nodes", s.nodes.len()),
        }
    }
}

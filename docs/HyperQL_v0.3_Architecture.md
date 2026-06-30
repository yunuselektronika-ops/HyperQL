# HyperQL v0.3 Architecture Design

## Native Execution Layer

### Executive Summary

HyperQL v0.3 marks the transition from "SQL translator" to **native execution
engine**. PostgreSQL is no longer the core — it becomes one of many storage
backends.

---

## Architecture

```
HyperQL CLI / Driver
       |
       ↓
   ┌─────────────────────────────┐
   │    HyperQL Core API          │
   │    (lib.rs)                  │
   └─────────────────────────────┘
       |
       ↓
   ┌─────────────────────────────┐
   │    Parser → AST             │
   │    Validator                 │
   │    Planner → QueryPlan      │
   │    Optimizer                 │
   └─────────────────────────────┘
       |
       ↓
   ┌─────────────────────────────┐
   │    Execution Engine          │  ← NEW
   │                              │
   │    ┌───────────────────────┐ │
   │    │  Pipeline:            │ │
   │    │  SCAN → FILTER →      │ │
   │    │  SORT → JOIN →        │ │
   │    │  LIMIT → PROJECT      │ │
   │    └───────────────────────┘ │
   └─────────────────────────────┘
       |
       ↓
   ┌─────────────────────────────┐
   │    Storage Interface         │  ← NEW
   │    (trait StorageEngine)     │
   │                              │
   │    ┌─── InMemoryStorage     │
   │    ├─── PostgresStorage     │
   │    ├─── SQLiteStorage (v0.5)│
   │    └─── HyperData (v1.0)   │
   └─────────────────────────────┘
```

---

## Layer 1: Execution Engine

**Location**: `hyperql/core/src/executor/`

### Pipeline Model

Every query becomes a pipeline of operators:

```
FIND users WHERE age > 18 SHOW name SORT age DESC LIMIT 10
```

Pipeline:

```
┌─────────────────────────────────────────────────────┐
│ [1] SCAN users                                      │
│     Reads rows from storage                          │
├─────────────────────────────────────────────────────┤
│ [2] FILTER age > 18                                 │
│     Evaluates predicate per row                      │
├─────────────────────────────────────────────────────┤
│ [3] PROJECT name                                    │
│     Selects columns                                  │
├─────────────────────────────────────────────────────┤
│ [4] SORT age DESC                                   │
│     Sorts by field                                   │
├─────────────────────────────────────────────────────┤
│ [5] LIMIT 10                                        │
│     Truncates to N rows                              │
└─────────────────────────────────────────────────────┘
```

### Operators

| Operator | Input | Output | Status |
|----------|-------|--------|--------|
| `ScanOperator` | table name | row stream | ✅ v0.3 |
| `FilterOperator` | row stream | filtered stream | ✅ v0.3 |
| `SortOperator` | row stream | sorted stream | ✅ v0.3 |
| `JoinOperator` | 2 streams | joined stream | ✅ v0.3 |
| `LimitOperator` | row stream | truncated stream | ✅ v0.3 |
| `ProjectOperator` | row stream | column subset | ✅ v0.3 |
| `AggregateOperator` | row stream | aggregated | 🚧 v0.4 |
| `IndexScanOperator` | index + table | row stream | 🚧 v0.4 |

### Execution Plan Display

```
╔══════════════════════════════════════════════╗
║        HyperQL Execution Plan               ║
╚══════════════════════════════════════════════╝

  Pipeline:

    [1] SCAN users
        │ scan_type: SequentialScan
    [2] FILTER age > 18
        │ selectivity: 10.0%
    [3] SORT age DESC
    [4] LIMIT 10 OFFSET 0

  Scan Strategy: SEQUENTIAL SCAN
  ⚠ Consider adding an index

  Output columns: name

  Estimated cost: 100.00
  Estimated rows: 1000

  ═══ Optimization Recommendations ═══

    🟠 HIGH: Missing index on users.age
         Expected speed: +340%
```

---

## Layer 2: Storage Interface

**Location**: `hyperql/core/src/storage/`

### Trait Definition

```rust
pub trait StorageEngine: Send + Sync {
    fn name(&self) -> &str;
    fn create_table(&mut self, name: &str, fields: &[DdlField]) -> Result<(), String>;
    fn scan(&self, table: &str, scan_type: &ScanType, index: Option<&str>) -> Result<DataChunk, String>;
    fn insert(&mut self, table: &str, fields: &[String], values_count: usize) -> Result<usize, String>;
    // ...
}
```

### Implementations

| Storage Engine | Status | Use Case |
|---------------|--------|----------|
| `InMemoryStorage` | ✅ v0.3 | Dev / Testing |
| `PostgresStorage` | ✅ v0.3 (stub) | Production via libpq |
| `SQLiteStorage` | 🚧 v0.5 | Embedded |
| `HyperData` (native) | 🚧 v1.0 | Production native |

PostgreSQL becomes **one of many** storage engines:

```
ExecutionEngine
    ↓
StorageInterface
    ↓
    ├── InMemory (dev)
    └── PostgresStorage (production)
            ↓
         libpq → PostgreSQL
```

---

## Layer 3: FFI Bridge

**Location**: `hyperql/core/src/ffi/`

### C-compatible interface for PostgreSQL integration

```rust
// Rust → C FFI
#[no_mangle]
pub extern "C" fn hyperql_parse_query(input: *const c_char) -> *const c_char {
    // Returns JSON query plan
}

#[no_mangle]
pub extern "C" fn hyperql_execute_plan(plan_json: *const c_char) -> *const c_char {
    // Executes plan via ExecutionEngine
}
```

### libpq Wrapper (planned for v0.4)

```rust
pub struct PgConnection {
    conn: *mut PGconn,
}

impl PgConnection {
    pub fn connect(conn_string: &str) -> Result<Self>;
    pub fn execute(&self, sql: &str) -> Result<PgResult>;
    pub fn prepare(&self, name: &str, sql: &str) -> Result<()>;
}
```

---

## Layer 4: Security Engine

**Location**: `hyperql/core/src/security/`

### Features

- **Role-based access control** (RBAC)
- **Column-level security**: restrict which columns a role can see
- **Row-level security** (RLS): filter rows by condition
- **Audit log**: track all access attempts

### Example

```hyperql
CREATE ROLE manager
CREATE ROLE employee

ALLOW manager READ customers
ALLOW employee READ customers.name, customers.email
DENY employee customers.salary

-- Row-level security:
-- employee can only see their department
ALLOW employee READ orders
    WHERE department = user_department
```

### Architecture

```
Query → SecurityEngine.authorize()
    ↓
    ├── Role exists?
    ├── Has Read/Write permission?
    ├── Column-level filter?
    └── Row-level filter?
    ↓
Authorized (or denied + audit log)
```

---

## Layer 5: Vector + AI Engine

**Location**: `hyperql/core/src/vector/`

### Features

- **Cosine / Euclidean / DotProduct similarity**
- **Flat, IVF, HNSW index types**
- **Search by natural language** (embedding generation placeholder)

### User Syntax (future)

```hyperql
SEARCH documents
BY similarity
TO "database optimization techniques"
LIMIT 10
```

### Internal Flow

```
"database optimization"
    ↓
Embedding model (ONNX / OpenAI)
    ↓
[0.1, 0.3, 0.8, ...]  (384-dim vector)
    ↓
VectorEngine.search()
    ↓
HNSW index lookup
    ↓
Top-K results
```

---

## File Map (v0.3)

```
hyperql/core/src/
├── lib.rs              # Core API
├── ast.rs              # AST nodes
├── parser.rs           # HyperQL parser
├── planner.rs          # AST → QueryPlan
├── optimizer.rs        # Plan optimizer
├── converter.rs        # HyperQL → SQL (legacy)
├── executor/
│   ├── mod.rs
│   ├── engine.rs       # ExecutionEngine
│   └── operators.rs    # Pipeline operators
├── storage/
│   ├── mod.rs          # StorageEngine trait
│   └── postgres_storage.rs
├── ffi/
│   ├── mod.rs
│   └── postgres_bridge.rs
├── security/
│   └── mod.rs          # RBAC + audit
├── vector/
│   └── mod.rs          # Vector search
└── types.rs            # Native types

hyperql/cli/src/
└── main.rs             # Interactive CLI
```

---

## Migration Path: v0.2 → v0.3

| Component | v0.2 | v0.3 |
|-----------|------|------|
| Execution | SQL generation only | Native pipeline |
| Storage | PostgreSQL only | Interface + InMemory |
| FFI | — | Bridge layer (stub) |
| Security | ALLOW/DENY in parser | Full engine |
| Vector | Type definitions | Search engine |
| Tests | 11 | 22 |

---

## Next: v0.4

- Real libpq FFI bindings
- Filter expression evaluation (WHERE)
- Index-aware Scan operator
- Aggregate operators (COUNT, SUM, AVG)
- Prepared statements
- Benchmark suite

---

*HyperQL v0.3 Architecture — 2026*

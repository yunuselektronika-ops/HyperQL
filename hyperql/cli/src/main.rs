use std::io::{self, Write, BufRead};
use hyperql_core::executor::ExecutionEngine;
use hyperql_core::storage::InMemoryStorage;
use hyperql_core::ast::Statement;

fn main() {
    let mut app = HyperQLApp::new();
    app.run();
}

struct HyperQLApp {
    core: hyperql_core::HyperQL,
    engine: ExecutionEngine,
    connected: bool,
    current_db: String,
}

impl HyperQLApp {
    fn new() -> Self {
        let storage = Box::new(InMemoryStorage::new());
        HyperQLApp {
            core: hyperql_core::HyperQL::new(),
            engine: ExecutionEngine::new(storage),
            connected: false,
            current_db: String::new(),
        }
    }

    fn run(&mut self) {
        self.print_banner();

        loop {
            print!("hyperql> ");
            io::stdout().flush().unwrap();

            let mut input = String::new();
            match io::stdin().lock().read_line(&mut input) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => {
                    eprintln!("Error: {}", e);
                    break;
                }
            }

            let input = input.trim();

            if input.is_empty() {
                continue;
            }

            if input.starts_with('.') {
                if !self.handle_dot_command(input) {
                    break;
                }
                continue;
            }

            match input.to_uppercase().as_str() {
                "EXIT" | "QUIT" => {
                    println!("Goodbye!");
                    break;
                }
                "HELP" => {
                    self.print_help();
                    continue;
                }
                _ => {}
            }

            match self.core.explain(input) {
                Ok(explain) => {
                    if let Statement::Create(ref create) = explain.statement {
                        self.core.register_table(&create.name, create.fields.clone());
                    }

                    match self.engine.execute(&explain.plan) {
                        Ok(result) => {
                            println!("\n  ✓ Query executed");
                            if !result.data.rows.is_empty() {
                                println!("  Columns: {}", result.data.columns.join(", "));
                                for row in &result.data.rows {
                                    let vals: Vec<String> = row.iter().map(|v| format!("{:?}", v)).collect();
                                    println!("  │ {}", vals.join(", "));
                                }
                            }
                            println!("  Rows affected: {}", result.rows_affected);

                            if let Some(ref plan_str) = result.plan {
                                println!("\n{}", plan_str);
                            } else {
                                let plan_str = ExecutionEngine::explain_plan(&explain.plan);
                                println!("\n{}", plan_str);
                            }

                            let optimizer_text = explain.report.explain();
                            if !optimizer_text.is_empty() {
                                println!("{}", optimizer_text);
                            }
                            if let Some(sql) = explain.sql {
                                println!("  SQL: {}", sql);
                            }
                        }
                        Err(e) => {
                            println!("\n  ✗ Execution error: {}", e);
                            let plan_str = ExecutionEngine::explain_plan(&explain.plan);
                            println!("\n{}", plan_str);
                            let optimizer_text = explain.report.explain();
                            if !optimizer_text.is_empty() {
                                println!("{}", optimizer_text);
                            }
                        }
                    }
                }
                Err(e) => {
                    println!("\n  ✗ Error: {}", e);
                }
            }
            println!();
        }
    }

    fn handle_dot_command(&mut self, input: &str) -> bool {
        let parts: Vec<&str> = input.split_whitespace().collect();
        if parts.is_empty() {
            return true;
        }

        match parts[0] {
            ".exit" | ".quit" => {
                println!("Goodbye!");
                return false;
            }
            ".help" | ".?" => {
                self.print_dot_help();
            }
            ".connect" => {
                if parts.len() > 1 {
                    self.current_db = parts[1].to_string();
                    self.connected = true;
                    println!("Connected to {}", self.current_db);
                } else {
                    println!("Usage: .connect <database>");
                }
            }
            ".tables" => {
                println!("\n  Available tables:");
                println!("    • users");
                println!("    • orders");
                println!("    • products");
                println!("    • customers");
                println!("    • sales");
                println!();
                println!("  Use .schema <table> for details");
            }
            ".schema" => {
                if parts.len() > 1 {
                    self.print_schema(parts[1]);
                } else {
                    println!("Usage: .schema <table_name>");
                }
            }
            ".explain" => {
                let rest = parts[1..].join(" ");
                if !rest.is_empty() {
                    self.explain_query(&rest);
                } else {
                    println!("Usage: .explain <hyperql_query>");
                }
            }
            ".optimize" => {
                println!("\n  ═══ Optimization Report ═══\n");
                let recs = self.engine.get_index_recommendations();
                println!("  📊 Index Recommendations:");
                if recs.is_empty() {
                    println!("     (none — all columns adequately indexed)");
                } else {
                    for rec in &recs {
                        let idx_name = format!("idx_{}_{}", rec.table, rec.column);
                        println!("     🟠 {} (filters: {})",
                            idx_name, rec.filter_count);
                        println!("        CREATE INDEX {} ON \"{}\" (\"{}\");",
                            idx_name, rec.table, rec.column);
                    }
                }
                let stats = self.engine.stats();
                println!();
                println!("  📊 Execution Statistics:");
                println!("     • Total queries: {}", stats.total_queries);
                println!("     • Index scans: {}", stats.index_scans);
                println!("     • Seq scans: {}", stats.seq_scans);
                println!("     • Filters applied: {}", stats.filters_applied);
                println!("     • Joins performed: {}", stats.joins_performed);
            }
            ".engine" => {
                let stats = self.engine.stats();
                println!("\n  ═══ Execution Engine ═══\n");
                println!("  Engine: Native HyperQL Execution Engine v0.4");
                println!("  Storage: InMemory (dev mode)");
                println!();
                println!("  📊 Statistics:");
                println!("     • Total queries executed: {}", stats.total_queries);
                println!("     • Total rows processed: {}", stats.rows_processed);
                println!("     • Total execution time: {:.2} ms", stats.total_time_ms);
                println!("     • Cache hits: {}", stats.cache_hits);
                println!("     • Cache misses: {}", stats.cache_misses);
                println!("     • Index scans: {}", stats.index_scans);
                println!("     • Seq scans: {}", stats.seq_scans);
                println!("     • Filters applied: {}", stats.filters_applied);
                println!("     • Joins performed: {}", stats.joins_performed);
                println!();
                let recs = self.engine.get_index_recommendations();
                if !recs.is_empty() {
                    println!("  💡 Index Recommendations:");
                    for rec in &recs {
                        let idx_name = format!("idx_{}_{}", rec.table, rec.column);
                    println!("     • {} ({} filters recorded)",
                            idx_name, rec.filter_count);
                    }
                }
                println!();
                println!("  🔧 Mode: Native Execution (no SQL generation)");
            }
            ".status" => {
                println!("\n  HyperQL Status:");
                println!("     Version: 0.4.0");
                if self.connected {
                    println!("     Database: {} (connected)", self.current_db);
                } else {
                    println!("     Database: not connected");
                }
                println!("     Engine: Native HyperQL Execution Engine v0.4");
                println!("     Storage: InMemory (dev) / PostgreSQL (production)");
                println!("     Mode: Full AST Execution with Index Advisor");
            }
            ".clear" => {
                print!("\x1B[2J\x1B[1;1H");
                io::stdout().flush().unwrap();
            }
            ".version" => {
                println!("HyperQL CLI v0.4.0");
                println!("Core: hyperql-core v0.2.0");
                println!("Engine: Native Execution + Index Advisor");
            }
            _ => {
                println!("Unknown command: {}. Type .help for available commands.", parts[0]);
            }
        }
        true
    }

    fn explain_query(&mut self, query: &str) {
        match self.core.explain(query) {
            Ok(explain) => {
                if let Statement::Create(ref create) = explain.statement {
                    self.core.register_table(&create.name, create.fields.clone());
                }
                let exec_plan = hyperql_core::executor::ExecutionEngine::explain_plan(&explain.plan);
                println!("\n{}", exec_plan);
                println!("{}", explain.report.explain());
                if let Some(sql) = explain.sql {
                    println!("  SQL Translation: {}\n", sql);
                }
            }
            Err(e) => {
                println!("\n  ✗ Error: {}", e);
            }
        }
    }

    fn print_schema(&self, table: &str) {
        let schema = match table {
            "users" => vec![
                ("id", "number (SERIAL PK)"),
                ("name", "text"),
                ("age", "number"),
                ("email", "email"),
                ("active", "bool"),
                ("created", "datetime"),
            ],
            "orders" => vec![
                ("id", "number (SERIAL PK)"),
                ("customer_id", "number"),
                ("total", "money"),
                ("status", "text"),
                ("created", "datetime"),
            ],
            "products" => vec![
                ("id", "number (SERIAL PK)"),
                ("name", "text"),
                ("price", "money"),
                ("category", "text"),
                ("available", "bool"),
                ("tags", "json"),
            ],
            "customers" => vec![
                ("id", "number (SERIAL PK)"),
                ("name", "text"),
                ("email", "email"),
                ("phone", "phone"),
                ("address", "json"),
                ("created", "datetime"),
            ],
            "sales" => vec![
                ("id", "number"),
                ("product", "text"),
                ("amount", "money"),
                ("date", "date"),
            ],
            _ => {
                println!("Table '{}' not found.", table);
                return;
            }
        };

        println!("\n  Schema: {}", table);
        println!("  ───────────────────────────────");
        for (col, col_type) in schema {
            println!("  │ {:<20} {}", col, col_type);
        }
        println!("  ───────────────────────────────\n");
    }

    fn print_banner(&self) {
        println!("╔══════════════════════════════════════════════╗");
        println!("║        HyperQL Database v0.4.0               ║");
        println!("║     Intelligent Query Language for Data       ║");
        println!("╚══════════════════════════════════════════════╝");
        println!();
        println!("  Type HELP for commands");
        println!("  Type .help for dot commands");
        println!("  Type EXIT to quit");
        println!();
    }

    fn print_help(&self) {
        println!("\n=== HyperQL Commands ===");
        println!();
        println!("  CREATE <name> {{ field: type, ... }}   create table");
        println!("  DROP <name>                            drop table");
        println!("  ADD <name> {{ field: value, ... }}     insert record");
        println!("  FIND <name> [WHERE ...] [SHOW ...]      query data");
        println!("    [SORT field [ASC|DESC]] [LIMIT n]");
        println!("  UPDATE <name> SET field = value");
        println!("    [WHERE condition]                    update records");
        println!("  DELETE <name> [WHERE condition]        delete records");
        println!("  ALLOW <role> READ|WRITE <table>        grant permission");
        println!("  DENY <role> <table>                    deny permission");
        println!("  OPTIMIZE DATABASE AUTO                 optimize database");
        println!("  ANALYZE <table> [EXPLAIN ...]          analyze data");
        println!("  CREATE CLUSTER NODE <name> ...         define cluster");
        println!();
        println!("  Types: text, number, bool, email, phone, money,");
        println!("         date, datetime, json, geo, vector, image");
        println!("  Operators: =, !=, <, >, <=, >=");
        println!("  Logical: AND, OR, NOT");
        println!("  Comments: -- text");
        println!();
    }

    fn print_dot_help(&self) {
        println!("\n=== Dot Commands ===");
        println!("  .connect <db>     connect to database");
        println!("  .tables           list tables");
        println!("  .schema <table>   show table schema");
        println!("  .explain <query>  show query plan");
        println!("  .optimize         show optimization & index report");
        println!("  .engine           show execution engine status");
        println!("  .status           show connection status");
        println!("  .version          show version");
        println!("  .clear            clear screen");
        println!("  .help, .?         show this help");
        println!("  .exit, .quit      exit");
        println!();
    }
}

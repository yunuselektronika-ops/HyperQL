pub mod ast;
pub mod token;
pub mod error;
pub mod lexer;
pub mod parser;
pub mod validator;
pub mod converter;
pub mod query_plan;
pub mod planner;
pub mod optimizer;
pub mod types;
pub mod executor;
pub mod storage;
pub mod ffi;
pub mod security;
pub mod vector;
pub mod transaction;

use error::ParseResult;
use ast::Statement;

/// Главный интерфейс HyperQL Core
pub struct HyperQL {
    parser: parser::HyperQLParser,
    validator: validator::HyperQLValidator,
    converter: converter::HyperQLConverter,
    planner: planner::HyperQLPlanner,
    optimizer: optimizer::HyperQLOptimizer,
}

impl HyperQL {
    pub fn new() -> Self {
        HyperQL {
            parser: parser::HyperQLParser::new(),
            validator: validator::HyperQLValidator::new(),
            converter: converter::HyperQLConverter::new(),
            planner: planner::HyperQLPlanner::new(),
            optimizer: optimizer::HyperQLOptimizer::new(),
        }
    }

    /// Полный цикл: парсинг + валидация + конвертация
    pub fn process(&mut self, input: &str) -> ParseResult<ProcessResult> {
        let stmt = self.parser.parse(input)?;
        self.validator.validate(&stmt)?;
        self.register_if_create(&stmt);
        let sql = self.converter.convert(&stmt)
            .map_err(|e| error::ParseError::new(e, error::ErrorKind::SemanticError))?;
        Ok(ProcessResult {
            statement: stmt,
            sql,
        })
    }

    /// Парсинг нескольких выражений
    pub fn process_multiple(&mut self, input: &str) -> ParseResult<Vec<ProcessResult>> {
        let stmts = self.parser.parse_multiple(input)?;
        let mut results = Vec::new();
        for stmt in stmts {
            self.validator.validate(&stmt)?;
            self.register_if_create(&stmt);
            let sql = self.converter.convert(&stmt)
                .map_err(|e| error::ParseError::new(e, error::ErrorKind::SemanticError))?;
            results.push(ProcessResult { sql, statement: stmt });
        }
        Ok(results)
    }

    /// Парсинг + Query Plan + оптимизация
    pub fn explain(&mut self, input: &str) -> ParseResult<ExplainResult> {
        let stmt = self.parser.parse(input)?;
        self.validator.validate(&stmt)?;
        let mut plan = self.planner.plan(&stmt);
        let report = self.optimizer.optimize(&mut plan);
        let sql = self.converter.convert(&stmt).ok();
        Ok(ExplainResult {
            statement: stmt,
            plan,
            report,
            sql,
        })
    }

    /// Только парсинг
    pub fn parse(&mut self, input: &str) -> ParseResult<Statement> {
        self.parser.parse(input)
    }

    pub fn register_table(&mut self, name: &str, fields: Vec<ast::FieldDef>) {
        self.validator.add_schema(name, fields);
    }

    fn register_if_create(&mut self, stmt: &Statement) {
        if let Statement::Create(create) = stmt {
            self.validator.add_schema(&create.name, create.fields.clone());
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessResult {
    pub statement: Statement,
    pub sql: String,
}

#[derive(Debug, Clone)]
pub struct ExplainResult {
    pub statement: Statement,
    pub plan: query_plan::QueryPlan,
    pub report: optimizer::OptimizerReport,
    pub sql: Option<String>,
}

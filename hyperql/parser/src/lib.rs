pub mod token;
pub mod ast;
pub mod error;
pub mod lexer;
pub mod parser;
pub mod validator;
pub mod converter;

use error::ParseResult;
use ast::Statement;

/// Главный интерфейс HyperQL
pub struct HyperQL {
    parser: parser::HyperQLParser,
    validator: validator::HyperQLValidator,
    converter: converter::HyperQLConverter,
}

impl HyperQL {
    pub fn new() -> Self {
        HyperQL {
            parser: parser::HyperQLParser::new(),
            validator: validator::HyperQLValidator::new(),
            converter: converter::HyperQLConverter::new(),
        }
    }

    /// Парсинг + валидация + конвертация одного выражения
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

    /// Парсинг + конвертация нескольких выражений (последовательно)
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

    fn register_if_create(&mut self, stmt: &Statement) {
        if let Statement::Create(create) = stmt {
            self.validator.add_schema(&create.name, create.fields.clone());
        }
    }

    /// Только парсинг (без валидации и конвертации)
    pub fn parse(&mut self, input: &str) -> ParseResult<Statement> {
        self.parser.parse(input)
    }

    /// Добавить схему для валидации
    pub fn register_table(&mut self, name: &str, fields: Vec<ast::FieldDef>) {
        self.validator.add_schema(name, fields);
    }
}

#[derive(Debug, Clone)]
pub struct ProcessResult {
    pub statement: Statement,
    pub sql: String,
}

use crate::ast::*;
use crate::error::{ParseError, ErrorKind, ParseResult};
use std::collections::HashMap;

/// Валидатор HyperQL — проверяет семантику запросов
pub struct HyperQLValidator {
    schemas: HashMap<String, Vec<FieldDef>>,
}

impl HyperQLValidator {
    pub fn new() -> Self {
        HyperQLValidator {
            schemas: HashMap::new(),
        }
    }

    /// Добавить схему таблицы
    pub fn add_schema(&mut self, name: &str, fields: Vec<FieldDef>) {
        self.schemas.insert(name.to_string(), fields);
    }

    /// Валидация выражения
    pub fn validate(&self, stmt: &Statement) -> ParseResult<()> {
        match stmt {
            Statement::Create(s) => self.validate_create(s),
            Statement::Drop(s) => self.validate_drop(s),
            Statement::Add(s) => self.validate_add(s),
            Statement::Update(s) => self.validate_update(s),
            Statement::Delete(s) => self.validate_delete(s),
            Statement::Find(s) => self.validate_find(s),
            Statement::Allow(_) => Ok(()),
            Statement::Deny(_) => Ok(()),
            Statement::Optimize(_) => Ok(()),
            Statement::Analyze(_) => Ok(()),
            Statement::CreateCluster(_) => Ok(()),
            Statement::Alter(s) => self.validate_alter(s),
        }
    }

    fn validate_create(&self, stmt: &CreateStatement) -> ParseResult<()> {
        if self.schemas.contains_key(&stmt.name) {
            return Err(ParseError::new(
                format!("Таблица '{}' уже существует", stmt.name),
                ErrorKind::SemanticError,
            ));
        }
        Ok(())
    }

    fn validate_drop(&self, stmt: &DropStatement) -> ParseResult<()> {
        if !self.schemas.contains_key(&stmt.name) {
            return Err(ParseError::new(
                format!("Таблица '{}' не существует", stmt.name),
                ErrorKind::SemanticError,
            ));
        }
        Ok(())
    }

    fn validate_add(&self, stmt: &AddStatement) -> ParseResult<()> {
        let schema = self.get_schema(&stmt.name)?;
        for (field_name, _) in &stmt.values {
            if !schema.iter().any(|f| &f.name == field_name) {
                return Err(ParseError::new(
                    format!("Поле '{}' не существует в таблице '{}'", field_name, stmt.name),
                    ErrorKind::SemanticError,
                ));
            }
        }
        Ok(())
    }

    fn validate_update(&self, stmt: &UpdateStatement) -> ParseResult<()> {
        let _schema = self.get_schema(&stmt.name)?;
        self.validate_condition(&stmt.condition, &stmt.name)?;
        Ok(())
    }

    fn validate_delete(&self, stmt: &DeleteStatement) -> ParseResult<()> {
        let _schema = self.get_schema(&stmt.name)?;
        self.validate_condition(&stmt.condition, &stmt.name)?;
        Ok(())
    }

    fn validate_find(&self, stmt: &FindStatement) -> ParseResult<()> {
        let schema = self.get_schema(&stmt.name)?;

        if let Some(ref fields) = stmt.fields {
            for field in fields {
                if !schema.iter().any(|f| &f.name == field) {
                    return Err(ParseError::new(
                        format!("Поле '{}' не существует в таблице '{}'", field, stmt.name),
                        ErrorKind::SemanticError,
                    ));
                }
            }
        }

        self.validate_condition(&stmt.condition, &stmt.name)?;
        Ok(())
    }

    fn validate_alter(&self, stmt: &AlterStatement) -> ParseResult<()> {
        let _schema = self.get_schema(&stmt.name)?;
        Ok(())
    }

    fn validate_condition(&self, condition: &Option<Condition>, table: &str) -> ParseResult<()> {
        if let Some(ref cond) = condition {
            self.validate_condition_rec(cond, table)?;
        }
        Ok(())
    }

    fn validate_condition_rec(&self, condition: &Condition, table: &str) -> ParseResult<()> {
        match condition {
            Condition::Comparison { field, .. } => {
                let schema = self.get_schema(table)?;
                if !schema.iter().any(|f| &f.name == field) {
                    return Err(ParseError::new(
                        format!("Поле '{}' не существует в таблице '{}'", field, table),
                        ErrorKind::SemanticError,
                    ));
                }
                Ok(())
            }
            Condition::And(l, r) | Condition::Or(l, r) => {
                self.validate_condition_rec(l, table)?;
                self.validate_condition_rec(r, table)
            }
            Condition::Not(c) => self.validate_condition_rec(c, table),
            Condition::In { field, .. } => {
                let schema = self.get_schema(table)?;
                if !schema.iter().any(|f| &f.name == field) {
                    return Err(ParseError::new(
                        format!("Поле '{}' не существует в таблице '{}'", field, table),
                        ErrorKind::SemanticError,
                    ));
                }
                Ok(())
            }
            Condition::Between { field, .. } => {
                let schema = self.get_schema(table)?;
                if !schema.iter().any(|f| &f.name == field) {
                    return Err(ParseError::new(
                        format!("Поле '{}' не существует в таблице '{}'", field, table),
                        ErrorKind::SemanticError,
                    ));
                }
                Ok(())
            }
            Condition::Like { field, .. } => {
                let schema = self.get_schema(table)?;
                if !schema.iter().any(|f| &f.name == field) {
                    return Err(ParseError::new(
                        format!("Поле '{}' не существует в таблице '{}'", field, table),
                        ErrorKind::SemanticError,
                    ));
                }
                Ok(())
            }
            Condition::NullCheck { field, .. } => {
                let schema = self.get_schema(table)?;
                if !schema.iter().any(|f| &f.name == field) {
                    return Err(ParseError::new(
                        format!("Поле '{}' не существует в таблице '{}'", field, table),
                        ErrorKind::SemanticError,
                    ));
                }
                Ok(())
            }
        }
    }

    fn get_schema(&self, name: &str) -> ParseResult<&Vec<FieldDef>> {
        self.schemas.get(name).ok_or_else(|| {
            ParseError::new(
                format!("Таблица '{}' не существует", name),
                ErrorKind::SemanticError,
            )
        })
    }
}

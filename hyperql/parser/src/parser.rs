use crate::token::Token;
use crate::ast::*;
use crate::error::{ParseError, ErrorKind, ParseResult};
use crate::lexer::HyperQLLexer;

/// Парсер HyperQL
pub struct HyperQLParser {
    lexer: HyperQLLexer<'static>,
    _input: String,
}

impl HyperQLParser {
    pub fn new() -> Self {
        HyperQLParser {
            lexer: HyperQLLexer::new(""),
            _input: String::new(),
        }
    }

    /// Парсинг одного выражения
    pub fn parse(&mut self, input: &str) -> ParseResult<Statement> {
        self._input = input.to_string();
        let input_ref: &str = &self._input;
        let static_str: &'static str = unsafe { std::mem::transmute(input_ref) };
        let mut lexer = HyperQLLexer::new(static_str);
        lexer.tokenize()?;
        self.lexer = lexer;

        let stmt = self.parse_statement()?;

        if self.lexer.position < self.lexer.tokens.len() {
            let remaining: Vec<String> = self.lexer.tokens[self.lexer.position..]
                .iter()
                .map(|(_, v, _)| v.clone())
                .collect();
            return Err(ParseError::new(
                format!("Неожиданные токены после завершения команды: {}", remaining.join(" ")),
                ErrorKind::UnexpectedToken,
            ));
        }

        Ok(stmt)
    }

    /// Парсинг нескольких выражений (разделённых ;)
    pub fn parse_multiple(&mut self, input: &str) -> ParseResult<Vec<Statement>> {
        self._input = input.to_string();
        let input_ref: &str = &self._input;
        let static_str: &'static str = unsafe { std::mem::transmute(input_ref) };
        let mut lexer = HyperQLLexer::new(static_str);
        lexer.tokenize()?;
        self.lexer = lexer;

        let mut statements = Vec::new();

        while self.lexer.position < self.lexer.tokens.len() {
            let stmt = self.parse_statement()?;
            statements.push(stmt);

            if self.lexer.check(Token::Semicolon) {
                self.lexer.advance();
            }
        }

        Ok(statements)
    }

    fn parse_statement(&mut self) -> ParseResult<Statement> {
        let tok = self.lexer.peek().ok_or_else(|| {
            ParseError::new("Пустой запрос", ErrorKind::InvalidSyntax)
        })?.clone();

        match tok.0 {
            Token::Create => self.parse_create(),
            Token::Drop => self.parse_drop(),
            Token::Alter => self.parse_alter(),
            Token::Add => self.parse_add(),
            Token::Update => self.parse_update(),
            Token::Delete => self.parse_delete(),
            Token::Find => self.parse_find(),
            Token::Allow => self.parse_allow(),
            Token::Deny => self.parse_deny(),
            Token::Optimize => self.parse_optimize(),
            Token::Analyze => self.parse_analyze(),
            _ => Err(ParseError::new(
                format!("Неизвестная команда: {}", tok.1),
                ErrorKind::UnknownCommand,
            )),
        }
    }

    // ================================================================
    // CREATE users { name: text, age: number }
    // ================================================================
    fn parse_create(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Create)?;

        // Проверка на CREATE CLUSTER
        if self.lexer.check(Token::Cluster) {
            return self.parse_create_cluster();
        }

        let name = self.lexer.expect_identifier()?;

        self.lexer.expect(Token::LBrace)?;

        let mut fields = Vec::new();
        if !self.lexer.check(Token::RBrace) {
            fields.push(self.parse_field_def()?);
            while self.lexer.check(Token::Comma) {
                self.lexer.advance();
                fields.push(self.parse_field_def()?);
            }
        }

        self.lexer.expect(Token::RBrace)?;

        if fields.is_empty() {
            return Err(ParseError::new(
                format!("Таблица '{}' должна иметь хотя бы одно поле", name),
                ErrorKind::MissingField,
            ));
        }

        // Проверка на дубликаты полей
        let mut seen = std::collections::HashSet::new();
        for field in &fields {
            if !seen.insert(field.name.clone()) {
                return Err(ParseError::new(
                    format!("Дубликат поля '{}' в таблице '{}'", field.name, name),
                    ErrorKind::DuplicateField,
                ));
            }
        }

        Ok(Statement::Create(CreateStatement { name, fields }))
    }

    fn parse_field_def(&mut self) -> ParseResult<FieldDef> {
        let name = self.lexer.expect_identifier()?;
        self.lexer.expect(Token::Colon)?;
        let field_type = self.parse_field_type()?;
        Ok(FieldDef { name, field_type })
    }

    fn parse_field_type(&mut self) -> ParseResult<FieldType> {
        let tok = self.lexer.peek().ok_or_else(|| {
            ParseError::new("Ожидался тип поля", ErrorKind::ExpectedToken)
        })?.clone();

        match tok.0 {
            Token::Text => { self.lexer.advance(); Ok(FieldType::Text) }
            Token::Number => { self.lexer.advance(); Ok(FieldType::Number) }
            Token::Bool => { self.lexer.advance(); Ok(FieldType::Bool) }
            Token::EmailType => { self.lexer.advance(); Ok(FieldType::Email) }
            Token::Date => { self.lexer.advance(); Ok(FieldType::Date) }
            Token::Datetime => { self.lexer.advance(); Ok(FieldType::Datetime) }
            Token::JsonType => { self.lexer.advance(); Ok(FieldType::Json) }
            Token::LBrace => {
                self.lexer.advance();
                let mut fields = Vec::new();
                if !self.lexer.check(Token::RBrace) {
                    fields.push(self.parse_field_def()?);
                    while self.lexer.check(Token::Comma) {
                        self.lexer.advance();
                        fields.push(self.parse_field_def()?);
                    }
                }
                self.lexer.expect(Token::RBrace)?;
                Ok(FieldType::Table(fields))
            }
            _ => Err(ParseError::new(
                format!("Неизвестный тип данных: {}", tok.1),
                ErrorKind::InvalidType,
            )),
        }
    }

    // ================================================================
    // DROP users
    // ================================================================
    fn parse_drop(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Drop)?;
        let name = self.lexer.expect_identifier()?;
        Ok(Statement::Drop(DropStatement { name }))
    }

    // ================================================================
    // ALTER users ADD age: number
    // ================================================================
    fn parse_alter(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Alter)?;
        let name = self.lexer.expect_identifier()?;

        let action = if self.lexer.check(Token::Add) {
            self.lexer.advance();
            let field = self.parse_field_def()?;
            AlterAction::AddField(field)
        } else {
            return Err(ParseError::new(
                "ALTER поддерживает только ADD поле: имя",
                ErrorKind::InvalidSyntax,
            ));
        };

        Ok(Statement::Alter(AlterStatement { name, action }))
    }

    // ================================================================
    // ADD users { name: "Alex", age: 25 }
    // ================================================================
    fn parse_add(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Add)?;
        let name = self.lexer.expect_identifier()?;
        self.lexer.expect(Token::LBrace)?;

        let mut values = Vec::new();
        if !self.lexer.check(Token::RBrace) {
            values.push(self.parse_kv_pair()?);
            while self.lexer.check(Token::Comma) {
                self.lexer.advance();
                values.push(self.parse_kv_pair()?);
            }
        }

        self.lexer.expect(Token::RBrace)?;

        if values.is_empty() {
            return Err(ParseError::new(
                format!("ADD требует хотя бы одно значение для '{}'", name),
                ErrorKind::MissingField,
            ));
        }

        Ok(Statement::Add(AddStatement { name, values }))
    }

    fn parse_kv_pair(&mut self) -> ParseResult<(String, Value)> {
        let name = self.lexer.expect_identifier()?;
        self.lexer.expect(Token::Colon)?;
        let value = self.parse_value()?;
        Ok((name, value))
    }

    fn parse_value(&mut self) -> ParseResult<Value> {
        let tok = self.lexer.peek().ok_or_else(|| {
            ParseError::new("Ожидалось значение", ErrorKind::ExpectedToken)
        })?.clone();

        match tok.0 {
            Token::StringLiteral(s) => {
                self.lexer.advance();
                let inner = s.trim_matches('"').to_string();
                Ok(Value::String(inner))
            }
            Token::SingleString(s) => {
                self.lexer.advance();
                let inner = s.trim_matches('\'').to_string();
                Ok(Value::String(inner))
            }
            Token::NumberLiteral(n) => {
                self.lexer.advance();
                let num: f64 = n.parse().map_err(|_| {
                    ParseError::new(
                        format!("Неверное число: {}", n),
                        ErrorKind::InvalidValue,
                    )
                })?;
                Ok(Value::Number(num))
            }
            Token::BoolLiteral(b) => {
                self.lexer.advance();
                match b.as_str() {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    _ => Err(ParseError::new(
                        format!("Неверное булево значение: {}", b),
                        ErrorKind::InvalidValue,
                    )),
                }
            }
            Token::Null => {
                self.lexer.advance();
                Ok(Value::Null)
            }
            Token::Identifier(id) => {
                // Разрешены только ключевые слова-значения
                match id.to_lowercase().as_str() {
                    "null" => { self.lexer.advance(); Ok(Value::Null) }
                    "true" => { self.lexer.advance(); Ok(Value::Bool(true)) }
                    "false" => { self.lexer.advance(); Ok(Value::Bool(false)) }
                    _ => Err(ParseError::new(
                        format!("Ожидалось значение, найдено: {}", id),
                        ErrorKind::InvalidValue,
                    )),
                }
            }
            _ => Err(ParseError::new(
                format!("Ожидалось значение, найдено: {}", tok.1),
                ErrorKind::InvalidValue,
            )),
        }
    }

    // ================================================================
    // UPDATE users SET name = "Bob" WHERE age > 20
    // ================================================================
    fn parse_update(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Update)?;
        let name = self.lexer.expect_identifier()?;
        self.lexer.expect(Token::Set)?;

        let mut sets = Vec::new();
        let (field, value) = self.parse_set_pair()?;
        sets.push((field, value));
        while self.lexer.check(Token::Comma) {
            self.lexer.advance();
            let (field, value) = self.parse_set_pair()?;
            sets.push((field, value));
        }

        let condition = if self.lexer.check(Token::Where) {
            self.lexer.advance();
            Some(self.parse_condition()?)
        } else {
            None
        };

        Ok(Statement::Update(UpdateStatement { name, sets, condition }))
    }

    fn parse_set_pair(&mut self) -> ParseResult<(String, Value)> {
        let field = self.lexer.expect_identifier()?;
        self.lexer.expect(Token::Eq)?;
        let value = self.parse_value()?;
        Ok((field, value))
    }

    // ================================================================
    // DELETE users WHERE age < 18
    // ================================================================
    fn parse_delete(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Delete)?;
        let name = self.lexer.expect_identifier()?;

        let condition = if self.lexer.check(Token::Where) {
            self.lexer.advance();
            Some(self.parse_condition()?)
        } else {
            None
        };

        Ok(Statement::Delete(DeleteStatement { name, condition }))
    }

    // ================================================================
    // FIND users WHERE age > 20 SHOW name, email SORT age DESC LIMIT 10
    // ================================================================
    fn parse_find(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Find)?;
        let name = self.lexer.expect_identifier()?;

        let mut fields = None;
        let mut condition = None;
        let mut sort = None;
        let mut limit = None;
        let mut offset = None;

        loop {
            if self.lexer.check(Token::Where) {
                self.lexer.advance();
                condition = Some(self.parse_condition()?);
            } else if self.lexer.check(Token::Show) {
                self.lexer.advance();
                fields = Some(self.parse_id_list()?);
            } else if self.lexer.check(Token::Sort) {
                self.lexer.advance();
                sort = Some(self.parse_sort()?);
            } else if self.lexer.check(Token::Limit) {
                self.lexer.advance();
                limit = Some(self.parse_number()?);
            } else if self.lexer.check(Token::Offset) {
                self.lexer.advance();
                offset = Some(self.parse_number()?);
            } else {
                break;
            }
        }

        Ok(Statement::Find(FindStatement {
            name,
            fields,
            condition,
            sort,
            limit,
            offset,
        }))
    }

    fn parse_id_list(&mut self) -> ParseResult<Vec<String>> {
        let mut ids = Vec::new();
        ids.push(self.lexer.expect_identifier()?);
        while self.lexer.check(Token::Comma) {
            self.lexer.advance();
            ids.push(self.lexer.expect_identifier()?);
        }
        Ok(ids)
    }

    fn parse_sort(&mut self) -> ParseResult<SortClause> {
        let field = self.lexer.expect_identifier()?;
        let direction = if self.lexer.check(Token::Asc) {
            self.lexer.advance();
            SortDirection::Asc
        } else if self.lexer.check(Token::Desc) {
            self.lexer.advance();
            SortDirection::Desc
        } else {
            SortDirection::Asc
        };
        Ok(SortClause { field, direction })
    }

    fn parse_number(&mut self) -> ParseResult<u64> {
        let tok = self.lexer.advance().ok_or_else(|| {
            ParseError::new("Ожидалось число", ErrorKind::ExpectedToken)
        })?.clone();
        match tok.0 {
            Token::NumberLiteral(n) => {
                n.parse::<u64>().map_err(|_| {
                    ParseError::new(
                        format!("Ожидалось целое положительное число, найдено: {}", n),
                        ErrorKind::InvalidValue,
                    )
                })
            }
            _ => Err(ParseError::new(
                format!("Ожидалось число, найдено: {}", tok.1),
                ErrorKind::ExpectedToken,
            )),
        }
    }

    // ================================================================
    // Условия (WHERE)
    // ================================================================
    fn parse_condition(&mut self) -> ParseResult<Condition> {
        let mut left = self.parse_primary_condition()?;

        while self.lexer.check_any(&[Token::And, Token::Or]) {
            let tok = self.lexer.advance().unwrap().clone();
            let right = self.parse_primary_condition()?;
            match tok.0 {
                Token::And => left = Condition::And(Box::new(left), Box::new(right)),
                Token::Or => left = Condition::Or(Box::new(left), Box::new(right)),
                _ => unreachable!(),
            }
        }

        Ok(left)
    }

    fn parse_primary_condition(&mut self) -> ParseResult<Condition> {
        // NOT
        if self.lexer.check(Token::Not) {
            self.lexer.advance();
            let inner = self.parse_primary_condition()?;
            return Ok(Condition::Not(Box::new(inner)));
        }

        // ( условие )
        if self.lexer.check(Token::LParen) {
            self.lexer.advance();
            let cond = self.parse_condition()?;
            self.lexer.expect(Token::RParen)?;
            return Ok(cond);
        }

        let field = self.lexer.expect_identifier()?;

        // NULL check
        if self.lexer.check(Token::Null) {
            self.lexer.advance();
            return Ok(Condition::NullCheck { field, is_null: true });
        }

        // LIKE
        if self.lexer.check(Token::Like) {
            self.lexer.advance();
            let pattern = match self.lexer.advance() {
                Some((Token::StringLiteral(s), _, _)) => s.trim_matches('"').to_string(),
                Some((_, v, _)) => return Err(ParseError::new(
                    format!("LIKE ожидает строку, найдено: {}", v),
                    ErrorKind::InvalidValue,
                )),
                None => return Err(ParseError::new(
                    "LIKE ожидает строку",
                    ErrorKind::ExpectedToken,
                )),
            };
            return Ok(Condition::Like { field, pattern });
        }

        // IN
        if self.lexer.check(Token::In) {
            self.lexer.advance();
            self.lexer.expect(Token::LParen)?;
            let mut values = Vec::new();
            values.push(self.parse_value()?);
            while self.lexer.check(Token::Comma) {
                self.lexer.advance();
                values.push(self.parse_value()?);
            }
            self.lexer.expect(Token::RParen)?;
            return Ok(Condition::In { field, values });
        }

        // BETWEEN
        if self.lexer.check(Token::Between) {
            self.lexer.advance();
            let low = self.parse_value()?;
            self.lexer.expect(Token::And)?;
            let high = self.parse_value()?;
            return Ok(Condition::Between { field, low, high });
        }

        // Boolean shorthand: field без оператора -> field = true
        if !self.is_comparison_op() {
            return Ok(Condition::Comparison {
                field,
                op: ComparisonOp::Eq,
                value: Value::Bool(true),
            });
        }

        // Comparison: field op value
        let op = self.parse_comparison_op()?;
        let value = self.parse_value()?;

        Ok(Condition::Comparison { field, op, value })
    }

    fn is_comparison_op(&self) -> bool {
        self.lexer.check_any(&[Token::Eq, Token::Neq, Token::Lt, Token::Gt, Token::Le, Token::Ge])
    }

    fn parse_comparison_op(&mut self) -> ParseResult<ComparisonOp> {
        let tok = self.lexer.advance().ok_or_else(|| {
            ParseError::new("Ожидался оператор сравнения", ErrorKind::ExpectedToken)
        })?.clone();

        match tok.0 {
            Token::Eq => Ok(ComparisonOp::Eq),
            Token::Neq => Ok(ComparisonOp::Neq),
            Token::Lt => Ok(ComparisonOp::Lt),
            Token::Gt => Ok(ComparisonOp::Gt),
            Token::Le => Ok(ComparisonOp::Le),
            Token::Ge => Ok(ComparisonOp::Ge),
            _ => Err(ParseError::new(
                format!("Ожидался оператор сравнения, найдено: {}", tok.1),
                ErrorKind::ExpectedToken,
            )),
        }
    }

    // ================================================================
    // ALLOW employee READ customers
    // ================================================================
    fn parse_allow(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Allow)?;
        let role = self.lexer.expect_identifier()?;

        let permission = if self.lexer.check(Token::Read) {
            self.lexer.advance();
            Permission::Read
        } else if self.lexer.check(Token::Write) {
            self.lexer.advance();
            Permission::Write
        } else {
            return Err(ParseError::new(
                "ALLOW требует READ или WRITE",
                ErrorKind::ExpectedToken,
            ));
        };

        let target = self.lexer.expect_identifier()?;
        Ok(Statement::Allow(AllowStatement { role, permission, target }))
    }

    // ================================================================
    // DENY private_data
    // ================================================================
    fn parse_deny(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Deny)?;
        let role = self.lexer.expect_identifier()?;
        let target = self.lexer.expect_identifier()?;
        Ok(Statement::Deny(DenyStatement { role, target }))
    }

    // ================================================================
    // OPTIMIZE DATABASE AUTO
    // ================================================================
    fn parse_optimize(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Optimize)?;

        let target = if self.lexer.check(Token::Database) {
            self.lexer.advance();
            OptimizeTarget::Database
        } else {
            let name = self.lexer.expect_identifier()?;
            OptimizeTarget::Table(name)
        };

        let mode = if self.lexer.check(Token::Auto) {
            self.lexer.advance();
            OptimizeMode::Auto
        } else if self.lexer.check(Token::Analyze) {
            self.lexer.advance();
            OptimizeMode::Analyze
        } else {
            OptimizeMode::Auto
        };

        Ok(Statement::Optimize(OptimizeStatement { target, mode }))
    }

    // ================================================================
    // ANALYZE sales EXPLAIN revenue decline
    // ================================================================
    fn parse_analyze(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Analyze)?;
        let target = self.lexer.expect_identifier()?;

        let analysis_type = if self.lexer.check(Token::Explain) {
            self.lexer.advance();
            let mut words = Vec::new();
            while self.lexer.position < self.lexer.tokens.len() {
                match self.lexer.advance() {
                    Some((_, val, _)) => words.push(val.clone()),
                    None => break,
                }
            }
            Some(words.join(" "))
        } else {
            None
        };

        Ok(Statement::Analyze(AnalyzeStatement { target, analysis_type }))
    }

    // ================================================================
    // CREATE CLUSTER NODE europe NODE asia
    // ================================================================
    fn parse_create_cluster(&mut self) -> ParseResult<Statement> {
        self.lexer.expect(Token::Cluster)?;
        let mut nodes = Vec::new();

        while self.lexer.check(Token::Node) {
            self.lexer.advance();
            let name = self.lexer.expect_identifier()?;
            nodes.push(name);
        }

        if nodes.is_empty() {
            return Err(ParseError::new(
                "CLUSTER должен содержать хотя бы один NODE",
                ErrorKind::MissingField,
            ));
        }

        Ok(Statement::CreateCluster(CreateClusterStatement { nodes }))
    }
}

// Вспомогательные методы для лексера
impl HyperQLLexer<'_> {
    /// Ожидать идентификатор, также принимает ключевые слова-типы как идентификаторы
    pub fn expect_identifier(&mut self) -> ParseResult<String> {
        match self.advance() {
            Some((Token::Identifier(name), _, _)) => Ok(name.clone()),
            Some((Token::Text, _, _)) => Ok("text".to_string()),
            Some((Token::Number, _, _)) => Ok("number".to_string()),
            Some((Token::Bool, _, _)) => Ok("bool".to_string()),
            Some((Token::EmailType, _, _)) => Ok("email".to_string()),
            Some((Token::Date, _, _)) => Ok("date".to_string()),
            Some((Token::Datetime, _, _)) => Ok("datetime".to_string()),
            Some((Token::JsonType, _, _)) => Ok("json".to_string()),
            Some((tok, val, pos)) => Err(ParseError::at(
                format!("Ожидался идентификатор, найдено: {} ({:?})", val, tok),
                ErrorKind::ExpectedToken,
                *pos,
            )),
            None => Err(ParseError::new(
                "Ожидался идентификатор, но запрос закончился",
                ErrorKind::ExpectedToken,
            )),
        }
    }
}

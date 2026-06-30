use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
    pub kind: ErrorKind,
    pub position: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ErrorKind {
    UnexpectedToken,
    ExpectedToken,
    UnknownCommand,
    InvalidSyntax,
    InvalidType,
    InvalidValue,
    DuplicateField,
    MissingField,
    SemanticError,
    IoError,
}

impl ParseError {
    pub fn new(message: impl Into<String>, kind: ErrorKind) -> Self {
        ParseError {
            message: message.into(),
            kind,
            position: None,
        }
    }

    pub fn at(message: impl Into<String>, kind: ErrorKind, pos: usize) -> Self {
        ParseError {
            message: message.into(),
            kind,
            position: Some(pos),
        }
    }

    pub fn unexpected(token: impl Into<String>) -> Self {
        ParseError {
            message: format!("Неожиданный токен: {}", token.into()),
            kind: ErrorKind::UnexpectedToken,
            position: None,
        }
    }

    pub fn expected(expected: impl Into<String>, found: impl Into<String>) -> Self {
        ParseError {
            message: format!("Ожидалось {}, найдено: {}", expected.into(), found.into()),
            kind: ErrorKind::ExpectedToken,
            position: None,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(pos) = self.position {
            write!(f, "[позиция {}] ", pos)?;
        }
        write!(f, "{}: {}", error_kind_name(&self.kind), self.message)
    }
}

fn error_kind_name(kind: &ErrorKind) -> &str {
    match kind {
        ErrorKind::UnexpectedToken => "Неожиданный токен",
        ErrorKind::ExpectedToken => "Ожидался токен",
        ErrorKind::UnknownCommand => "Неизвестная команда",
        ErrorKind::InvalidSyntax => "Синтаксическая ошибка",
        ErrorKind::InvalidType => "Неверный тип данных",
        ErrorKind::InvalidValue => "Неверное значение",
        ErrorKind::DuplicateField => "Дубликат поля",
        ErrorKind::MissingField => "Отсутствует поле",
        ErrorKind::SemanticError => "Семантическая ошибка",
        ErrorKind::IoError => "Ошибка ввода-вывода",
    }
}

pub type ParseResult<T> = Result<T, ParseError>;

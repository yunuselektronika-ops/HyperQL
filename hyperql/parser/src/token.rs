use logos::Logos;

#[derive(Logos, Debug, Clone, PartialEq)]
pub enum Token {
    // Ключевые слова
    #[token("FIND")]
    Find,
    #[token("CREATE")]
    Create,
    #[token("ADD")]
    Add,
    #[token("DROP")]
    Drop,
    #[token("ALTER")]
    Alter,
    #[token("UPDATE")]
    Update,
    #[token("DELETE")]
    Delete,
    #[token("SHOW")]
    Show,
    #[token("WHERE")]
    Where,
    #[token("SORT")]
    Sort,
    #[token("ASC")]
    Asc,
    #[token("DESC")]
    Desc,
    #[token("LIMIT")]
    Limit,
    #[token("OFFSET")]
    Offset,
    #[token("SET")]
    Set,
    #[token("AND")]
    And,
    #[token("OR")]
    Or,
    #[token("NOT")]
    Not,
    #[token("LIKE")]
    Like,
    #[token("IN")]
    In,
    #[token("BETWEEN")]
    Between,
    #[token("ALLOW")]
    Allow,
    #[token("DENY")]
    Deny,
    #[token("READ")]
    Read,
    #[token("WRITE")]
    Write,
    #[token("OPTIMIZE")]
    Optimize,
    #[token("DATABASE")]
    Database,
    #[token("AUTO")]
    Auto,
    #[token("ANALYZE")]
    Analyze,
    #[token("EXPLAIN")]
    Explain,
    #[token("CLUSTER")]
    Cluster,
    #[token("NODE")]
    Node,
    #[token("TABLE")]
    Table,
    #[token("NULL")]
    Null,

    // Типы данных
    #[token("text")]
    Text,
    #[token("number")]
    Number,
    #[token("bool")]
    Bool,
    #[token("email")]
    EmailType,
    #[token("date")]
    Date,
    #[token("datetime")]
    Datetime,
    #[token("json")]
    JsonType,

    // Операторы сравнения
    #[token("=")]
    Eq,
    #[token("!=")]
    Neq,
    #[token("<")]
    Lt,
    #[token(">")]
    Gt,
    #[token("<=")]
    Le,
    #[token(">=")]
    Ge,

    // Разделители
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token(",")]
    Comma,
    #[token(";")]
    Semicolon,
    #[token(":")]
    Colon,
    #[token("->")]
    Arrow,

    // Литералы
    #[regex(r#""[^"]*""#, |lex| lex.slice().to_string())]
    StringLiteral(String),
    #[regex(r#"'[^']*'"#, |lex| lex.slice().to_string())]
    SingleString(String),
    #[regex(r"[0-9]+(\.[0-9]+)?", |lex| lex.slice().to_string())]
    NumberLiteral(String),
    #[regex(r"true|false", |lex| lex.slice().to_string())]
    BoolLiteral(String),

    // Идентификаторы (имена таблиц, полей)
    #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    Identifier(String),

    // Комментарии
    #[regex(r"--[^\n]*", logos::skip)]
    Comment,

    // Пропуск пробелов и переносов строк
    #[regex(r"[ \t\n\r]+", logos::skip)]
    Whitespace,

    // Ошибки
    Error,
}

use logos::{Lexer, Logos};
use crate::token::Token;
use crate::error::{ParseError, ErrorKind, ParseResult};

pub struct HyperQLLexer<'a> {
    lexer: Lexer<'a, Token>,
    pub tokens: Vec<(Token, String, usize)>,
    pub position: usize,
}

impl<'a> HyperQLLexer<'a> {
    pub fn new(input: &'a str) -> Self {
        HyperQLLexer {
            lexer: Token::lexer(input),
            tokens: Vec::new(),
            position: 0,
        }
    }

    pub fn tokenize(&mut self) -> ParseResult<Vec<(Token, String, usize)>> {
        let mut tokens = Vec::new();

        loop {
            let kind = self.lexer.next();
            match kind {
                Some(Ok(token)) => {
                    let slice = self.lexer.slice().to_string();
                    let start = self.lexer.span().start;
                    tokens.push((token, slice, start));
                }
                Some(Err(())) => {
                    let span = self.lexer.span();
                    return Err(ParseError::at(
                        format!("Нераспознанный символ: '{}'", &self.lexer.slice()),
                        ErrorKind::InvalidSyntax,
                        span.start,
                    ));
                }
                None => break,
            }
        }

        self.tokens = tokens.clone();
        Ok(tokens)
    }

    pub fn peek(&self) -> Option<&(Token, String, usize)> {
        self.tokens.get(self.position)
    }

    pub fn advance(&mut self) -> Option<&(Token, String, usize)> {
        let tok = self.tokens.get(self.position)?;
        self.position += 1;
        Some(tok)
    }

    pub fn expect(&mut self, expected: Token) -> ParseResult<(Token, String, usize)> {
        match self.tokens.get(self.position) {
            Some((tok, val, pos)) if *tok == expected => {
                let result = (tok.clone(), val.clone(), *pos);
                self.position += 1;
                Ok(result)
            }
            Some((tok, _, pos)) => {
                Err(ParseError::at(
                    format!("Ожидалось {:?}, найдено {:?}", expected, tok),
                    ErrorKind::ExpectedToken,
                    *pos,
                ))
            }
            None => Err(ParseError::new(
                format!("Неожиданный конец запроса. Ожидалось {:?}", expected),
                ErrorKind::ExpectedToken,
            )),
        }
    }

    pub fn check(&self, token: Token) -> bool {
        matches!(self.tokens.get(self.position), Some((t, _, _)) if *t == token)
    }

    pub fn check_any(&self, tokens: &[Token]) -> bool {
        self.tokens.get(self.position).map_or(false, |(t, _, _)| tokens.contains(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_find() {
        let mut lexer = HyperQLLexer::new("FIND users WHERE age > 18 SHOW name");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens[0].0, Token::Find);
        assert_eq!(tokens[1].1, "users");
        assert_eq!(tokens[2].0, Token::Where);
    }

    #[test]
    fn test_tokenize_create() {
        let mut lexer = HyperQLLexer::new("CREATE users { name: text, age: number }");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens[0].0, Token::Create);
        assert_eq!(tokens[5].0, Token::Text);
        assert_eq!(tokens[9].0, Token::Number);
    }

    #[test]
    fn test_tokenize_add() {
        let mut lexer = HyperQLLexer::new(r#"ADD users { name: "Alex", age: 25 }"#);
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens[0].0, Token::Add);
    }
}

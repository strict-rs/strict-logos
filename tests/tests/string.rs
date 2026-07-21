use logos::Lexer;
use logos::Logos;

#[derive(Logos, Clone, Debug, PartialEq)]
#[logos(skip " ")]
pub enum Token {
  #[regex(r#""([^"\\]+|\\.)*""#, decode_string_literal)]
  String(String),
}

#[test]
fn decodes_supported_string_escapes_without_cloning() {
  let mut lexer = Token::lexer(r#""Hello, world!" "foo😀bar\nbaz \x3F\u{1234}""#);
  assert_eq!(lexer.next(), Some(Ok(Token::String("Hello, world!".to_string()))));
  assert_eq!(lexer.next(), Some(Ok(Token::String("foo😀bar\nbaz \x3F\u{1234}".to_string()))));
  assert_eq!(lexer.next(), None);
}

#[test]
fn cloned_lexers_advance_independently_through_decoded_strings() {
  let mut lexer = Token::lexer(r#""Hello, world!" "foo😀bar\nbaz \x3F\u{1234}""#);
  let mut lexer2 = lexer.clone();
  assert_eq!(lexer2.next(), Some(Ok(Token::String("Hello, world!".to_string()))));
  let mut lexer3 = lexer2.clone();
  let mut lexer4 = lexer3.clone();
  assert_eq!(lexer3.next(), Some(Ok(Token::String("foo😀bar\nbaz \x3F\u{1234}".to_string()))));
  assert_eq!(lexer4.next(), Some(Ok(Token::String("foo😀bar\nbaz \x3F\u{1234}".to_string()))));
  assert_eq!(lexer4.next(), None);
  let mut lexer5 = lexer.clone();
  assert_eq!(lexer5.next(), Some(Ok(Token::String("Hello, world!".to_string()))));
  assert_eq!(lexer5.next(), Some(Ok(Token::String("foo😀bar\nbaz \x3F\u{1234}".to_string()))));
  assert_eq!(lexer.next(), Some(Ok(Token::String("Hello, world!".to_string()))));
  assert_eq!(lexer5.next(), None);
  assert_eq!(lexer2.next(), Some(Ok(Token::String("foo😀bar\nbaz \x3F\u{1234}".to_string()))));
  assert_eq!(lexer2.next(), None);
  assert_eq!(lexer3.next(), None);
  assert_eq!(lexer.next(), Some(Ok(Token::String("foo😀bar\nbaz \x3F\u{1234}".to_string()))));
  assert_eq!(lexer.next(), None);
}

#[test]
fn invalid_escape_returns_default_error_and_recovers_at_next_token() {
  let mut lexer = Token::lexer(r#""bad\q" "ok""#);

  assert_eq!(lexer.next(), Some(Err(())));
  assert_eq!(lexer.slice(), r#""bad\q""#);
  assert_eq!(lexer.next(), Some(Ok(Token::String("ok".to_string()))));
  assert_eq!(lexer.slice(), r#""ok""#);
  assert_eq!(lexer.next(), None);
}

fn decode_string_literal(lexer: &mut Lexer<Token>) -> Option<String> {
  let mut string = String::new();
  let mut chars = lexer.slice()[1..lexer.slice().len() - 1].chars();
  while let Some(c) = chars.next() {
    match c {
      '\\' => {
        let c = chars.next()?;
        match c {
          '\n' => {}
          'n' => string.push('\n'),
          'r' => string.push('\r'),
          't' => string.push('\t'),
          '0' => string.push('\0'),
          '\'' | '"' | '\\' => string.push(c),
          'x' => {
            let mut hex = String::new();
            hex.push(chars.next()?);
            hex.push(chars.next()?);
            let code = u8::from_str_radix(&hex, 16).ok()?;
            if code > 0x7F {
              return None;
            }
            string.push(code as char);
          }
          'u' => {
            if chars.next() != Some('{') {
              return None;
            }
            let mut hex = String::new();
            for _ in 0..6 {
              let c = chars.next()?;
              if c == '}' {
                break;
              }
              hex.push(c);
            }
            let code = u32::from_str_radix(&hex, 16).ok()?;
            string.push(char::from_u32(code)?);
          }
          _ => return None,
        }
      }
      _ => string.push(c),
    }
  }
  Some(string)
}

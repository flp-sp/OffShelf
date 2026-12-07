//! Parser de VDF em texto (`loginusers.vdf`, `config.vdf`, `libraryfolders.vdf`).

use crate::error::{Error, Result};

use super::{Object, Value};

/// Lê um arquivo VDF texto.
///
/// O valor devolvido é sempre um [`Value::Object`] com as chaves do nível raiz
/// (normalmente uma única chave, como `"users"`).
pub fn parse(input: &str) -> Result<Value> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let object = parser.parse_root()?;
    Ok(Value::Object(object))
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn parse_root(&mut self) -> Result<Object> {
        let mut object = Object::new();
        loop {
            self.skip_trivia();
            if self.at_end() {
                return Ok(object);
            }
            if self.peek() == Some(b'}') {
                return Err(self.error("'}' inesperado no nível raiz"));
            }
            let key = self.read_key()?;
            let value = self.read_value_after_key()?;
            object.insert(key, value);
        }
    }

    fn read_value_after_key(&mut self) -> Result<Value> {
        self.skip_trivia();
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                let object = self.parse_nested()?;
                Ok(Value::Object(object))
            }
            Some(_) => {
                let raw = self.read_token()?;
                Ok(Value::String(raw))
            }
            None => Err(self.error("fim do arquivo inesperado, valor esperado")),
        }
    }

    fn parse_nested(&mut self) -> Result<Object> {
        let mut object = Object::new();
        loop {
            self.skip_trivia();
            match self.peek() {
                None => return Err(self.error("'}' esperado, fim do arquivo encontrado")),
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(object);
                }
                Some(_) => {
                    let key = self.read_key()?;
                    let value = self.read_value_after_key()?;
                    object.insert(key, value);
                }
            }
        }
    }

    fn read_key(&mut self) -> Result<String> {
        self.skip_trivia();
        match self.peek() {
            None => Err(self.error("chave esperada, fim do arquivo encontrado")),
            Some(b'{') | Some(b'}') => Err(self.error("chave esperada, encontrado delimitador")),
            Some(_) => self.read_token(),
        }
    }

    fn read_token(&mut self) -> Result<String> {
        match self.peek() {
            Some(b'"') => self.read_quoted(),
            Some(_) => self.read_bare(),
            None => Err(self.error("token esperado, fim do arquivo encontrado")),
        }
    }

    fn read_quoted(&mut self) -> Result<String> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(byte) = self.next() else {
                return Err(self.error("string não terminada"));
            };
            match byte {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(escaped) = self.next() else {
                        return Err(self.error("escape incompleto no fim do arquivo"));
                    };
                    match escaped {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        other => {
                            out.push('\\');
                            out.push(other as char);
                        }
                    }
                }
                other => self.push_utf8(&mut out, other)?,
            }
        }
    }

    fn read_bare(&mut self) -> Result<String> {
        let mut out = String::new();
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() || byte == b'{' || byte == b'}' {
                break;
            }
            self.pos += 1;
            self.push_utf8(&mut out, byte)?;
        }
        if out.is_empty() {
            return Err(self.error("token vazio"));
        }
        Ok(out)
    }

    /// Reconstrói UTF-8 corretamente a partir de bytes individuais.
    fn push_utf8(&mut self, out: &mut String, first: u8) -> Result<()> {
        if first < 0x80 {
            out.push(first as char);
            return Ok(());
        }
        let len = match first {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => return Err(self.error("UTF-8 inválido")),
        };
        let start = self.pos - 1;
        let end = start + len;
        let Some(slice) = self.bytes.get(start..end) else {
            return Err(self.error("UTF-8 truncado"));
        };
        let text = std::str::from_utf8(slice).map_err(|_| self.error("UTF-8 inválido"))?;
        out.push_str(text);
        self.pos = end;
        Ok(())
    }

    fn skip_trivia(&mut self) {
        loop {
            while let Some(byte) = self.peek() {
                if byte.is_ascii_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'/') && self.bytes.get(self.pos + 1) == Some(&b'/') {
                while let Some(byte) = self.next() {
                    if byte == b'\n' {
                        break;
                    }
                }
                continue;
            }
            return;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn error(&self, message: &str) -> Error {
        let (line, column) = self.line_column();
        Error::vdf(format!("{message} (linha {line}, coluna {column})"))
    }

    fn line_column(&self) -> (usize, usize) {
        let mut line = 1;
        let mut column = 1;
        for byte in &self.bytes[..self.pos.min(self.bytes.len())] {
            if *byte == b'\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        (line, column)
    }
}

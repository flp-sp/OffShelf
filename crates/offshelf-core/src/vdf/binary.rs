//! Parser de VDF binário (`shortcuts.vdf`).
//!
//! Formato: sequência de entradas com um byte de tipo, nome terminado em `\0` e,
//! dependendo do tipo, o valor. Objetos são delimitados por `0x00` (início) e `0x08` (fim).
//!
//! ```text
//! 00 "shortcuts" 00 | 00 "0" 00 | 01 "AppName" 00 "Jogo" 00 | 02 "appid" 00 <i32> ...
//! ```

use crate::error::{Error, Result};

use super::{Object, Value};

pub const TYPE_OBJECT: u8 = 0x00;
pub const TYPE_STRING: u8 = 0x01;
pub const TYPE_INT32: u8 = 0x02;
pub const TYPE_FLOAT32: u8 = 0x03;
pub const TYPE_POINTER: u8 = 0x04;
pub const TYPE_WIDESTRING: u8 = 0x05;
pub const TYPE_COLOR: u8 = 0x06;
pub const TYPE_UINT64: u8 = 0x07;
pub const TYPE_END: u8 = 0x08;

/// Lê um arquivo VDF binário.
pub fn parse(bytes: &[u8]) -> Result<Value> {
    let mut parser = Parser { bytes, pos: 0 };
    let mut root = Object::new();
    loop {
        if parser.at_end() {
            break;
        }
        let offset = parser.pos;
        match parser.read_type()? {
            // Byte de término no nível raiz: fim do arquivo.
            TYPE_END => break,
            TYPE_OBJECT => {
                let name = parser.read_cstring()?;
                let object = parser.read_object()?;
                root.insert(name, Value::Object(object));
            }
            other => {
                return Err(Error::vdf(format!(
                    "tipo 0x{other:02x} inesperado na raiz (offset {offset}); esperado 0x00 ou 0x08"
                )));
            }
        }
    }
    Ok(Value::Object(root))
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn read_object(&mut self) -> Result<Object> {
        let mut object = Object::new();
        loop {
            let offset = self.pos;
            let kind = self.read_type()?;
            if kind == TYPE_END {
                return Ok(object);
            }
            let key = self.read_cstring()?;
            let value = self.read_value(kind, offset)?;
            object.insert(key, value);
        }
    }

    fn read_value(&mut self, kind: u8, offset: usize) -> Result<Value> {
        match kind {
            TYPE_OBJECT => Ok(Value::Object(self.read_object()?)),
            TYPE_STRING => Ok(Value::String(self.read_cstring()?)),
            TYPE_WIDESTRING => Ok(Value::WideString(self.read_wide_cstring()?)),
            TYPE_INT32 => {
                let bytes = self.read_array::<4>()?;
                Ok(Value::Int(i32::from_le_bytes(bytes)))
            }
            TYPE_UINT64 => {
                let bytes = self.read_array::<8>()?;
                Ok(Value::Uint64(u64::from_le_bytes(bytes)))
            }
            TYPE_FLOAT32 => {
                let bytes = self.read_array::<4>()?;
                Ok(Value::Float(f32::from_le_bytes(bytes)))
            }
            TYPE_POINTER => {
                let bytes = self.read_array::<4>()?;
                Ok(Value::Pointer(u32::from_le_bytes(bytes)))
            }
            TYPE_COLOR => {
                let bytes = self.read_array::<4>()?;
                Ok(Value::Color(bytes))
            }
            other => Err(Error::vdf(format!(
                "tipo 0x{other:02x} não suportado (offset {offset})"
            ))),
        }
    }

    fn read_type(&mut self) -> Result<u8> {
        let offset = self.pos;
        let Some(byte) = self.next() else {
            return Err(Error::vdf(format!(
                "fim do arquivo inesperado ao ler o tipo (offset {offset})"
            )));
        };
        Ok(byte)
    }

    fn read_cstring(&mut self) -> Result<String> {
        let start = self.pos;
        let Some(end) = self.bytes[start..].iter().position(|byte| *byte == 0) else {
            return Err(Error::vdf(format!(
                "string sem terminador nulo (offset {start})"
            )));
        };
        let slice = &self.bytes[start..start + end];
        self.pos = start + end + 1;
        std::str::from_utf8(slice)
            .map(str::to_owned)
            .map_err(|_| Error::vdf(format!("string com UTF-8 inválido (offset {start})")))
    }

    fn read_wide_cstring(&mut self) -> Result<String> {
        let mut units = Vec::new();
        loop {
            let bytes = self.read_array::<2>()?;
            let unit = u16::from_le_bytes(bytes);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        Ok(String::from_utf16_lossy(&units))
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self.pos + N;
        let Some(slice) = self.bytes.get(self.pos..end) else {
            return Err(Error::vdf(format!(
                "fim do arquivo inesperado (offset {}, precisava de {N} bytes)",
                self.pos
            )));
        };
        self.pos = end;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        Some(byte)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.bytes.len()
    }
}

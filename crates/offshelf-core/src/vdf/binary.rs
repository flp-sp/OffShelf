//! Leitura e escrita de VDF binário (`shortcuts.vdf`).
//!
//! Formato: sequência de entradas com um byte de tipo, nome terminado em `\0` e,
//! dependendo do tipo, o valor. Objetos são delimitados por `0x00` (início) e `0x08` (fim).
//!
//! ```text
//! 00 "shortcuts" 00 | 00 "0" 00 | 01 "AppName" 00 "Jogo" 00 | 02 "appid" 00 <i32> ...
//! ```
//!
//! [`parse`] e [`to_bytes`] são inversos quando todos os tipos são conhecidos: o round-trip do
//! `shortcuts.vdf` real reproduz os bytes originais (testado com fixture).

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

/// Serializa uma árvore VDF para o formato binário.
///
/// Escreve primeiro os campos e termina o objeto com [`TYPE_END`]; no nível raiz, um único
/// `TYPE_END` fecha o arquivo (é o `0x08 0x08` observado no `shortcuts.vdf` real).
///
/// A ordem das chaves é a do [`Object`] (um `IndexMap`), então `parse` → `to_bytes` reproduz o
/// arquivo original byte a byte quando todos os tipos são conhecidos.
pub fn to_bytes(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    match value {
        Value::Object(root) => {
            for (key, value) in root {
                write_entry(&mut out, key, value);
            }
            out.push(TYPE_END);
        }
        other => write_entry(&mut out, "", other),
    }
    out
}

fn write_entry(out: &mut Vec<u8>, key: &str, value: &Value) {
    match value {
        Value::Object(object) => {
            out.push(TYPE_OBJECT);
            write_cstring(out, key);
            for (nested_key, nested_value) in object {
                write_entry(out, nested_key, nested_value);
            }
            out.push(TYPE_END);
        }
        Value::String(string) => {
            out.push(TYPE_STRING);
            write_cstring(out, key);
            write_cstring(out, string);
        }
        Value::WideString(string) => {
            out.push(TYPE_WIDESTRING);
            write_cstring(out, key);
            for unit in string.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        Value::Int(int) => {
            out.push(TYPE_INT32);
            write_cstring(out, key);
            out.extend_from_slice(&int.to_le_bytes());
        }
        Value::Int64(int) => {
            out.push(TYPE_UINT64);
            write_cstring(out, key);
            out.extend_from_slice(&int.to_le_bytes());
        }
        Value::Uint64(int) => {
            out.push(TYPE_UINT64);
            write_cstring(out, key);
            out.extend_from_slice(&int.to_le_bytes());
        }
        Value::Float(float) => {
            out.push(TYPE_FLOAT32);
            write_cstring(out, key);
            out.extend_from_slice(&float.to_le_bytes());
        }
        Value::Pointer(pointer) => {
            out.push(TYPE_POINTER);
            write_cstring(out, key);
            out.extend_from_slice(&pointer.to_le_bytes());
        }
        Value::Color(color) => {
            out.push(TYPE_COLOR);
            write_cstring(out, key);
            out.extend_from_slice(color);
        }
    }
}

fn write_cstring(out: &mut Vec<u8>, string: &str) {
    out.extend_from_slice(string.as_bytes());
    out.push(0);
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

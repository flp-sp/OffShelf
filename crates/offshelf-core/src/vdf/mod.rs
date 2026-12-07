//! VDF (KeyValues) — o formato de configuração da Valve.
//!
//! Existem duas serializações do mesmo modelo de dados:
//! - [`text`]: usada em `loginusers.vdf`, `config.vdf`, `libraryfolders.vdf`;
//! - [`binary`]: usada em `shortcuts.vdf` (com tipos por valor).
//!
//! Ambas convergem para [`Value`], que preserva a ordem das chaves (importante para
//! reescrever arquivos do Steam sem reordenar entradas existentes).

pub mod binary;
pub mod text;

use std::fmt;

use indexmap::IndexMap;

pub type Object = IndexMap<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Object(Object),
    String(String),
    Int(i32),
    Float(f32),
    Pointer(u32),
    WideString(String),
    Color([u8; 4]),
    Uint64(u64),
    /// Não é produzido pelo formato binário da Valve (não há tipo int64). Ao serializar, vira um
    /// `0x07` de 8 bytes e volta como [`Value::Uint64`].
    Int64(i64),
}

impl Value {
    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Value::Object(object) => Some(object),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(string) | Value::WideString(string) => Some(string),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i32> {
        match self {
            Value::Int(int) => Some(*int),
            Value::Int64(int) => i32::try_from(*int).ok(),
            _ => None,
        }
    }

    /// Nome do tipo como aparece no formato binário, usado no dump.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Object(_) => "object",
            Value::String(_) => "string",
            Value::Int(_) => "int32",
            Value::Float(_) => "float32",
            Value::Pointer(_) => "pointer",
            Value::WideString(_) => "widestring",
            Value::Color(_) => "color",
            Value::Uint64(_) => "uint64",
            Value::Int64(_) => "int64",
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Object(object) => {
                f.write_str("{\n")?;
                write_object(f, object, 1)?;
                write_indent(f, 0)?;
                f.write_str("}")
            }
            Value::String(string) | Value::WideString(string) => write_quoted(f, string),
            Value::Int(int) => write!(f, "{int}"),
            Value::Int64(int) => write!(f, "{int}"),
            Value::Uint64(int) => write!(f, "{int}"),
            Value::Float(float) => write!(f, "{float}"),
            Value::Pointer(pointer) => write!(f, "0x{pointer:08x}"),
            Value::Color([r, g, b, a]) => write!(f, "{r} {g} {b} {a}"),
        }
    }
}

/// Serializa uma árvore de volta para VDF **texto**, apenas para leitura humana.
pub fn to_text(value: &Value) -> String {
    match value {
        Value::Object(object) => {
            let mut out = String::new();
            let Ok(()) = write_object_to(&mut out, object, 0) else {
                unreachable!("escrita em String não falha")
            };
            out
        }
        other => other.to_string(),
    }
}

fn write_object(f: &mut fmt::Formatter<'_>, object: &Object, depth: usize) -> fmt::Result {
    for (key, value) in object {
        write_indent(f, depth)?;
        write_quoted(f, key)?;
        match value {
            Value::Object(nested) => {
                f.write_str("\n")?;
                write_indent(f, depth)?;
                f.write_str("{\n")?;
                write_object(f, nested, depth + 1)?;
                write_indent(f, depth)?;
                f.write_str("}\n")?;
            }
            other => {
                writeln!(f, "\t\t{other}")?;
            }
        }
    }
    Ok(())
}

fn write_object_to(out: &mut String, object: &Object, depth: usize) -> fmt::Result {
    use std::fmt::Write as _;

    for (key, value) in object {
        out.push_str(&"\t".repeat(depth));
        out.push_str(&quote(key));
        match value {
            Value::Object(nested) => {
                out.push('\n');
                out.push_str(&"\t".repeat(depth));
                out.push_str("{\n");
                write_object_to(out, nested, depth + 1)?;
                out.push_str(&"\t".repeat(depth));
                out.push_str("}\n");
            }
            other => {
                out.push_str("\t\t");
                let _ = writeln!(out, "{other}");
            }
        }
    }
    Ok(())
}

fn write_indent(f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
    for _ in 0..depth {
        f.write_str("\t")?;
    }
    Ok(())
}

fn write_quoted(f: &mut fmt::Formatter<'_>, string: &str) -> fmt::Result {
    f.write_str(&quote(string))
}

fn quote(string: &str) -> String {
    let mut out = String::with_capacity(string.len() + 2);
    out.push('"');
    for c in string.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

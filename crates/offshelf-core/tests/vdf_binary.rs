//! Testes do VDF binário com um arquivo sintético no mesmo formato do `shortcuts.vdf`.

use offshelf_core::vdf::{self, Value};

/// Monta um `shortcuts.vdf` mínimo com um atalho.
fn sample() -> Vec<u8> {
    let mut out = Vec::new();

    out.push(0x00);
    out.extend_from_slice(b"shortcuts\0");
    out.push(0x00);
    out.extend_from_slice(b"0\0");

    out.push(0x01);
    out.extend_from_slice(b"AppName\0");
    out.extend_from_slice(b"Jogo de Teste\0");

    out.push(0x01);
    out.extend_from_slice(b"Exe\0");
    out.extend_from_slice(b"\"/jogos/teste.sh\"\0");

    out.push(0x02);
    out.extend_from_slice(b"appid\0");
    out.extend_from_slice(&(-1196506412i32).to_le_bytes());

    out.push(0x02);
    out.extend_from_slice(b"LastPlayTime\0");
    out.extend_from_slice(&1_796_155_898i32.to_le_bytes());

    out.push(0x07);
    out.extend_from_slice(b"Contador64\0");
    out.extend_from_slice(&1_796_640_655u64.to_le_bytes());

    out.push(0x00);
    out.extend_from_slice(b"tags\0");
    out.push(0x08); // fim do objeto "tags"
    out.push(0x08); // fim do atalho
    out.push(0x08); // fim do objeto "shortcuts"
    out.push(0x08); // fim do arquivo (raiz)
    out
}

#[test]
fn le_atalho_completo() {
    let parsed = vdf::binary::parse(&sample()).expect("parse");
    let root = parsed.as_object().expect("raiz");
    let shortcuts = root
        .get("shortcuts")
        .and_then(Value::as_object)
        .expect("shortcuts");

    assert_eq!(shortcuts.len(), 1);
    let entry = shortcuts["0"].as_object().expect("entrada 0");
    assert_eq!(entry["AppName"].as_str(), Some("Jogo de Teste"));
    assert_eq!(entry["Exe"].as_str(), Some("\"/jogos/teste.sh\""));
    assert_eq!(entry["appid"].as_int(), Some(-1196506412));
    assert_eq!(entry["appid"].type_name(), "int32");
    assert_eq!(entry["LastPlayTime"].type_name(), "int32");
    assert_eq!(
        entry["Contador64"],
        Value::Uint64(1_796_640_655),
        "tipo 0x07 continua suportado mesmo não aparecendo em shortcuts.vdf"
    );
    assert!(entry["tags"].as_object().expect("tags object").is_empty());
}

#[test]
fn arquivo_vazio_vira_objeto_vazio() {
    let parsed = vdf::binary::parse(&[]).expect("parse");
    assert!(parsed.as_object().expect("raiz").is_empty());
}

#[test]
fn truncado_gera_erro_com_offset() {
    let mut bytes = sample();
    bytes.truncate(bytes.len() - 6);
    let erro = vdf::binary::parse(&bytes).unwrap_err().to_string();
    assert!(erro.contains("offset"), "mensagem inesperada: {erro}");
}

#[test]
fn tipo_desconhecido_gera_erro() {
    // objeto "a" contendo uma entrada com byte de tipo 0x0F
    let bytes = vec![0x00, b'a', 0x00, 0x0F, b'b', 0x00];
    let erro = vdf::binary::parse(&bytes).unwrap_err().to_string();
    assert!(erro.contains("0x0f"), "mensagem inesperada: {erro}");
}

#[test]
fn serializa_de_volta_para_os_mesmos_bytes() {
    let original = sample();
    let parsed = vdf::binary::parse(&original).expect("parse");
    assert_eq!(vdf::binary::to_bytes(&parsed), original);
}

#[test]
fn round_trip_cobre_todos_os_tipos_suportados() {
    let mut inner = offshelf_core::Object::new();
    inner.insert("string".into(), Value::String("texto".into()));
    inner.insert("int".into(), Value::Int(-42));
    inner.insert("uint".into(), Value::Uint64(9_000_000_000));
    inner.insert("float".into(), Value::Float(1.5));
    inner.insert("pointer".into(), Value::Pointer(0xdead_beef));
    inner.insert("color".into(), Value::Color([1, 2, 3, 255]));
    inner.insert("wide".into(), Value::WideString("ç".into()));
    let mut nested = offshelf_core::Object::new();
    nested.insert("vazio".into(), Value::Object(offshelf_core::Object::new()));
    inner.insert("objeto".into(), Value::Object(nested));

    // A raiz do formato binário só aceita objetos nomeados.
    let mut root = offshelf_core::Object::new();
    root.insert("tudo".into(), Value::Object(inner));
    let tree = Value::Object(root);

    let bytes = vdf::binary::to_bytes(&tree);
    assert_eq!(vdf::binary::parse(&bytes).expect("reparse"), tree);
}

#[test]
fn objeto_vazio_termina_com_um_unico_end() {
    assert_eq!(
        vdf::binary::to_bytes(&Value::Object(Default::default())),
        vec![0x08]
    );
}

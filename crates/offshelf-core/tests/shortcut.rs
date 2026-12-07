//! Testes do modelo `Shortcut` que não dependem de fixture.

use offshelf_core::{
    Object, Value,
    shortcut::{self, Shortcut},
    vdf,
};

#[test]
fn campos_desconhecidos_sao_preservados_no_fim() {
    let mut object = Object::new();
    object.insert("AppName".into(), Value::String("Jogo".into()));
    object.insert("Exe".into(), Value::String("\"/jogos/jogo.exe\"".into()));
    object.insert("CampoFuturo".into(), Value::String("valor".into()));
    object.insert("appid".into(), Value::Int(-1));

    let shortcut = Shortcut::from_object(&object).expect("modelo");

    assert_eq!(
        shortcut.extra.get("CampoFuturo").and_then(Value::as_str),
        Some("valor")
    );
    let rebuilt = shortcut.to_object();
    assert_eq!(
        rebuilt.get("CampoFuturo").and_then(Value::as_str),
        Some("valor")
    );
    // Campo conhecido fora da posição original é reordenado para a ordem canônica.
    let keys: Vec<&String> = rebuilt.keys().collect();
    assert_eq!(keys.first().map(|key| key.as_str()), Some("appid"));
    assert_eq!(keys.last().map(|key| key.as_str()), Some("CampoFuturo"));
}

#[test]
fn tags_fora_do_formato_esperado_nao_sao_perdidas() {
    let mut object = Object::new();
    object.insert("AppName".into(), Value::String("Jogo".into()));
    object.insert("Exe".into(), Value::String("\"/jogos/jogo.exe\"".into()));
    // Formato inesperado: Steam grava um objeto, não uma string.
    object.insert("tags".into(), Value::String("0,1".into()));

    let shortcut = Shortcut::from_object(&object).expect("modelo");
    assert!(shortcut.tags.is_empty());
    assert_eq!(
        shortcut.to_object().get("tags").and_then(Value::as_str),
        Some("0,1")
    );
}

#[test]
fn tags_validas_ficam_tipadas_e_na_ordem() {
    let mut tags = Object::new();
    tags.insert("0".into(), Value::String("Ação".into()));
    tags.insert("1".into(), Value::String("Indie".into()));

    let mut object = Object::new();
    object.insert("AppName".into(), Value::String("Jogo".into()));
    object.insert("Exe".into(), Value::String("\"/jogos/jogo.exe\"".into()));
    object.insert("tags".into(), Value::Object(tags));

    let shortcut = Shortcut::from_object(&object).expect("modelo");
    assert_eq!(shortcut.tags.keys().collect::<Vec<_>>(), vec!["0", "1"]);
    assert_eq!(shortcut.tags["1"], "Indie");
}

#[test]
fn entrada_sem_nome_e_sem_exe_e_rejeitada() {
    let mut object = Object::new();
    object.insert("appid".into(), Value::Int(123));

    let erro = Shortcut::from_object(&object).unwrap_err().to_string();
    assert!(erro.contains("AppName"), "mensagem: {erro}");
}

#[test]
fn parse_de_arquivo_vazio_devolve_lista_vazia() {
    assert!(shortcut::parse_shortcuts(&[]).expect("parse").is_empty());

    // Arquivo com a raiz mas sem atalhos.
    let bytes = vdf::binary::to_bytes(&Value::Object(Object::new()));
    assert!(shortcut::parse_shortcuts(&bytes).expect("parse").is_empty());
}

#[test]
fn new_rejeita_aspas_duplicadas_e_grava_como_o_steam() {
    let sem_aspas = Shortcut::new("Jogo", "/jogos/jogo.exe");
    let com_aspas = Shortcut::new("Jogo", "\"/jogos/jogo.exe\"");
    assert_eq!(sem_aspas.exe, "\"/jogos/jogo.exe\"");
    assert_eq!(com_aspas.exe, sem_aspas.exe);
    assert_eq!(sem_aspas.appid, 0, "appid só é gerado quando pedido");
}

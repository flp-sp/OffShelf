use offshelf_core::vdf::{self, Value};

const LOGINUSERS: &str = r#"
"users"
{
	"76561199289564628"
	{
		"AccountName"		"flp"
		"PersonaName"		"flp"
		"RememberPassword"		"1"
		"AutoLogin"		"1"
		"timestamp"		"1796640655"
	}
	"76561198000000000"
	{
		"AccountName"		"outra"
		"PersonaName"		"Outra Conta"
		"AutoLogin"		"0"
		"timestamp"		"1799999999"
	}
}
"#;

#[test]
fn le_arvore_de_usuarios() {
    let parsed = vdf::text::parse(LOGINUSERS).expect("parse");
    let root = parsed.as_object().expect("objeto raiz");
    let users = root
        .get("users")
        .and_then(Value::as_object)
        .expect("chave users");
    assert_eq!(users.len(), 2);
    assert_eq!(
        users["76561199289564628"]
            .as_object()
            .expect("conta")
            .get("PersonaName")
            .and_then(Value::as_str),
        Some("flp")
    );
}

#[test]
fn ignora_comentarios_e_espacos() {
    let input = "// comentario\n\"a\"\t\"b\" // fim\n\"c\" { \"d\" \"e\" }\n";
    let parsed = vdf::text::parse(input).expect("parse");
    let root = parsed.as_object().expect("objeto");
    assert_eq!(root["a"].as_str(), Some("b"));
    assert_eq!(
        root["c"]
            .as_object()
            .and_then(|object| object.get("d"))
            .and_then(Value::as_str),
        Some("e")
    );
}

#[test]
fn aceita_escape_em_string() {
    let input = r#""a"  "linha\ncom \"aspas\" e \\ barra""#;
    let parsed = vdf::text::parse(input).expect("parse");
    assert_eq!(
        parsed.as_object().unwrap()["a"].as_str(),
        Some("linha\ncom \"aspas\" e \\ barra")
    );
}

#[test]
fn erro_aponta_linha() {
    let erro = vdf::text::parse("\"a\" {\n\"b\" \"c\"\n").unwrap_err();
    let mensagem = erro.to_string();
    assert!(
        mensagem.contains("linha"),
        "mensagem inesperada: {mensagem}"
    );
}

#[test]
fn serializa_de_volta_para_texto() {
    let parsed = vdf::text::parse(LOGINUSERS).expect("parse");
    let texto = vdf::to_text(&parsed);
    let reparsed = vdf::text::parse(&texto).expect("reparse");
    assert_eq!(parsed, reparsed);
}

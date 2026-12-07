//! Testes do mapeamento de nomes de arquivo em `config/grid/`.

use std::path::PathBuf;

use offshelf_core::grid::GridEntry;

fn entry(name: &str) -> GridEntry {
    GridEntry {
        name: name.to_string(),
        path: PathBuf::from(name),
        bytes: 0,
        dimensions: None,
    }
}

#[test]
fn extrai_appid_e_sufixo() {
    let portrait = entry("3098460884p.png");
    assert_eq!(portrait.appid_in_name(), Some(3_098_460_884));
    assert_eq!(portrait.suffix_in_name(), Some("p"));

    let hero = entry("3098460884_hero.png");
    assert_eq!(hero.appid_in_name(), Some(3_098_460_884));
    assert_eq!(hero.suffix_in_name(), Some("_hero"));

    let logo = entry("3098460884_logo.png");
    assert_eq!(logo.suffix_in_name(), Some("_logo"));

    let plain = entry("3098460884.png");
    assert_eq!(plain.appid_in_name(), Some(3_098_460_884));
    assert_eq!(plain.suffix_in_name(), None);
}

#[test]
fn ignora_nomes_fora_do_padrao() {
    assert_eq!(entry("capa.png").appid_in_name(), None);
    assert_eq!(entry("capa.png").suffix_in_name(), Some("capa"));
}

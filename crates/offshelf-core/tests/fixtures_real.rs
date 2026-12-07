//! Testes contra fixtures reais (anonimizadas) de uma instalação do Steam.
//!
//! As fixtures ficam em `tests/fixtures/`; as regras de anonimização estão no README de lá.
//! O valor delas é justamente reproduzir o que o Steam grava — inclusive as aspas literais em
//! `Exe` e os tipos exatos de cada campo.

use std::fs;

use offshelf_core::{
    Value,
    grid::GridEntry,
    paths::SteamInstall,
    vdf::{self, Object},
};

const SHORTCUTS: &[u8] = include_bytes!("fixtures/shortcuts-2026-12-07.vdf");
const LOGINUSERS: &str = include_str!("fixtures/loginusers-2026-12-07.vdf");
const GRID: &str = include_str!("fixtures/grid-2026-12-07.json");

/// Atalho da fixture, na ordem em que o Steam gravou.
fn shortcuts() -> Vec<(String, Object)> {
    let parsed = vdf::binary::parse(SHORTCUTS).expect("fixture deve parsear");
    let root = parsed.as_object().expect("objeto raiz");
    let entries = root
        .get("shortcuts")
        .and_then(Value::as_object)
        .expect("chave shortcuts");

    entries
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                value.as_object().expect("atalho é objeto").clone(),
            )
        })
        .collect()
}

#[test]
fn fixture_tem_as_duas_entradas_reais() {
    let entries = shortcuts();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, "0");
    assert_eq!(entries[1].0, "1");
    assert_eq!(entries[0].1["AppName"].as_str(), Some("ReadyOrNot.exe"));
    assert_eq!(entries[1].1["AppName"].as_str(), Some("gta-vc.exe"));
}

#[test]
fn appids_nao_assinados_batem_com_os_observados() {
    // O appid do Steam não é reproduzível por hash (D5); a fixture só garante que o parser lê
    // exatamente o valor gravado e que a conversão para u32 (usada nos nomes da grid) é estável.
    let entries = shortcuts();
    assert_eq!(entries[0].1["appid"].as_int(), Some(-1_196_506_412));
    assert_eq!(
        entries[0].1["appid"].as_int().map(|v| v as u32),
        Some(3_098_460_884)
    );
    assert_eq!(entries[1].1["appid"].as_int(), Some(-357_265_904));
    assert_eq!(
        entries[1].1["appid"].as_int().map(|v| v as u32),
        Some(3_937_701_392)
    );
}

#[test]
fn tipos_dos_campos_reais_sao_preservados() {
    let entries = shortcuts();
    let entry = &entries[1].1;

    for key in [
        "AppName",
        "Exe",
        "StartDir",
        "icon",
        "ShortcutPath",
        "LaunchOptions",
        "DevkitGameID",
        "FlatpakAppID",
        "sortas",
    ] {
        assert_eq!(entry[key].type_name(), "string", "campo {key}");
    }
    for key in [
        "IsHidden",
        "AllowDesktopConfig",
        "AllowOverlay",
        "OpenVR",
        "Devkit",
        "DevkitOverrideAppID",
        "LastPlayTime",
    ] {
        assert_eq!(entry[key].type_name(), "int32", "campo {key}");
    }
    assert_eq!(entry["tags"].type_name(), "object");
    assert!(entry["tags"].as_object().expect("tags objeto").is_empty());
}

#[test]
fn exe_tem_aspas_literais_e_startdir_nao() {
    let entries = shortcuts();
    for (_, entry) in &entries {
        let exe = entry["Exe"].as_str().expect("Exe string");
        let start_dir = entry["StartDir"].as_str().expect("StartDir string");
        assert!(exe.starts_with('"') && exe.ends_with('"'), "Exe: {exe}");
        assert!(!start_dir.starts_with('"'), "StartDir: {start_dir}");
    }
}

#[test]
fn loginusers_real_resolve_steamid32_e_usuario_ativo() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("config")).unwrap();
    fs::write(temp.path().join("config/loginusers.vdf"), LOGINUSERS).unwrap();
    // 76561198000000001 - 76561197960265728 = 39734273
    fs::create_dir_all(temp.path().join("userdata/39734273/config/grid")).unwrap();

    let install = SteamInstall::from_root(temp.path()).unwrap();
    let user = install.active_user().unwrap();
    assert_eq!(user.steam_id, "76561198000000001");
    assert!(user.auto_login);
    assert!(
        install
            .shortcuts_path(&user)
            .ends_with("userdata/39734273/config/shortcuts.vdf")
    );
}

#[test]
fn grid_real_mapeia_nomes_e_sufixos() {
    // A fixture é JSON; o teste lê apenas os nomes para conferir as regras de parsing.
    let names: Vec<String> = GRID
        .lines()
        .filter_map(|line| line.split("\"name\": \"").nth(1))
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect();
    assert_eq!(names.len(), 4, "nomes: {names:?}");

    let entries: Vec<GridEntry> = names
        .iter()
        .map(|name| GridEntry {
            name: name.clone(),
            path: name.into(),
            bytes: 0,
            dimensions: None,
        })
        .collect();

    assert!(
        entries
            .iter()
            .all(|entry| entry.appid_in_name() == Some(3_937_701_392))
    );
    let suffixes: Vec<Option<&str>> = entries.iter().map(GridEntry::suffix_in_name).collect();
    assert_eq!(
        suffixes,
        vec![None, Some("p"), Some("_hero"), Some("_logo")]
    );
    assert!(!names.iter().any(|name| name.contains("_2x")));
    assert!(!names.iter().any(|name| name.contains("_icon")));
}

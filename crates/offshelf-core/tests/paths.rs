//! Testes de descoberta do Steam com instalações sintéticas.

use std::fs;

use offshelf_core::paths::SteamInstall;

const LOGINUSERS: &str = r#"
"users"
{
	"76561199289564628"
	{
		"AccountName"		"flp"
		"PersonaName"		"flp"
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

/// Cria um Steam falso. `accounts` são os nomes de diretório em `userdata/`.
fn fake_steam(root: &std::path::Path, loginusers: &str, accounts: &[&str]) {
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(root.join("config/loginusers.vdf"), loginusers).unwrap();
    for account in accounts {
        fs::create_dir_all(root.join("userdata").join(account).join("config/grid")).unwrap();
    }
}

#[test]
fn detecta_usuario_que_esta_logado_automaticamente() {
    let temp = tempfile::tempdir().unwrap();
    fake_steam(temp.path(), LOGINUSERS, &["1329298900", "10000000"]);

    let install = SteamInstall::from_root(temp.path()).unwrap();
    let users = install.read_login_users().unwrap();
    assert_eq!(users.len(), 2);

    let user = install.active_user().unwrap();
    // SteamID64 76561199289564628 == SteamID32 1329298900
    assert_eq!(user.steam_id, "76561199289564628");
    assert_eq!(user.persona_name, "flp");
    assert_eq!(
        user.directory
            .as_ref()
            .and_then(|dir| dir.file_name())
            .and_then(|name| name.to_str()),
        Some("1329298900")
    );
    assert!(
        install
            .shortcuts_path(&user)
            .ends_with("userdata/1329298900/config/shortcuts.vdf")
    );
    assert!(
        install
            .grid_dir(&user)
            .ends_with("userdata/1329298900/config/grid")
    );
}

#[test]
fn sem_autologin_usa_o_timestamp_mais_recente() {
    let loginusers = LOGINUSERS.replace("\"AutoLogin\"\t\t\"1\"", "\"AutoLogin\"\t\t\"0\"");
    let temp = tempfile::tempdir().unwrap();
    // 76561198000000000 == SteamID32 39734272
    fake_steam(temp.path(), &loginusers, &["1329298900", "39734272"]);

    let install = SteamInstall::from_root(temp.path()).unwrap();
    let user = install.active_user().unwrap();
    assert_eq!(user.steam_id, "76561198000000000");
}

#[test]
fn conta_sem_diretorio_em_userdata_e_ignorada() {
    let temp = tempfile::tempdir().unwrap();
    fake_steam(temp.path(), LOGINUSERS, &["39734272"]);

    let install = SteamInstall::from_root(temp.path()).unwrap();
    let user = install.active_user().unwrap();
    assert_eq!(user.steam_id, "76561198000000000");
}

#[test]
fn sem_loginusers_usa_userdata_mais_recente() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("config")).unwrap();
    fs::write(
        temp.path().join("config/loginusers.vdf"),
        "\"users\"\n{\n}\n",
    )
    .unwrap();
    fs::create_dir_all(temp.path().join("userdata/123456")).unwrap();

    let install = SteamInstall::from_root(temp.path()).unwrap();
    let user = install.active_user().unwrap();
    assert_eq!(user.steam_id, "123456");
}

#[test]
fn diretorio_invalido_gera_erro() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("config")).unwrap();
    let erro = SteamInstall::from_root(temp.path())
        .unwrap_err()
        .to_string();
    assert!(erro.contains("não encontrada"), "mensagem: {erro}");
}

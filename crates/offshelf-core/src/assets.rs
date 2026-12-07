//! Download e gravação das artes oficiais em `config/grid/`.
//!
//! O Steam procura quatro arquivos nomeados a partir do **appid do atalho** (não do jogo na
//! loja): `<appid>.jpg`, `<appid>p.jpg`, `<appid>_hero.jpg` e `<appid>_logo.png`. A origem é a
//! CDN da Steam, indexada pelo **appid da loja**. Os dois números podem ser diferentes.
//!
//! Nada aqui recorta, reescala ou converte: o arquivo é gravado como veio da CDN (D8). Cada arte
//! tem o próprio resultado; 404, falha de rede ou conteúdo inválido não abortam as outras nem a
//! criação do atalho.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{Error, Result, http::Transport};

const CDN_BASE: &str = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetKind {
    /// Capa larga (`<appid>.jpg`).
    Header,
    /// Portrait da biblioteca (`<appid>p.jpg`).
    Portrait,
    /// Fundo da página do jogo (`<appid>_hero.jpg`).
    Hero,
    /// Logo com transparência (`<appid>_logo.png`).
    Logo,
}

impl AssetKind {
    pub const ALL: [Self; 4] = [Self::Header, Self::Portrait, Self::Hero, Self::Logo];

    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Header => "capa larga",
            AssetKind::Portrait => "portrait",
            AssetKind::Hero => "hero",
            AssetKind::Logo => "logo",
        }
    }

    /// Nome do arquivo na CDN.
    pub fn cdn_file(self) -> &'static str {
        match self {
            AssetKind::Header => "header.jpg",
            AssetKind::Portrait => "library_600x900.jpg",
            AssetKind::Hero => "library_hero.jpg",
            AssetKind::Logo => "logo.png",
        }
    }

    /// Parte entre o appid e a extensão no arquivo local (`""`, `"p"`, `"_hero"`, `"_logo"`).
    pub fn suffix(self) -> &'static str {
        match self {
            AssetKind::Header => "",
            AssetKind::Portrait => "p",
            AssetKind::Hero => "_hero",
            AssetKind::Logo => "_logo",
        }
    }

    /// Extensão local, igual à do arquivo de origem. O logo usa PNG por causa do canal alfa.
    pub fn extension(self) -> &'static str {
        match self {
            AssetKind::Logo => "png",
            _ => "jpg",
        }
    }

    pub fn file_name(self, target_appid: u32) -> String {
        format!("{target_appid}{}.{}", self.suffix(), self.extension())
    }

    pub fn cdn_url(self, store_appid: u32) -> String {
        format!("{CDN_BASE}/{store_appid}/{}", self.cdn_file())
    }

    fn image_format(self) -> image::ImageFormat {
        match self {
            AssetKind::Logo => image::ImageFormat::Png,
            _ => image::ImageFormat::Jpeg,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetPlan {
    pub kind: AssetKind,
    /// URL na CDN, indexada pelo appid da loja.
    pub url: String,
    /// Nome final em `config/grid/`, indexado pelo appid do atalho.
    pub file_name: String,
}

impl AssetPlan {
    pub fn destination(&self, grid_dir: &Path) -> PathBuf {
        grid_dir.join(&self.file_name)
    }
}

/// Plano das quatro artes: `store_appid` busca na CDN, `target_appid` nomeia o arquivo local.
pub fn plans(store_appid: u32, target_appid: u32) -> Vec<AssetPlan> {
    AssetKind::ALL
        .into_iter()
        .map(|kind| AssetPlan {
            kind,
            url: kind.cdn_url(store_appid),
            file_name: kind.file_name(target_appid),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetStatus {
    Saved {
        bytes: u64,
    },
    /// Já existia um arquivo e a sobrescrita não foi autorizada.
    SkippedExisting,
    /// Não foi aplicada: 404, falha de rede, conteúdo inválido ou erro local de escrita.
    Unavailable {
        reason: String,
    },
}

impl AssetStatus {
    pub fn label(&self) -> &'static str {
        match self {
            AssetStatus::Saved { .. } => "gravada",
            AssetStatus::SkippedExisting => "mantida",
            AssetStatus::Unavailable { .. } => "indisponível",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetOutcome {
    pub kind: AssetKind,
    pub file_name: String,
    pub url: String,
    pub status: AssetStatus,
}

impl AssetOutcome {
    fn new(plan: &AssetPlan, status: AssetStatus) -> Self {
        Self {
            kind: plan.kind,
            file_name: plan.file_name.clone(),
            url: plan.url.clone(),
            status,
        }
    }
}

/// Baixa e grava cada arte. Sempre devolve um resultado por plano, na mesma ordem.
///
/// `overwrite == false` preserva qualquer arquivo existente **sem nem baixar**: o usuário pode ter
/// arte custom. `overwrite == true` substitui via `.tmp` + `rename`.
pub fn apply(
    grid_dir: &Path,
    plans: &[AssetPlan],
    transport: &dyn Transport,
    overwrite: bool,
) -> Vec<AssetOutcome> {
    if let Err(error) = fs::create_dir_all(grid_dir) {
        let reason = format!("não foi possível criar {}: {error}", grid_dir.display());
        return plans
            .iter()
            .map(|plan| {
                AssetOutcome::new(
                    plan,
                    AssetStatus::Unavailable {
                        reason: reason.clone(),
                    },
                )
            })
            .collect();
    }

    plans
        .iter()
        .map(|plan| apply_one(grid_dir, plan, transport, overwrite))
        .collect()
}

fn apply_one(
    grid_dir: &Path,
    plan: &AssetPlan,
    transport: &dyn Transport,
    overwrite: bool,
) -> AssetOutcome {
    let destination = plan.destination(grid_dir);
    if destination.exists() && !overwrite {
        return AssetOutcome::new(plan, AssetStatus::SkippedExisting);
    }

    let response = match transport.get(&plan.url) {
        Ok(response) => response,
        Err(error) => {
            return unavailable(plan, format!("falha no download: {error}"));
        }
    };

    if response.is_not_found() {
        return unavailable(plan, "não existe na CDN (HTTP 404)".to_owned());
    }
    if !response.is_success() {
        return unavailable(plan, format!("a CDN respondeu HTTP {}", response.status));
    }
    if let Err(error) = validate_image(&response.body, plan.kind, &destination) {
        return unavailable(plan, error.to_string());
    }

    match write_atomic(&destination, &response.body) {
        Ok(()) => AssetOutcome::new(
            plan,
            AssetStatus::Saved {
                bytes: response.body.len() as u64,
            },
        ),
        Err(error) => unavailable(plan, error.to_string()),
    }
}

fn unavailable(plan: &AssetPlan, reason: String) -> AssetOutcome {
    AssetOutcome::new(plan, AssetStatus::Unavailable { reason })
}

/// Confere formato e decodificação antes de tocar no destino.
///
/// Isso evita gravar uma página de erro com status 200 no lugar da arte. O formato precisa bater
/// com a extensão local (JPEG para capa/portrait/hero, PNG para logo).
fn validate_image(bytes: &[u8], kind: AssetKind, destination: &Path) -> Result<()> {
    if bytes.is_empty() {
        return Err(Error::invalid_image(destination, "arquivo vazio"));
    }

    let expected = kind.image_format();
    let guessed = image::guess_format(bytes).map_err(|error| {
        Error::invalid_image(destination, format!("formato não reconhecido: {error}"))
    })?;
    if guessed != expected {
        return Err(Error::invalid_image(
            destination,
            format!("esperava {expected:?}, veio {guessed:?}"),
        ));
    }

    let decoded = image::load_from_memory_with_format(bytes, expected).map_err(|error| {
        Error::invalid_image(
            destination,
            format!("não foi possível decodificar: {error}"),
        )
    })?;
    if decoded.width() == 0 || decoded.height() == 0 {
        return Err(Error::invalid_image(destination, "dimensões zeradas"));
    }
    Ok(())
}

fn write_atomic(destination: &Path, bytes: &[u8]) -> Result<()> {
    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arte".to_owned());
    let temporary = destination.with_file_name(format!("{file_name}.tmp"));

    let result = fs::write(&temporary, bytes).and_then(|()| fs::rename(&temporary, destination));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|source| Error::Write {
        path: destination.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex as StdMutex},
    };

    use super::*;
    use crate::http::Response;

    #[derive(Debug, Clone, Default)]
    struct FakeTransport {
        inner: Arc<StdMutex<FakeInner>>,
    }

    #[derive(Debug, Default)]
    struct FakeInner {
        replies: VecDeque<FakeReply>,
        urls: Vec<String>,
    }

    #[derive(Debug, Clone)]
    enum FakeReply {
        Response(Response),
        Network(String),
    }

    impl FakeTransport {
        fn new(replies: Vec<FakeReply>) -> Self {
            Self {
                inner: Arc::new(StdMutex::new(FakeInner {
                    replies: replies.into(),
                    urls: Vec::new(),
                })),
            }
        }

        fn calls(&self) -> usize {
            self.inner.lock().unwrap().urls.len()
        }
    }

    impl Transport for FakeTransport {
        fn get(&self, url: &str) -> Result<Response> {
            let mut inner = self.inner.lock().unwrap();
            inner.urls.push(url.to_owned());
            match inner.replies.pop_front() {
                Some(FakeReply::Response(response)) => Ok(response),
                Some(FakeReply::Network(message)) => Err(Error::api(url, message)),
                None => Err(Error::api(url, "fake sem resposta preparada")),
            }
        }
    }

    fn reply(status: u16, body: &[u8]) -> FakeReply {
        FakeReply::Response(Response {
            status,
            body: body.to_vec(),
            retry_after: None,
        })
    }

    fn jpeg() -> Vec<u8> {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            4,
            3,
            image::Rgb([20, 40, 60]),
        ));
        encode(image, image::ImageFormat::Jpeg)
    }

    fn png() -> Vec<u8> {
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            4,
            3,
            image::Rgba([20, 40, 60, 128]),
        ));
        encode(image, image::ImageFormat::Png)
    }

    fn encode(image: image::DynamicImage, format: image::ImageFormat) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        image.write_to(&mut cursor, format).unwrap();
        cursor.into_inner()
    }

    fn valid_replies() -> Vec<FakeReply> {
        let jpeg = jpeg();
        let png = png();
        vec![
            reply(200, &jpeg),
            reply(200, &jpeg),
            reply(200, &jpeg),
            reply(200, &png),
        ]
    }

    const STORE_APPID: u32 = 440;
    const TARGET_APPID: u32 = 3_937_701_392;

    fn planned() -> Vec<AssetPlan> {
        plans(STORE_APPID, TARGET_APPID)
    }

    #[test]
    fn nomes_e_urls_seguem_o_padrao_do_steam() {
        let list = planned();
        let names: Vec<&str> = list.iter().map(|plan| plan.file_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "3937701392.jpg",
                "3937701392p.jpg",
                "3937701392_hero.jpg",
                "3937701392_logo.png",
            ]
        );
        assert_eq!(
            list[0].url,
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/440/header.jpg"
        );
        assert!(list[3].url.ends_with("/440/logo.png"));
    }

    #[test]
    fn grava_as_artes_com_os_nomes_do_atalho() {
        let temp = tempfile::tempdir().unwrap();
        let fake = FakeTransport::new(valid_replies());

        let outcomes = apply(temp.path(), &planned(), &fake, false);

        assert_eq!(fake.calls(), 4);
        assert!(
            outcomes
                .iter()
                .all(|outcome| matches!(outcome.status, AssetStatus::Saved { .. }))
        );
        for plan in planned() {
            let path = temp.path().join(&plan.file_name);
            assert!(path.is_file(), "faltou {}", path.display());
            assert!(path.metadata().unwrap().len() > 0);
        }
        assert_eq!(
            image::image_dimensions(temp.path().join("3937701392p.jpg")).unwrap(),
            (4, 3)
        );
    }

    #[test]
    fn nao_sobrescreve_arte_existente_sem_permissao_nem_baixa() {
        let temp = tempfile::tempdir().unwrap();
        let existing = temp.path().join("3937701392.jpg");
        fs::write(&existing, b"arte custom").unwrap();
        let jpeg = jpeg();
        let png = png();
        let fake = FakeTransport::new(vec![reply(200, &jpeg), reply(200, &jpeg), reply(200, &png)]);

        let outcomes = apply(temp.path(), &planned(), &fake, false);

        assert_eq!(outcomes[0].status, AssetStatus::SkippedExisting);
        assert_eq!(fs::read(&existing).unwrap(), b"arte custom");
        assert_eq!(fake.calls(), 3, "a arte existente não precisa ser baixada");
        assert!(
            !fake
                .inner
                .lock()
                .unwrap()
                .urls
                .iter()
                .any(|url| url.ends_with("/header.jpg")),
            "não pode buscar a arte que vai preservar"
        );
        for outcome in &outcomes[1..] {
            assert!(matches!(outcome.status, AssetStatus::Saved { .. }));
        }
    }

    #[test]
    fn sobrescreve_com_permissao() {
        let temp = tempfile::tempdir().unwrap();
        let existing = temp.path().join("3937701392.jpg");
        fs::write(&existing, b"arte custom").unwrap();
        let fake = FakeTransport::new(valid_replies());

        let outcomes = apply(temp.path(), &planned(), &fake, true);

        assert!(matches!(outcomes[0].status, AssetStatus::Saved { .. }));
        assert_ne!(fs::read(&existing).unwrap(), b"arte custom");
    }

    #[test]
    fn quatro_centos_e_quatro_nao_aborta_as_outras() {
        let temp = tempfile::tempdir().unwrap();
        let fake = FakeTransport::new((0..4).map(|_| reply(404, b"")).collect());

        let outcomes = apply(temp.path(), &planned(), &fake, false);

        assert_eq!(outcomes.len(), 4);
        for outcome in &outcomes {
            match &outcome.status {
                AssetStatus::Unavailable { reason } => assert!(reason.contains("404"), "{reason}"),
                other => panic!("esperava indisponível, veio {other:?}"),
            }
        }
        assert_eq!(
            fs::read_dir(temp.path()).unwrap().count(),
            0,
            "404 não pode deixar arquivo nem .tmp"
        );
    }

    #[test]
    fn conteudo_que_nao_e_imagem_e_rejeitado() {
        let temp = tempfile::tempdir().unwrap();
        let fake = FakeTransport::new((0..4).map(|_| reply(200, b"<html>erro</html>")).collect());

        let outcomes = apply(temp.path(), &planned(), &fake, false);

        for outcome in &outcomes {
            match &outcome.status {
                AssetStatus::Unavailable { reason } => {
                    assert!(reason.contains("imagem inválida"), "{reason}");
                }
                other => panic!("esperava indisponível, veio {other:?}"),
            }
        }
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[test]
    fn formato_trocado_e_rejeitado() {
        let temp = tempfile::tempdir().unwrap();
        let png = png();
        let fake = FakeTransport::new((0..4).map(|_| reply(200, &png)).collect::<Vec<_>>());

        let outcomes = apply(temp.path(), &planned(), &fake, false);

        // O logo é PNG e passa; as três artes JPEG são rejeitadas por virem em PNG.
        assert!(matches!(outcomes[3].status, AssetStatus::Saved { .. }));
        for outcome in &outcomes[..3] {
            assert!(matches!(outcome.status, AssetStatus::Unavailable { .. }));
        }
    }

    #[test]
    fn falha_de_rede_vira_indisponivel() {
        let temp = tempfile::tempdir().unwrap();
        let fake = FakeTransport::new(
            (0..4)
                .map(|_| FakeReply::Network("timed out".into()))
                .collect(),
        );

        let outcomes = apply(temp.path(), &planned(), &fake, false);

        for outcome in &outcomes {
            match &outcome.status {
                AssetStatus::Unavailable { reason } => {
                    assert!(reason.contains("timed out"), "{reason}");
                }
                other => panic!("esperava indisponível, veio {other:?}"),
            }
        }
    }
}

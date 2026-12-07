//! Consultas à Steam Store API (`storesearch` e `appdetails`).
//!
//! Sem chave de API e sem CORS: as chamadas são feitas no Rust. O idioma e o país são fixos no v1
//! (`portuguese`/`BR`). O transporte é injetável para que os testes não dependam da rede.
//!
//! Regras:
//! - Respostas 429 são repetidas com backoff, respeitando `Retry-After` quando presente.
//! - O cache é por sessão (memória) e guarda buscas (inclusive vazias) e detalhes bem-sucedidos.
//! - Uma resposta inválida ou um appid sem dados vira [`crate::Error::Api`] com mensagem acionável.

use std::{collections::HashMap, sync::Mutex, time::Duration};

use serde::Deserialize;

use crate::{
    Error, Result,
    http::{Transport, UreqTransport},
};

const LANGUAGE: &str = "portuguese";
const COUNTRY: &str = "BR";
const MAX_ATTEMPTS: u32 = 3;
const BASE_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(8);

/// Item de `storesearch`. O campo JSON `type` é sempre `"app"` nesse endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SearchResult {
    pub id: u32,
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    /// Miniatura (`capsule_231x87.jpg`) pronta para a lista de resultados da UI.
    #[serde(default)]
    pub tiny_image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Genre {
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseDate {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub coming_soon: bool,
}

/// Dados de `appdetails` usados pelo OffShelf.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AppDetails {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub steam_appid: u32,
    #[serde(default)]
    pub short_description: String,
    #[serde(default)]
    pub developers: Vec<String>,
    #[serde(default)]
    pub publishers: Vec<String>,
    #[serde(default)]
    pub genres: Vec<Genre>,
    #[serde(default)]
    pub release_date: Option<ReleaseDate>,
    #[serde(default)]
    pub header_image: Option<String>,
    #[serde(default)]
    pub capsule_image: Option<String>,
}

impl AppDetails {
    /// O único tipo aceito sem aviso. `dlc`, `demo`, `soundtrack` etc. são permitidos com aviso.
    pub fn is_game(&self) -> bool {
        self.kind == "game"
    }
}

/// Cliente com cache de sessão e política de retry.
pub struct SteamApi {
    transport: Box<dyn Transport>,
    searches: Mutex<HashMap<String, Vec<SearchResult>>>,
    details: Mutex<HashMap<u32, AppDetails>>,
    max_attempts: u32,
    base_backoff: Duration,
    max_backoff: Duration,
    sleep: Box<dyn Fn(Duration) + Send + Sync>,
}

impl SteamApi {
    pub fn new() -> Self {
        Self::with_transport(Box::new(UreqTransport::new()))
    }

    pub fn with_transport(transport: Box<dyn Transport>) -> Self {
        Self {
            transport,
            searches: Mutex::new(HashMap::new()),
            details: Mutex::new(HashMap::new()),
            max_attempts: MAX_ATTEMPTS,
            base_backoff: BASE_BACKOFF,
            max_backoff: MAX_BACKOFF,
            sleep: Box::new(std::thread::sleep),
        }
    }

    /// Troca a função de espera. Existe para os testes rodarem sem dormir de verdade.
    pub fn with_sleep<F>(mut self, sleep: F) -> Self
    where
        F: Fn(Duration) + Send + Sync + 'static,
    {
        self.sleep = Box::new(sleep);
        self
    }

    /// Busca por nome. Devolve a lista na ordem da Steam (relevância).
    pub fn search(&self, term: &str) -> Result<Vec<SearchResult>> {
        let term = term.trim();
        if term.is_empty() {
            return Ok(Vec::new());
        }

        let key = term.to_lowercase();
        if let Some(cached) = lock(&self.searches).get(&key).cloned() {
            return Ok(cached);
        }

        let url = search_url(term);
        let body = self.get_body(&url)?;
        let response: SearchResponse = serde_json::from_slice(&body)
            .map_err(|error| Error::api(&url, format!("resposta inválida: {error}")))?;

        lock(&self.searches).insert(key, response.items.clone());
        Ok(response.items)
    }

    /// Detalhes de um appid. Um `success: false` (jogo fora da loja) é erro, não lista vazia.
    pub fn app_details(&self, appid: u32) -> Result<AppDetails> {
        if let Some(cached) = lock(&self.details).get(&appid).cloned() {
            return Ok(cached);
        }

        let url = details_url(appid);
        let body = self.get_body(&url)?;
        let entries: HashMap<String, DetailsEnvelope> = serde_json::from_slice(&body)
            .map_err(|error| Error::api(&url, format!("resposta inválida: {error}")))?;

        let envelope = entries
            .get(&appid.to_string())
            .ok_or_else(|| Error::api(&url, format!("resposta sem a entrada do appid {appid}")))?;
        if !envelope.success {
            return Err(Error::api(
                &url,
                format!("a loja não tem dados para o appid {appid}"),
            ));
        }
        let details = envelope
            .data
            .clone()
            .ok_or_else(|| Error::api(&url, "resposta de sucesso sem dados"))?;

        lock(&self.details).insert(appid, details.clone());
        Ok(details)
    }

    fn get_body(&self, url: &str) -> Result<Vec<u8>> {
        let response = self.get_with_retry(url)?;
        if response.is_success() {
            return Ok(response.body);
        }

        let message = if response.is_too_many_requests() {
            "a Steam limitou as requisições (HTTP 429); aguarde um pouco e tente de novo"
                .to_string()
        } else if response.is_not_found() {
            "recurso não encontrado na loja (HTTP 404)".to_string()
        } else {
            format!("a Steam respondeu HTTP {}", response.status)
        };
        Err(Error::api(url, message))
    }

    fn get_with_retry(&self, url: &str) -> Result<crate::http::Response> {
        let mut attempt = 0;

        loop {
            let response = self.transport.get(url)?;
            if !response.is_too_many_requests() || attempt + 1 >= self.max_attempts {
                return Ok(response);
            }

            let delay = response
                .retry_after
                .map(Duration::from_secs)
                .unwrap_or_else(|| self.base_backoff.saturating_mul(1u32 << attempt))
                .min(self.max_backoff);
            (self.sleep)(delay);
            attempt += 1;
        }
    }
}

impl Default for SteamApi {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    items: Vec<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct DetailsEnvelope {
    success: bool,
    #[serde(default)]
    data: Option<AppDetails>,
}

fn search_url(term: &str) -> String {
    format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l={LANGUAGE}&cc={COUNTRY}",
        urlencoding::encode(term)
    )
}

fn details_url(appid: u32) -> String {
    format!(
        "https://store.steampowered.com/api/appdetails?appids={appid}&l={LANGUAGE}&cc={COUNTRY}"
    )
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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

        fn urls(&self) -> Vec<String> {
            self.inner.lock().unwrap().urls.clone()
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

    fn json(status: u16, body: &str) -> FakeReply {
        FakeReply::Response(Response {
            status,
            body: body.as_bytes().to_vec(),
            retry_after: None,
        })
    }

    fn sleep_recorder() -> (
        impl Fn(Duration) + Send + Sync + 'static,
        Arc<StdMutex<Vec<Duration>>>,
    ) {
        let sleeps = Arc::new(StdMutex::new(Vec::new()));
        let recorder = sleeps.clone();
        (
            move |duration| recorder.lock().unwrap().push(duration),
            sleeps,
        )
    }

    const SEARCH_BODY: &str = r#"{"total":2,"items":[
        {"type":"app","name":"Portal 2","id":620,"tiny_image":"https://cdn/620.jpg"},
        {"type":"app","name":"Portal","id":400,"tiny_image":"https://cdn/400.jpg"}
    ]}"#;

    const DETAILS_BODY: &str = r#"{"440":{"success":true,"data":{
        "type":"game","name":"Team Fortress 2","steam_appid":440,
        "short_description":"Nove classes distintas.",
        "developers":["Valve"],"publishers":["Valve"],
        "genres":[{"id":"1","description":"Ação"}],
        "release_date":{"coming_soon":false,"date":"10 out. 2007"},
        "header_image":"https://cdn/header.jpg",
        "capsule_image":"https://cdn/capsule.jpg"
    }}}"#;

    #[test]
    fn busca_parseia_e_cacheia_por_sessao() {
        let fake = FakeTransport::new(vec![json(200, SEARCH_BODY)]);
        let api = SteamApi::with_transport(Box::new(fake.clone()));

        let first = api.search("portal").unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].id, 620);
        assert_eq!(first[0].name, "Portal 2");
        assert_eq!(first[0].kind, "app");
        assert_eq!(first[1].id, 400);

        // Caixa e espaços não geram nova requisição.
        let second = api.search("  PORTAL ").unwrap();
        assert_eq!(first, second);
        assert_eq!(fake.calls(), 1);
        assert!(fake.urls()[0].contains("term=portal"));
    }

    #[test]
    fn busca_codifica_o_termo_e_cacheia_resultado_vazio() {
        let fake = FakeTransport::new(vec![json(200, r#"{"total":0,"items":[]}"#)]);
        let api = SteamApi::with_transport(Box::new(fake.clone()));

        assert!(api.search("ação & cia").unwrap().is_empty());
        assert!(api.search("ação & cia").unwrap().is_empty());
        assert_eq!(fake.calls(), 1);

        let url = &fake.urls()[0];
        assert!(
            url.contains("term=a%C3%A7%C3%A3o%20%26%20cia"),
            "url: {url}"
        );
    }

    #[test]
    fn busca_vazia_nao_chama_a_rede() {
        let fake = FakeTransport::new(Vec::new());
        let api = SteamApi::with_transport(Box::new(fake.clone()));

        assert!(api.search("   ").unwrap().is_empty());
        assert_eq!(fake.calls(), 0);
    }

    #[test]
    fn detalhes_parseiam_e_cacheiam() {
        let fake = FakeTransport::new(vec![json(200, DETAILS_BODY)]);
        let api = SteamApi::with_transport(Box::new(fake.clone()));

        let details = api.app_details(440).unwrap();
        assert_eq!(details.name, "Team Fortress 2");
        assert!(details.is_game());
        assert_eq!(details.developers, vec!["Valve"]);
        assert_eq!(details.genres[0].description, "Ação");
        assert_eq!(details.release_date.as_ref().unwrap().date, "10 out. 2007");

        api.app_details(440).unwrap();
        assert_eq!(fake.calls(), 1);
        assert!(fake.urls()[0].contains("appids=440"));
    }

    #[test]
    fn appid_sem_dados_vira_erro_acionavel() {
        let fake = FakeTransport::new(vec![json(200, r#"{"999999999":{"success":false}}"#)]);
        let api = SteamApi::with_transport(Box::new(fake.clone()));

        let error = api.app_details(999_999_999).unwrap_err().to_string();
        assert!(error.contains("999999999"), "erro: {error}");
        assert!(error.contains("não tem dados"), "erro: {error}");
    }

    #[test]
    fn respeita_retry_after_e_repete_429() {
        let fake = FakeTransport::new(vec![
            FakeReply::Response(Response {
                status: 429,
                body: Vec::new(),
                retry_after: Some(2),
            }),
            json(200, SEARCH_BODY),
        ]);
        let (sleep, sleeps) = sleep_recorder();
        let api = SteamApi::with_transport(Box::new(fake.clone())).with_sleep(sleep);

        assert_eq!(api.search("portal").unwrap().len(), 2);
        assert_eq!(fake.calls(), 2);
        assert_eq!(*sleeps.lock().unwrap(), vec![Duration::from_secs(2)]);
    }

    #[test]
    fn backoff_exponencial_quando_nao_ha_retry_after() {
        let fake = FakeTransport::new(vec![
            json(429, ""),
            FakeReply::Response(Response {
                status: 429,
                body: Vec::new(),
                retry_after: Some(1),
            }),
            json(200, SEARCH_BODY),
        ]);
        let (sleep, sleeps) = sleep_recorder();
        let api = SteamApi::with_transport(Box::new(fake.clone())).with_sleep(sleep);

        api.search("portal").unwrap();
        assert_eq!(fake.calls(), 3);
        assert_eq!(
            *sleeps.lock().unwrap(),
            vec![Duration::from_secs(1), Duration::from_secs(1)],
            "primeira espera usa o backoff base; a segunda respeita Retry-After"
        );
    }

    #[test]
    fn desiste_depois_do_limite_de_tentativas() {
        let fake = FakeTransport::new(vec![json(429, ""), json(429, ""), json(429, "")]);
        let (sleep, _) = sleep_recorder();
        let api = SteamApi::with_transport(Box::new(fake.clone())).with_sleep(sleep);

        let error = api.search("portal").unwrap_err().to_string();
        assert_eq!(fake.calls(), 3);
        assert!(error.contains("429"), "erro: {error}");
        assert!(error.contains("aguarde"), "erro: {error}");
    }

    #[test]
    fn erro_de_rede_e_de_json_sao_acionaveis() {
        let fake = FakeTransport::new(vec![FakeReply::Network("timed out".into())]);
        let api = SteamApi::with_transport(Box::new(fake));
        let error = api.search("portal").unwrap_err().to_string();
        assert!(error.contains("timed out"), "erro: {error}");

        let fake = FakeTransport::new(vec![json(200, "não é json")]);
        let api = SteamApi::with_transport(Box::new(fake));
        let error = api.search("portal").unwrap_err().to_string();
        assert!(error.contains("resposta inválida"), "erro: {error}");
    }
}

//! Transporte HTTP mínimo usado pela loja e pela CDN.
//!
//! O `ureq` é bloqueante de propósito: o core não tem runtime assíncrono e as chamadas são poucas
//! e curtas. O [`Transport`] é um trait para que os testes injetem respostas prontas sem rede.
//!
//! Status HTTP **não** viram erro aqui: 404 é uma resposta válida ("arte inexistente") e 429
//! precisa chegar ao chamador para o backoff. Apenas falhas de transporte (DNS, TLS, timeout)
//! viram [`crate::Error::Api`].

use std::{io::Read as _, time::Duration};

use crate::{Error, Result};

/// Limite de segurança para não carregar uma resposta gigante em memória.
const MAX_BODY_BYTES: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    /// Valor inteiro do cabeçalho `Retry-After`, quando presente e em segundos.
    pub retry_after: Option<u64>,
}

impl Response {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn is_not_found(&self) -> bool {
        self.status == 404
    }

    pub fn is_too_many_requests(&self) -> bool {
        self.status == 429
    }
}

/// Uma requisição `GET` com o corpo e o status, sem interpretar o conteúdo.
pub trait Transport: Send + Sync {
    fn get(&self, url: &str) -> Result<Response>;
}

/// Implementação real usando `ureq` + rustls.
#[derive(Debug, Clone)]
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .user_agent(concat!("OffShelf/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(CONNECT_TIMEOUT)
            .timeout(TIMEOUT)
            .build();
        Self { agent }
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for UreqTransport {
    fn get(&self, url: &str) -> Result<Response> {
        match self.agent.get(url).call() {
            Ok(response) => read_response(url, response),
            // O ureq 2 devolve 4xx/5xx como `Status`, não como erro de transporte.
            Err(ureq::Error::Status(_, response)) => read_response(url, response),
            Err(ureq::Error::Transport(error)) => {
                Err(Error::api(url, format!("falha de rede: {error}")))
            }
        }
    }
}

fn read_response(url: &str, response: ureq::Response) -> Result<Response> {
    let status = response.status();
    let retry_after = response
        .header("Retry-After")
        .and_then(|value| value.trim().parse::<u64>().ok());

    let mut body = Vec::new();
    response
        .into_reader()
        .take(MAX_BODY_BYTES)
        .read_to_end(&mut body)
        .map_err(|error| Error::api(url, format!("falha ao ler a resposta: {error}")))?;

    Ok(Response {
        status,
        body,
        retry_after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifica_os_status_que_importam() {
        let response = |status| Response {
            status,
            body: Vec::new(),
            retry_after: None,
        };

        assert!(response(200).is_success());
        assert!(response(204).is_success());
        assert!(!response(404).is_success());
        assert!(response(404).is_not_found());
        assert!(response(429).is_too_many_requests());
        assert!(!response(429).is_not_found());
    }
}

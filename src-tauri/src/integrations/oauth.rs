use super::{
    invalid_response,
    secrets::{OAuthTokens, GOOGLE_SECRET},
    IntegrationsState,
};
use crate::{
    db::Database,
    error::{AppError, Result},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use reqwest::{RequestBuilder, Response, StatusCode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tauri_plugin_opener::OpenerExt;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    sync::{oneshot, Mutex, MutexGuard},
    time::timeout,
};
use url::Url;

#[cfg(test)]
mod tests;

pub struct Provider {
    pub tokens: &'static str,
    pub client: &'static str,
    pub redirect: &'static str,
    pub token_url: &'static str,
    pub auth_url: &'static str,
    pub scope: &'static str,
    pub google: bool,
}

fn cancelled() -> AppError {
    AppError::Validation("Conexão cancelada. Você pode tentar novamente nos ajustes.".into())
}

fn random<const N: usize>() -> Result<String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| cancelled())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn generate_pkce() -> Result<(String, String)> {
    let verifier = random::<48>()?;
    let digest = challenge(&verifier);
    Ok((verifier, digest))
}

impl Provider {
    pub fn authorization_url(&self, client_id: &str, state: &str, challenge: &str) -> Url {
        let mut url = Url::parse(self.auth_url).expect("URL OAuth fixa");
        url.query_pairs_mut().extend_pairs([
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", self.redirect),
            ("scope", self.scope),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("state", state),
        ]);
        if self.google {
            url.query_pairs_mut()
                .extend_pairs([("access_type", "offline"), ("prompt", "consent")]);
        }
        url
    }
}

fn parse_callback_request(
    raw_http: &str,
    expected_path: &str,
    expected_state: &str,
) -> Result<String> {
    let mut parts = raw_http
        .lines()
        .next()
        .ok_or_else(cancelled)?
        .split_ascii_whitespace();
    let (Some("GET"), Some(target), Some("HTTP/1.1" | "HTTP/1.0"), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(cancelled());
    };
    let (path, query) = target.split_once('?').ok_or_else(cancelled)?;
    if path != expected_path || query.contains('#') {
        return Err(cancelled());
    }
    let (mut code, mut state) = (None, None);
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "code" if code.is_none() => code = Some(value.into_owned()),
            "state" if state.is_none() => state = Some(value.into_owned()),
            "state" | "code" | "error" => return Err(cancelled()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) || expected_state.is_empty() {
        return Err(cancelled());
    }
    code.filter(|s| !s.trim().is_empty()).ok_or_else(cancelled)
}

async fn callback(listener: TcpListener, path: &str, state: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|_| cancelled())?;
        let mut line = String::new();
        // Alguns navegadores abrem uma conexão especulativa sem enviar o GET.
        let mut reader = BufReader::new((&mut stream).take(16384));
        let Ok(Ok(n)) = timeout(Duration::from_secs(3), reader.read_line(&mut line)).await else {
            continue;
        };
        if n == 0 {
            continue;
        }
        let result = if line.ends_with('\n') {
            parse_callback_request(&line, path, state)
        } else {
            Err(cancelled())
        };
        let (status, message) = if result.is_ok() {
            (
                "200 OK",
                "Conexão autorizada. Volte ao MyHub para acompanhar a sincronização.",
            )
        } else {
            ("400 Bad Request", "Conexão cancelada.")
        };
        let body = format!(
            r#"<!doctype html><html lang="pt-BR"><meta charset="utf-8"><title>MyHub</title>
            <style>body{{background:#0B0D10;color:#F3F5F8;font:18px system-ui;text-align:center;margin:20vh auto}}</style>
            <h1>MyHub</h1><p>{message}</p><p>Você já pode fechar esta aba.</p></html>"#
        );
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        return result;
    }
}

#[derive(Default)]
pub struct Flow {
    current: Mutex<Option<(&'static str, oneshot::Sender<()>)>>,
    port: Mutex<()>,
}

impl Flow {
    pub async fn cancel(&self, provider: &Provider) {
        let mut current = self.current.lock().await;
        if current
            .as_ref()
            .is_some_and(|(key, _)| *key == provider.tokens)
        {
            current.take();
        }
    }

    // Substituir o remetente acorda o fluxo anterior. A trava da porta só é
    // liberada depois que a tarefa anterior descarta o listener.
    async fn register(&self, provider: &Provider) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        *self.current.lock().await = Some((provider.tokens, sender));
        receiver
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
}

impl TokenResponse {
    fn into_tokens(self, previous: Option<String>) -> Result<OAuthTokens> {
        if self.access_token.is_empty() || self.expires_in <= 0 {
            return Err(AppError::Authorization);
        }
        Ok(OAuthTokens {
            access_token: self.access_token,
            refresh_token: self
                .refresh_token
                .filter(|t| !t.is_empty())
                .or(previous)
                .ok_or(AppError::Authorization)?,
            expires_at: Utc::now()
                .timestamp()
                .checked_add(self.expires_in)
                .ok_or(AppError::Authorization)?,
        })
    }
}

async fn exchange(request: RequestBuilder, previous: Option<String>) -> Result<OAuthTokens> {
    let response = request.send().await.map_err(|_| AppError::Offline)?;
    if !response.status().is_success() {
        return Err(AppError::Authorization);
    }
    response
        .json::<TokenResponse>()
        .await
        .map_err(|_| invalid_response())?
        .into_tokens(previous)
}

impl IntegrationsState {
    pub fn tokens(&self, p: &Provider) -> Result<Option<OAuthTokens>> {
        self.secrets
            .get(p.tokens)?
            .map(|raw| serde_json::from_str(&raw).map_err(|_| AppError::Keyring))
            .transpose()
    }

    pub fn save_tokens(&self, p: &Provider, tokens: &OAuthTokens) -> Result<()> {
        self.secrets.set(
            p.tokens,
            &serde_json::to_string(tokens).map_err(|_| AppError::Keyring)?,
        )
    }

    pub async fn authorize(
        &self,
        app: &tauri::AppHandle,
        p: &Provider,
        id: &str,
        secret: Option<&str>,
    ) -> Result<(OAuthTokens, MutexGuard<'_, ()>)> {
        let cancel = self.flow.register(p).await;
        let (verifier, digest) = generate_pkce()?;
        let state = random::<32>()?;
        let flow = async {
            let code = {
                let _port = self.flow.port.lock().await;
                let listener = TcpListener::bind("127.0.0.1:43821").await.map_err(|_| {
                    AppError::Validation("Não foi possível abrir a porta local 43821.".into())
                })?;
                let url = p.authorization_url(id, &state, &digest);
                app.opener()
                    .open_url(url.as_str(), None::<&str>)
                    .map_err(|_| {
                        AppError::Validation("Não foi possível abrir o navegador.".into())
                    })?;
                let redirect = Url::parse(p.redirect).map_err(|_| cancelled())?;
                callback(listener, redirect.path(), &state).await?
            };
            let mut form = vec![
                ("grant_type", "authorization_code"),
                ("client_id", id),
                ("redirect_uri", p.redirect),
                ("code", &code),
                ("code_verifier", &verifier),
            ];
            if let Some(value) = secret {
                form.push(("client_secret", value))
            }
            let tokens = exchange(self.http.post(p.token_url).form(&form), None).await?;
            // Uma desconexão também cancela a espera por uma sincronização anterior.
            // Depois de obter a trava, a gravação e a desconexão ficam serializadas.
            let provider = if p.google {
                &self.google
            } else {
                &self.spotify
            };
            Ok((tokens, provider.lock().await))
        };
        tokio::select! {
            biased;
            _ = cancel => Err(cancelled()),
            result = timeout(Duration::from_secs(180), flow) => result.map_err(|_|
                AppError::Validation("O tempo para conectar terminou. Tente novamente.".into())
            )?,
        }
    }

    // Chamado sob a trava do provedor para não perder um refresh token rotacionado.
    async fn access_token(&self, db: &Database, p: &Provider, force: bool) -> Result<String> {
        let old = self.tokens(p)?.ok_or(AppError::Authorization)?;
        if !force && old.expires_at > Utc::now().timestamp() + 60 {
            return Ok(old.access_token);
        }
        let id = db
            .setting_string(p.client)
            .await?
            .ok_or(AppError::Authorization)?;
        let secret = if p.google {
            self.secrets.get(GOOGLE_SECRET)?
        } else {
            None
        };
        let mut form = vec![
            ("grant_type", "refresh_token"),
            ("client_id", &id),
            ("refresh_token", &old.refresh_token),
        ];
        if let Some(value) = secret.as_deref() {
            form.push(("client_secret", value))
        }
        let request = self.http.post(p.token_url).form(&form);
        let tokens = exchange(request, Some(old.refresh_token)).await?;
        self.save_tokens(p, &tokens)?;
        Ok(tokens.access_token)
    }

    pub async fn send(
        &self,
        db: &Database,
        p: &Provider,
        request: RequestBuilder,
    ) -> Result<Response> {
        for force in [false, true] {
            let token = self.access_token(db, p, force).await?;
            let response = request
                .try_clone()
                .ok_or_else(invalid_response)?
                .bearer_auth(token)
                .send()
                .await
                .map_err(|_| AppError::Offline)?;
            if response.status() != StatusCode::UNAUTHORIZED {
                return Ok(response);
            }
        }
        Err(AppError::Authorization)
    }
}

pub fn check(response: Response) -> Result<Response> {
    if !response.status().is_success() {
        return Err(AppError::Validation(format!(
            "O serviço não pôde concluir a operação ({}).",
            response.status().as_u16()
        )));
    }
    Ok(response)
}

pub fn client_id(id: &str) -> Result<&str> {
    if id.trim().is_empty() {
        return Err(AppError::Validation("Informe o ID do cliente.".into()));
    }
    Ok(id.trim())
}

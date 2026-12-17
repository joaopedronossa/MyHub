use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Não foi possível acessar o Gerenciador de Credenciais do Windows.")]
    Keyring,
    #[error("Confira sua conexão e tente novamente. Os dados locais continuam disponíveis.")]
    Offline,
    #[error("Conecte a conta novamente nos ajustes.")]
    Authorization,
    #[error("{0} não encontrada.")]
    NotFound(&'static str),
    #[error("{0}")]
    Validation(String),
    #[error("Não foi possível acessar a captura rápida.")]
    Window(#[from] tauri::Error),
    #[error("A janela de captura rápida não está disponível.")]
    MissingWindow,
    #[error("Não foi possível acessar a pasta de dados.")]
    Io(#[from] std::io::Error),
    #[error("Não foi possível concluir a operação no banco local.")]
    Sql(#[from] libsql::Error),
    #[error("Os dados locais não contêm JSON válido.")]
    Json(#[from] serde_json::Error),
    #[error("O banco local usa uma versão de esquema incompatível.")]
    Schema,
    #[error("Use apenas preferências sem credenciais ou segredos.")]
    InvalidSetting,
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

pub type Result<T> = std::result::Result<T, AppError>;

use std::fmt;

#[derive(Debug)]
pub enum SimError {
    Io(std::io::Error),
    Csv(csv::Error),
    InvalidData(String),
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimError::Io(e) => write!(f, "ファイルの読み書きに失敗しました: {e}"),
            SimError::Csv(e) => write!(f, "CSV を読めません: {e}"),
            SimError::InvalidData(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for SimError {}

impl From<std::io::Error> for SimError {
    fn from(e: std::io::Error) -> Self {
        SimError::Io(e)
    }
}

impl From<csv::Error> for SimError {
    fn from(e: csv::Error) -> Self {
        SimError::Csv(e)
    }
}

pub type SimResult<T> = Result<T, SimError>;

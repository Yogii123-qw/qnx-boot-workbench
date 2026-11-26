use thiserror::Error;

#[derive(Debug, Error)]
pub enum QnxBootError {
    #[error("cannot read {0}: {1}")]
    Io(String, #[source] std::io::Error),
    #[error("cannot parse image: {0}")]
    Parse(String),
    #[error("unsafe path in image: {0}")]
    UnsafePath(String),
    #[error("extraction cap exceeded: {0}")]
    CapExceeded(String),
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, QnxBootError>;

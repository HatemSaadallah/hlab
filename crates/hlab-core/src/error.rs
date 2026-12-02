use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("card has no `---` frontmatter block")]
    MissingFrontmatter,
    #[error("invalid YAML: {0}")]
    YamlDe(#[from] serde_saphyr::Error),
    #[error("cannot write YAML: {0}")]
    YamlSer(#[from] serde_saphyr::SerializeError),
    #[error("invalid playbook TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid trace line {line}: {source}")]
    Trace {
        line: usize,
        source: serde_json::Error,
    },
    #[error("unknown playbook `{0}`")]
    UnknownPlaybook(String),
    #[error("no card with id `{0}`")]
    UnknownCard(String),
    #[error("configuration: {0}")]
    Config(String),
    #[error("checker {name} failed to run: {reason}")]
    Checker { name: String, reason: String },
    #[error("{path}: invalid JSON: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{cause}; cleaning up also failed, so these files may be left over: {leftovers:?}")]
    RollbackFailed {
        cause: Box<Error>,
        leftovers: Vec<PathBuf>,
    },
    #[error("{path}: {inner}")]
    InFile { path: PathBuf, inner: Box<Error> },
}

impl Error {
    /// For `map_err`: an I/O error about `path`.
    pub fn io(path: impl AsRef<std::path::Path>) -> impl FnOnce(std::io::Error) -> Error {
        let path = path.as_ref().to_path_buf();
        move |source| Error::Io { path, source }
    }

    /// Attach the file the error came from.
    pub fn in_file(self, path: &std::path::Path) -> Error {
        Error::InFile {
            path: path.to_path_buf(),
            inner: Box::new(self),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

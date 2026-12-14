//! Error types and patch primitives shared across the `storage/db` siblings:
//! [`DbError`], [`HostToolError`] and [`FieldPatch`].

use archimedes_codes_harness::seams::StoreError;

/// Errors surfaced by the persistence layer.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<DbError> for StoreError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::Sqlite(inner) => {
                StoreError::Io(std::io::Error::other(format!("sqlite error: {inner}")))
            }
            DbError::Io(e) => StoreError::Io(e),
            DbError::Json(e) => StoreError::Json(e),
        }
    }
}

/// The error a board/artifact HOST TOOL answers with (ADR 0102 / issue #183 D1).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HostToolError {
    /// The call named a card (or a Space, or a Stage) that is not there.
    #[error("{message}")]
    NotFound { message: String },
    /// The call was well-formed and still not admissible: a key outside the artifact
    /// grammar, a markdown over the size cap, a title that cleans to nothing, a slug
    /// no column answers to.
    #[error("{message}")]
    Invalid { message: String },
    /// The storage layer itself failed — including a board call still running at the
    /// deadline, and a blocking task that died mid-call.
    #[error("{message}")]
    Io { message: String },
}

impl From<DbError> for HostToolError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::Sqlite(inner) => HostToolError::Io {
                message: format!("sqlite error: {inner}"),
            },
            DbError::Io(e) => HostToolError::Io {
                message: e.to_string(),
            },
            DbError::Json(e) => HostToolError::Invalid {
                message: e.to_string(),
            },
        }
    }
}

/// One field of a patch: leave it, write this value, or clear it to NULL.
pub enum FieldPatch<'a> {
    /// Do not touch the column.
    Keep,
    /// Write this value.
    Set(&'a str),
    /// Write NULL.
    Clear,
}

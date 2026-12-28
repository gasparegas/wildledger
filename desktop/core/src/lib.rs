//! The engine behind every page: a port of the Python package `wildledger`.
mod account;
mod cards;
mod engine;
mod export;
mod formats;
mod library;
pub mod paths;
mod refs;

pub use account::{read_account, Account, Deck};
pub use cards::{clean, name_key, parse_cost, Card, CardDatabase, LANGS};
pub use engine::Engine;
pub use library::{load_collection, new_copies, real_copies, save_collection, Counts, Library};

#[derive(Debug)]
pub enum Error {
    Database(String),
    NotFound,
    BadRequest,
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Database(e) => write!(f, "card database: {e}"),
            Error::NotFound => write!(f, "not found"),
            Error::BadRequest => write!(f, "bad request"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Database(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

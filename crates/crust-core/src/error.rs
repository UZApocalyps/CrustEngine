//! Types d'erreur de la bibliothèque.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("accès refusé au processus {pid} : essayez de relancer CrustEngine en administrateur")]
    AccessDenied { pid: u32 },
    #[error("processus introuvable : {0}")]
    ProcessNotFound(String),
    #[error("plusieurs processus correspondent à « {name} » (PID : {pids}) ; précisez un PID")]
    AmbiguousProcess { name: String, pids: String },
    #[error("lecture mémoire échouée à l'adresse {address:#x} : {reason}")]
    ReadFailed { address: usize, reason: String },
    #[error("lecture partielle à l'adresse {address:#x} : {read} octets lus sur {expected}")]
    PartialRead {
        address: usize,
        read: usize,
        expected: usize,
    },
    #[error("écriture mémoire échouée à l'adresse {address:#x} : {reason}")]
    WriteFailed { address: usize, reason: String },
    #[error(
        "écriture partielle à l'adresse {address:#x} : {written} octets écrits sur {expected}"
    )]
    PartialWrite {
        address: usize,
        written: usize,
        expected: usize,
    },
    #[error("erreur Windows (code {code:#010x}) : {message}")]
    Windows { code: u32, message: String },
    #[error("valeur invalide : {0}")]
    InvalidValue(String),
    #[error("adresse invalide : {0}")]
    InvalidAddress(String),
    #[error("type inconnu : {0}")]
    UnknownType(String),
    #[error("scan annulé")]
    Cancelled,
    #[error("scan invalide : {0}")]
    InvalidScan(String),
    #[error("erreur de fichier : {0}")]
    Io(#[from] std::io::Error),
    #[error("fichier invalide : {0}")]
    InvalidFile(String),
    #[error("plateforme non supportée : seul Windows est géré")]
    Unsupported,
}

pub type Result<T> = std::result::Result<T, Error>;

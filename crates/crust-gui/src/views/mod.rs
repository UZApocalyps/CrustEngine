//! Les écrans de l'application (un fichier par écran ou panneau).

pub mod memory;
pub mod memory_rw;
pub mod modules;
pub mod pointers;
pub mod process_picker;
pub mod regions;
pub mod saved_addresses;
pub mod scanner;
pub mod shell;

use rune::El;

/// Ce qu'un outil affiche dans la zone principale : un en-tête et un contenu.
pub struct Screen {
    pub subtitle: String,
    /// Contrôles à droite de l'en-tête (filtre, rafraîchir…).
    pub actions: Vec<El>,
    pub body: El,
}

pub use shell::view;

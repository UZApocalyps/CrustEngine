//! Programme cible de test pour CrustEngine.
//!
//! Menu (une ligne par commande) : 1 = perdre 7 PV, 2 = gagner 250 or,
//! 3 = multiplier la vitesse, p = afficher valeurs et adresses, q = quitter.

use std::hint::black_box;
use std::io::{self, BufRead, Write};
use std::ptr::read_volatile;
use std::sync::atomic::{AtomicPtr, Ordering};

struct Player {
    vie: Box<i32>,
    vitesse: Box<f32>,
    or: Box<i64>,
    nom: String,
}

struct Game {
    player: Box<Player>,
}

/// Pointeur global vers la partie : il vit dans la section `.data` de `test-target.exe`, à un
/// décalage fixe du module. C'est le point de départ d'une chaîne de pointeurs stable
/// (`test-target.exe+X -> Game -> Player -> vie`), même quand le tas change à chaque lancement.
static GAME: AtomicPtr<Game> = AtomicPtr::new(std::ptr::null_mut());

fn print_values(game: &Game) {
    let p: &Player = &game.player;
    let game_addr = game as *const Game;
    let player_addr = p as *const Player;
    let vie_ptr: *const i32 = &*p.vie;
    let vit_ptr: *const f32 = &*p.vitesse;
    let or_ptr: *const i64 = &*p.or;
    let nom_ptr: *const String = &p.nom;
    // La lecture volatile garantit que la valeur est relue en mémoire.
    let (vie, vit, or) = unsafe {
        (
            read_volatile(vie_ptr),
            read_volatile(vit_ptr),
            read_volatile(or_ptr),
        )
    };
    println!("GAME   @ {:#x} (static)", &GAME as *const _ as usize);
    println!("Game   @ {:#x}", game_addr as usize);
    println!("Player @ {:#x}", player_addr as usize);
    println!("vie     (i32) = {} @ {:#x}", vie, vie_ptr as usize);
    println!("vitesse (f32) = {} @ {:#x}", vit, vit_ptr as usize);
    println!("or      (i64) = {} @ {:#x}", or, or_ptr as usize);
    println!("nom  (String) = {} @ {:#x}", p.nom, nom_ptr as usize);
}

fn main() {
    let mut game = black_box(Box::new(Game {
        player: Box::new(Player {
            vie: Box::new(100),
            vitesse: Box::new(1.5),
            or: Box::new(5000),
            nom: String::from("Hero"),
        }),
    }));
    GAME.store(&mut *game as *mut Game, Ordering::SeqCst);
    println!("PID = {}", std::process::id());
    print_values(&game);
    println!("Commandes : 1 = -7 PV, 2 = +250 or, 3 = vitesse x2, p = afficher, q = quitter");
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        match line.trim() {
            "1" => {
                let v = &mut *game.player.vie;
                *v = black_box(*v) - 7;
            }
            "2" => {
                let v = &mut *game.player.or;
                *v = black_box(*v) + 250;
            }
            "3" => {
                let v = &mut *game.player.vitesse;
                *v = black_box(*v) * 2.0;
            }
            "p" => {}
            "q" => break,
            "" => continue,
            autre => {
                println!("Commande inconnue : {autre}");
                continue;
            }
        }
        print_values(black_box(&game));
        let _ = io::stdout().flush();
    }
}

//! Lecture en direct d'une adresse, dans un thread de fond.
//!
//! Le thread lit la valeur environ 10 fois par seconde et publie le résultat dans des valeurs
//! « live » de Rune (`LiveText`, `Live<f32>`) : l'écran se met à jour sans reconstruire la vue
//! ni bloquer le thread d'interface.

use crate::target::Target;
use crust_core::process::read_value;
use crust_core::value::{Value, ValueType};
use rune::{Live, LiveText};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Période de rafraîchissement (≈ 10 Hz).
pub const PERIOD: Duration = Duration::from_millis(100);
/// Durée pendant laquelle le surlignage reste allumé avant de s'éteindre doucement.
pub const FLASH_HOLD: Duration = Duration::from_millis(140);

/// Les valeurs live affichées par la vue « Lire / écrire ».
#[derive(Clone)]
pub struct LiveSlots {
    /// La valeur formatée (« 100 », « 1.5 »…).
    pub value: LiveText,
    /// Les octets en hexadécimal (« 64 00 00 00 »).
    pub bytes: LiveText,
    /// État de la lecture (« Lecture en direct », « Lecture impossible… »).
    pub status: LiveText,
    /// Intensité du surlignage : 1 quand la valeur vient de changer, 0 au repos.
    pub flash: Live<f32>,
}

impl Default for LiveSlots {
    fn default() -> Self {
        LiveSlots {
            value: LiveText::new("—"),
            bytes: LiveText::new(""),
            status: LiveText::new(""),
            flash: Live::new(0.0),
        }
    }
}

/// Une lecture en cours ; l'arrêter (ou la détruire) termine le thread.
pub struct Watch {
    stop: Arc<AtomicBool>,
}

impl Watch {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Résultat d'une lecture, formaté pour l'écran.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub value: String,
    pub bytes: String,
}

/// Formate une valeur lue (texte + octets en hexadécimal, petit-boutiste comme en mémoire).
pub fn format_reading(v: &Value) -> Reading {
    let bytes = v
        .to_bytes()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    Reading {
        value: v.to_string(),
        bytes,
    }
}

/// Lit une fois et publie le résultat (utilisé par le thread et par les scènes).
/// Renvoie `true` si la valeur a changé par rapport à `last`.
pub fn read_once(
    target: &Target,
    address: usize,
    ty: ValueType,
    slots: &LiveSlots,
    last: &mut Option<Reading>,
) -> bool {
    match read_value(target.memory(), address, ty) {
        Ok(v) => {
            let r = format_reading(&v);
            let changed = last.as_ref().is_some_and(|old| old.value != r.value);
            if last.as_ref() != Some(&r) {
                slots.value.set(r.value.as_str());
                slots.bytes.set(r.bytes.as_str());
                slots.status.set("Lecture en direct · 10 fois par seconde");
                *last = Some(r);
            }
            if changed {
                slots.flash.pulse(1.0, 0.0, FLASH_HOLD);
            }
            changed
        }
        Err(e) => {
            if last.take().is_some() || slots.value.get().as_ref() != "—" {
                slots.value.set("—");
                slots.bytes.set("");
            }
            slots.status.set(format!("Lecture impossible : {e}"));
            false
        }
    }
}

/// Démarre la lecture en direct de `address` dans un thread de fond.
pub fn start(target: Target, address: usize, ty: ValueType, slots: LiveSlots) -> Option<Watch> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let spawned = std::thread::Builder::new()
        .name("crust-watch".into())
        .spawn(move || {
            let mut last = None;
            while !flag.load(Ordering::Relaxed) {
                read_once(&target, address, ty, &slots, &mut last);
                std::thread::sleep(PERIOD);
            }
        });
    spawned.ok().map(|_| Watch { stop })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::{DemoProcess, HEALTH_ADDR};
    use crust_core::process::write_value;

    #[test]
    fn formats_little_endian_bytes() {
        let r = format_reading(&Value::I32(100));
        assert_eq!(r.value, "100");
        assert_eq!(r.bytes, "64 00 00 00");
        assert_eq!(format_reading(&Value::F32(1.5)).value, "1.5");
    }

    #[test]
    fn read_once_detects_changes() {
        let target: Target = Arc::new(DemoProcess::test_target());
        let slots = LiveSlots::default();
        let mut last = None;
        assert!(!read_once(
            &target,
            HEALTH_ADDR,
            ValueType::I32,
            &slots,
            &mut last
        ));
        assert_eq!(slots.value.get().as_ref(), "100");
        assert!(!read_once(
            &target,
            HEALTH_ADDR,
            ValueType::I32,
            &slots,
            &mut last
        ));
        write_value(target.memory(), HEALTH_ADDR, &Value::I32(93)).unwrap();
        assert!(read_once(
            &target,
            HEALTH_ADDR,
            ValueType::I32,
            &slots,
            &mut last
        ));
        assert_eq!(slots.value.get().as_ref(), "93");
        // Adresse non mappée : message d'erreur, valeur effacée.
        assert!(!read_once(&target, 0x10, ValueType::I32, &slots, &mut last));
        assert_eq!(slots.value.get().as_ref(), "—");
        assert!(slots.status.get().starts_with("Lecture impossible"));
    }
}

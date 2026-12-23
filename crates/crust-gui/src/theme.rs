//! Couleurs, typographie, espacements et animations de CrustEngine.
//!
//! Les valeurs viennent de `assets/brand/palette.md`. Les composants `rune-kit` lisent un
//! [`Kit`] : on le dérive de la palette pour que boutons, champs et tableaux partagent les
//! mêmes couleurs que nos propres éléments.

use rune::{Color, Spring, TextStyle};
use rune_kit::{Kit, PaletteFocus, PaletteSeed};

/// Choix du thème par l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    /// Sombre par défaut (spécification, section 4).
    #[default]
    Dark,
    Light,
}

impl ThemeChoice {
    pub fn is_dark(self) -> bool {
        self == ThemeChoice::Dark
    }
}

/// Palette résolue pour un thème.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Fond de la fenêtre.
    pub page: Color,
    /// Panneaux (barre latérale, panneau du bas, barre d'état).
    pub surface: Color,
    /// Cartes, menus, champs.
    pub raised: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_deep: Color,
    /// Texte posé sur l'accent.
    pub on_accent: Color,
    /// Accent secondaire (cuivre) : touche rare.
    pub copper: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    /// Fond d'une ligne sélectionnée / élément actif.
    pub selection: Color,
    /// Adresses dans les tableaux : un cyan adouci, pour ne pas crier sur chaque ligne.
    pub address: Color,
}

impl Theme {
    pub fn new(choice: ThemeChoice) -> Theme {
        if choice.is_dark() {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    pub fn dark() -> Theme {
        let accent = Color::srgb(0x36f1cd);
        Theme {
            dark: true,
            page: Color::srgb(0x0b0b0d),
            surface: Color::srgb(0x141417),
            raised: Color::srgb(0x1c1c1f),
            border: Color::srgb(0x2a2a30),
            border_strong: Color::srgb(0x3c3c43),
            text: Color::srgb(0xf2f2f4),
            muted: Color::srgb(0x9a9aa5),
            faint: Color::srgb(0x5f5f69),
            accent,
            accent_deep: Color::srgb(0x0fb5a8),
            on_accent: Color::srgb(0x04120f),
            copper: Color::srgb(0xc8794a),
            success: Color::srgb(0x3ddc97),
            warning: Color::srgb(0xf5b84a),
            error: Color::srgb(0xff5d6c),
            selection: accent.alpha(0.18),
            address: accent.mix(Color::srgb(0xf2f2f4), 0.35),
        }
    }

    pub fn light() -> Theme {
        let accent = Color::srgb(0x0a8f85);
        Theme {
            dark: false,
            page: Color::srgb(0xf6f7f8),
            surface: Color::srgb(0xffffff),
            raised: Color::srgb(0xeceef0),
            border: Color::srgb(0xd8dbe0),
            border_strong: Color::srgb(0xb8bdc6),
            text: Color::srgb(0x16161a),
            muted: Color::srgb(0x5b5f6a),
            faint: Color::srgb(0x9a9ea8),
            accent,
            accent_deep: Color::srgb(0x077a72),
            on_accent: Color::srgb(0xffffff),
            copper: Color::srgb(0xa85f36),
            success: Color::srgb(0x14804a),
            warning: Color::srgb(0xa86400),
            error: Color::srgb(0xc8283a),
            selection: accent.alpha(0.14),
            address: Color::srgb(0x077a72),
        }
    }

    /// Le `Kit` de `rune-kit` aux couleurs de CrustEngine.
    pub fn kit(&self) -> Kit {
        let mut k = Kit::from_palette_focus(
            PaletteSeed {
                bg: self.surface,
                fg: self.text,
                accent: self.accent,
            },
            PaletteFocus::Accent,
        );
        let c = &mut k.c;
        c.page = self.page;
        c.bg_base = self.surface;
        c.surface_base = self.raised;
        c.surface_raised = self.raised;
        c.surface_raised_base = self.raised;
        c.surface_float = self.raised;
        c.layer_01 = self.raised;
        c.border_base = self.border;
        c.border_weak = self.border;
        c.border_muted = self.border;
        c.border_strong = self.border_strong;
        c.border_focus = self.accent;
        c.text_base = self.text;
        c.text_strong = self.text;
        c.text_muted = self.muted;
        c.text_weak = self.muted;
        c.text_faint = self.faint;
        c.text_accent = self.accent;
        c.icon_base = self.text;
        c.icon_muted = self.muted;
        c.icon_faint = self.faint;
        c.icon_accent = self.accent;
        c.bg_accent = self.accent;
        c.submit_highlight = self.accent;
        c.submit_hover = self.accent_deep;
        c.submit_fg = self.on_accent;
        c.submit_icon = self.on_accent;
        c.scrim = Color::srgb(0x000000).alpha(if self.dark { 0.6 } else { 0.32 });
        k.metrics.checkbox = Some(rune_kit::CheckboxColors {
            fill: self.accent,
            border: self.accent,
            mark: self.on_accent,
            unchecked_fill: None,
            unchecked_border: Some(self.border_strong),
            size: 16.0,
            radius: 4.5,
            border_width: 1.0,
        });
        // Les champs : un fin anneau (bord) plutôt qu'une ombre, sur un fond légèrement creusé.
        let ring = |color: Color| rune::Shadow {
            x: 0.0,
            y: 0.0,
            blur: 0.0,
            spread: 1.0,
            color,
            inset: false,
        };
        k.elevation = k
            .elevation
            .clone()
            .with_input(vec![ring(self.border_strong.mix(self.border, 0.5))]);
        let bm = |height, padding_x, icon| rune_kit::ButtonMetrics {
            height,
            padding_x,
            radius: radius::CONTROL,
            icon,
        };
        k.metrics.button = Some(rune_kit::BySize {
            mini: bm(22.0, 8.0, 12.0),
            small: bm(28.0, 10.0, 14.0),
            regular: bm(34.0, 14.0, 16.0),
            large: bm(40.0, 18.0, 16.0),
            extra_large: bm(44.0, 20.0, 18.0),
        });
        let ib = |size, icon| rune_kit::IconButtonMetrics {
            size,
            radius: radius::CONTROL,
            icon,
        };
        k.metrics.icon_button = Some(rune_kit::BySize {
            mini: ib(22.0, 12.0),
            small: ib(28.0, 14.0),
            regular: ib(34.0, 16.0),
            large: ib(40.0, 18.0),
            extra_large: ib(44.0, 20.0),
        });
        k.metrics.field = Some(rune_kit::FieldMetrics {
            height: 34.0,
            large_height: 40.0,
            padding_x: 10.0,
            radius: radius::CONTROL,
            focus_width: 1.5,
            focus_offset: 0.0,
        });
        k
    }

    /// Style des tableaux : lignes compactes, adresses en monospace à chiffres tabulaires.
    pub fn table_style(&self, k: &Kit) -> rune_kit::TableStyle {
        let mut st = rune_kit::TableStyle::from_kit(k);
        st.row_height = 30.0;
        st.header_height = 32.0;
        st.cell_pad = 12.0;
        st.font = type_::body();
        st.mono = type_::mono(13.0);
        st.header_font = type_::label();
        st.text = self.text;
        st.muted = self.muted;
        st.header_text = self.muted;
        st.rule = self.border;
        st.selected = self.selection;
        st.stripe = if self.dark {
            Color::srgb(0xffffff).alpha(0.022)
        } else {
            Color::srgb(0x000000).alpha(0.025)
        };
        st
    }
}

/// Polices : Inter (intégrée à Rune) pour l'interface, monospace pour tout ce qui est technique.
pub const FAMILIES: (&str, &str) = (
    "Inter",
    "JetBrains Mono, Consolas, Cascadia Mono, ui-monospace",
);

/// Échelle typographique (12 / 13 / 14 / 16 / 20 / 28).
pub mod type_ {
    use super::TextStyle;

    const TNUM: &str = "'tnum' 1";

    pub fn caption() -> TextStyle {
        TextStyle::new(12.0, 400.0).lh(16.0)
    }
    pub fn overline() -> TextStyle {
        TextStyle::new(11.0, 600.0).lh(14.0)
    }
    pub fn label() -> TextStyle {
        TextStyle::new(12.5, 500.0).lh(16.0)
    }
    pub fn body() -> TextStyle {
        TextStyle::new(13.0, 400.0).lh(18.0)
    }
    pub fn body_medium() -> TextStyle {
        TextStyle::new(13.0, 500.0).lh(18.0)
    }
    pub fn emphasis() -> TextStyle {
        TextStyle::new(14.0, 600.0).lh(20.0)
    }
    pub fn subtitle() -> TextStyle {
        TextStyle::new(16.0, 600.0).lh(22.0)
    }
    pub fn title() -> TextStyle {
        TextStyle::new(20.0, 650.0).lh(26.0)
    }
    /// Adresses, valeurs et octets : chasse fixe et chiffres tabulaires.
    pub fn mono(size: f32) -> TextStyle {
        TextStyle::new(size, 400.0)
            .mono()
            .lh(size + 6.0)
            .features(TNUM)
    }
    pub fn mono_medium(size: f32) -> TextStyle {
        TextStyle::new(size, 500.0)
            .mono()
            .lh(size + 6.0)
            .features(TNUM)
    }
    /// La grande valeur lue en direct.
    pub fn value_display() -> TextStyle {
        TextStyle::new(40.0, 500.0).mono().lh(48.0).features(TNUM)
    }
}

/// Espacements (grille de 4 points).
pub mod space {
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

/// Rayons d'angle (palette : 8 contrôles, 14 cartes, 24 grands panneaux).
pub mod radius {
    pub const CONTROL: f32 = 8.0;
    pub const CARD: f32 = 14.0;
}

/// Dimensions de la disposition générale.
pub mod layout {
    pub const SIDEBAR_W: f32 = 252.0;
    pub const HEADER_H: f32 = 64.0;
    pub const STATUS_H: f32 = 30.0;
    pub const BOTTOM_H: f32 = 176.0;
    pub const BOTTOM_MIN: f32 = 96.0;
    pub const BOTTOM_MAX: f32 = 420.0;
}

/// Animations : courtes et discrètes. Rune remplace automatiquement les déplacements par un
/// simple fondu quand le système demande de réduire les animations.
pub mod motion {
    use super::Spring;

    /// Changement d'état d'un contrôle (survol, sélection).
    pub fn quick() -> Spring {
        Spring::new(0.18, 0.0)
    }
    /// Apparition d'un panneau ou d'une ligne.
    pub fn panel() -> Spring {
        Spring::new(0.28, 0.05)
    }
    /// Retour au repos du surlignage d'une valeur qui change (clignotement doux).
    pub fn flash_out() -> Spring {
        Spring::new(0.9, 0.0)
    }
    /// Montée du surlignage.
    pub fn flash_in() -> Spring {
        Spring::new(0.08, 0.0)
    }
}

/// Teinte stable dérivée d'un nom (pour l'icône générée d'un processus).
pub fn hue_of(name: &str) -> f32 {
    let mut h: u32 = 2166136261;
    for b in name.to_ascii_lowercase().bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    (h % 360) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_is_stable_and_case_insensitive() {
        assert_eq!(hue_of("Game.exe"), hue_of("game.EXE"));
        assert!(hue_of("a") < 360.0);
    }

    #[test]
    fn dark_theme_by_default() {
        assert!(Theme::new(ThemeChoice::default()).dark);
        assert!(!Theme::new(ThemeChoice::Light).dark);
    }
}

//! Composants maison réutilisables.

pub mod editable_value;
pub mod hex_view;
pub mod icons;
pub mod logo;
pub mod results_table;

use crate::theme::{hue_of, type_, Theme};
use rune::{col, el, icon, oklch, row, text, Align, Color, El, Icon};

/// État vide soigné : pictogramme dans une pastille, titre, explication, action facultative.
pub fn empty_state(
    t: &Theme,
    key: &str,
    glyph: &'static Icon,
    title: &str,
    body: &str,
    action: Option<El>,
) -> El {
    let badge = row()
        .size(56.0, 56.0)
        .radius(18.0)
        .center()
        .fill(t.accent.alpha(if t.dark { 0.10 } else { 0.12 }))
        .border(1.0, t.accent.alpha(0.28))
        .child(icon(glyph, 24.0).color(t.accent));
    let mut c = col()
        .key(key.to_string())
        .items_center()
        .gap(6.0)
        .max_w(400.0)
        .child(badge)
        .child(el().h(10.0))
        .child(
            text(title.to_string())
                .font(type_::subtitle())
                .color(t.text)
                .align(Align::Center),
        )
        .child(
            text(body.to_string())
                .font(type_::body())
                .color(t.muted)
                .wrap()
                .align(Align::Center)
                .max_w(380.0),
        );
    if let Some(a) = action {
        c = c.child(el().h(12.0)).child(a);
    }
    col()
        .key(format!("{key}-wrap"))
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .padding(24.0)
        .child(c)
}

/// Icône générée d'un processus : initiale sur une pastille colorée stable.
pub fn process_avatar(name: &str, size: f32) -> El {
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let hue = hue_of(name);
    row()
        .size(size, size)
        .radius((size * 0.28).round())
        .center()
        .fill(oklch(0.58, 0.11, hue))
        .border(1.0, Color::srgb(0xffffff).alpha(0.14))
        .child(
            text(initial)
                .font(rune::TextStyle::new((size * 0.5).round(), 700.0))
                .color(Color::srgb(0xffffff)),
        )
}

/// Petite étiquette (pastille de texte) colorée.
pub fn tag(text_s: impl Into<String>, fg: Color, mono: bool) -> El {
    let font = if mono {
        type_::mono(12.0)
    } else {
        type_::overline()
    };
    row()
        .h(20.0)
        .px(8.0)
        .radius(6.0)
        .items_center()
        .fill(fg.alpha(0.13))
        .child(text(text_s.into()).font(font).color(fg))
}

/// Contournement d'un bogue du cache de peinture de Rune (rev `080b627`).
///
/// Le chemin rapide « clean span » de `keep_begin` (images sans reconstruction de la vue, par
/// exemple quand une valeur live change) s'arrête aux listes virtuelles en parcourant
/// `virtual_list_nodes` comme si elle était triée par emplacement. Elle est en fait dans l'ordre
/// de l'arbre : quand un écran est remplacé, son tableau reçoit un emplacement plus grand que
/// celui du tableau des adresses gardées, placé après lui dans l'arbre. Le tableau des adresses
/// gardées tombe alors dans un « clean span » et l'assertion de débogage
/// `clean span own mismatch` fait paniquer l'appli (en release : une liste virtuelle
/// pourrait garder une peinture périmée).
///
/// Un élément `screen_box` vide désactive ce chemin rapide (`any_screen_box`) : Rune repasse
/// alors par le parcours complet, toujours correct (quelques centaines de nœuds, coût
/// négligeable). Invisible, sans taille, hors mise en page et hors accessibilité ; à retirer
/// quand Rune triera ces arrêts.
pub fn paint_keep_guard() -> El {
    el().key("paint-keep-guard")
        .absolute(0.0, 0.0)
        .size(0.0, 0.0)
        .screen_box(true)
        .a11y_hidden()
}

/// Raccourci clavier affiché en touches (« Ctrl » « O »).
pub fn keycap(t: &Theme, label: &str) -> El {
    row()
        .h(20.0)
        .px(6.0)
        .radius(5.0)
        .items_center()
        .fill(t.raised)
        .border(1.0, t.border_strong)
        .child(
            text(label.to_string())
                .font(type_::mono_medium(11.0))
                .color(t.muted),
        )
}

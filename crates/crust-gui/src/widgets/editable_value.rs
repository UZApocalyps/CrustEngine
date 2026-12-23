//! « Valeur éditable » : une valeur lue en direct (surlignée brièvement quand elle change) et un
//! champ pour la modifier. Réutilisé par la vue « Lire / écrire » et, en phase 3, par la liste
//! des adresses gardées.

use crate::theme::{motion, radius, type_, Theme};
use crate::watch::LiveSlots;
use crate::widgets::icons;
use crust_core::value::ValueType;
use rune::{col, el, icon, row, text, El, TextEdit, Tx};
use rune_kit::{Button, ButtonVariant, Kit, TextInput};

/// La valeur actuelle, en grand, avec ses octets et l'état de la lecture.
pub fn live_value(t: &Theme, slots: &LiveSlots, ty: ValueType, address: &str) -> El {
    // Le surlignage : un fond accent dont l'opacité suit `flash` (monte vite, redescend
    // doucement). Rune remplace l'animation par un simple fondu si « réduire les animations ».
    let glow = el()
        .key("value-flash")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(radius::CARD)
        .fill(t.accent.alpha(if t.dark { 0.16 } else { 0.14 }))
        .border(1.0, t.accent.alpha(0.55))
        .live_opacity(
            slots
                .flash
                .smooth(motion::flash_in())
                .rest(motion::flash_out()),
        );

    let head = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(
            text("Valeur actuelle")
                .font(type_::overline())
                .color(t.muted),
        )
        .child(el().grow(1.0))
        .child(crate::widgets::tag(ty.name(), t.accent, true))
        .child(
            text(address.to_string())
                .font(type_::mono(12.0))
                .color(t.muted),
        );

    let value = text("—")
        .key("live-value")
        .w_full()
        .h(52.0)
        .font(type_::value_display())
        .color(t.text)
        .live_text(&slots.value);

    let bytes = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text("Octets").font(type_::caption()).color(t.faint))
        .child(
            text("")
                .key("live-bytes")
                .grow(1.0)
                .h(18.0)
                .font(type_::mono(12.5))
                .color(t.muted)
                .live_text(&slots.bytes),
        );

    let status = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(icon(&icons::PULSE, 14.0).color(t.accent))
        .child(
            text("")
                .key("live-status")
                .grow(1.0)
                .h(16.0)
                .truncate()
                .font(type_::caption())
                .color(t.muted)
                .live_text(&slots.status),
        );

    col()
        .key("live-card")
        .w_full()
        .padding(20.0)
        .gap(10.0)
        .radius(radius::CARD)
        .fill(t.raised)
        .border(1.0, t.border)
        .child(glow)
        .child(head)
        .child(value)
        .child(bytes)
        .child(el().w_full().h(1.0).fill(t.border))
        .child(status)
}

/// Champ « Nouvelle valeur » + bouton « Écrire ».
#[allow(clippy::too_many_arguments)]
pub fn write_row<S: 'static>(
    t: &Theme,
    k: &Kit,
    edit: &TextEdit,
    ty: ValueType,
    error: Option<&str>,
    enabled: bool,
    lens: fn(&mut S) -> &mut TextEdit,
    on_write: fn(&mut S, &mut Tx),
) -> El {
    let hint = if ty.is_float() {
        "Nouvelle valeur (ex. 2.5)"
    } else {
        "Nouvelle valeur (décimal ou 0x…)"
    };
    let input = TextInput::new(edit)
        .label("Nouvelle valeur")
        .placeholder(hint)
        .width(None)
        .text_style(type_::mono(13.5))
        .leading_icon(&icons::PEN)
        .invalid(error.is_some())
        .disabled(!enabled)
        .on_edit(lens)
        .on_submit(on_write)
        .build(k)
        .key("new-value")
        .grow(1.0);
    let button = Button::new("Écrire")
        .variant(ButtonVariant::Submit)
        .disabled(!enabled)
        .on_press(on_write)
        .build(k)
        .key("write-button");
    let mut c = col()
        .w_full()
        .gap(6.0)
        .child(
            text("Modifier la valeur")
                .font(type_::label())
                .color(t.text),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(input)
                .child(button),
        );
    c = c.child(match error {
        Some(e) => text(e.to_string())
            .font(type_::caption())
            .color(t.error)
            .wrap(),
        None => text("Entrée pour écrire. La valeur est convertie selon le type choisi.")
            .font(type_::caption())
            .color(t.faint),
    });
    c
}

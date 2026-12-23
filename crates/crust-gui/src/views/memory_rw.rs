//! Vue « Lire / écrire » : une adresse, un type, la valeur lue en direct (≈ 10 Hz) et sa
//! modification.

use crate::app::{fmt_addr, App};
use crate::theme::{radius, type_, Theme};
use crate::views::Screen;
use crate::widgets::{editable_value, icons};
use crust_core::value::ValueType;
use rune::{col, el, icon, row, text, El, Tx};
use rune_kit::{Button, ButtonVariant, Kit, Select, SelectOption, TextInput};

/// Description française d'un type de valeur.
pub fn type_detail(ty: ValueType) -> &'static str {
    match ty {
        ValueType::U8 => "octet non signé",
        ValueType::I8 => "octet signé",
        ValueType::U16 => "entier 16 bits non signé",
        ValueType::I16 => "entier 16 bits signé",
        ValueType::U32 => "entier 32 bits non signé",
        ValueType::I32 => "entier 32 bits signé",
        ValueType::U64 => "entier 64 bits non signé",
        ValueType::I64 => "entier 64 bits signé",
        ValueType::F32 => "flottant simple précision",
        ValueType::F64 => "flottant double précision",
    }
}

fn on_read(s: &mut App, _tx: &mut Tx) {
    s.start_watch();
}

fn on_write(s: &mut App, tx: &mut Tx) {
    s.write_value(tx);
}

pub fn screen(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let m = &s.memory;
    let subtitle = match m.watching {
        Some((addr, ty)) => format!(
            "Lecture en direct de 0x{addr:X} ({ty}, {})",
            type_detail(ty)
        ),
        None => "Lire une valeur à une adresse et la modifier".into(),
    };

    let address = TextInput::new(&m.address)
        .label("Adresse")
        .placeholder("0x7FF6A1B2C3D0")
        .width(None)
        .text_style(type_::mono(13.5))
        .invalid(m.address_error.is_some())
        .on_edit(|s: &mut App| &mut s.memory.address)
        .on_submit(on_read)
        .build(k)
        .key("address-input")
        .w_full();

    let options: Vec<SelectOption> = ValueType::ALL
        .iter()
        .map(|t| SelectOption::new(t.name(), t.name()).detail(type_detail(*t)))
        .collect();
    let ty_select = Select::options("value-type", options)
        .label("Type")
        .current(Some(m.ty.name()))
        .open(m.ty_open)
        .appearance(rune_kit::SelectAppearance::Field)
        .control_size(rune_kit::ControlSize::Regular)
        .width(170.0)
        .on_toggle(|s: &mut App| s.memory.ty_open = !s.memory.ty_open)
        .on_close(|s: &mut App| s.memory.ty_open = false)
        .on_choose(|s: &mut App, id: &str, _tx: &mut Tx| {
            s.memory.ty_open = false;
            if let Ok(ty) = ValueType::parse(id) {
                s.memory.ty = ty;
                // Changer de type relance la lecture en cours avec le nouveau type.
                if s.memory.watching.is_some() {
                    s.start_watch();
                }
            }
        })
        .build(k, layer);

    let watching = m.watching.is_some();
    let read = Button::new("Lire")
        .variant(ButtonVariant::Submit)
        .leading(icon(&icons::PULSE, 14.0))
        .on_press(on_read)
        .build(k)
        .key("read-button");
    let stop = Button::new("Arrêter")
        .variant(ButtonVariant::Ghost)
        .disabled(!watching)
        .on_press(|s: &mut App| s.stop_watch())
        .build(k)
        .key("stop-button");

    let field = |label: &str, child: El| {
        col()
            .gap(6.0)
            .child(text(label.to_string()).font(type_::label()).color(t.text))
            .child(child)
    };
    let form_row = row()
        .w_full()
        .gap(10.0)
        .items_end()
        .child(field("Adresse (hexadécimal)", address).grow(1.0))
        .child(field("Type", ty_select))
        .child(row().gap(8.0).child(stop).child(read));
    let show = m.watching.map(|(addr, _)| {
        Button::new("Afficher en mémoire")
            .variant(ButtonVariant::Ghost)
            .leading(icon(&crate::widgets::hex_view::HEX_ICON, 14.0))
            .on_press(move |s: &mut App, tx: &mut Tx| s.show_in_memory(addr, tx))
            .build(k)
            .key("rw-show-memory")
    });
    let caption = match &m.address_error {
        Some(e) => text(e.clone()).font(type_::caption()).color(t.error).wrap(),
        None => text(
            "Astuce : dans test-target, la touche « p » affiche les valeurs et leurs adresses.",
        )
        .font(type_::caption())
        .color(t.faint),
    };
    let form = col()
        .key("address-card")
        .w_full()
        .padding(20.0)
        .gap(10.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(form_row)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(caption.grow(1.0).min_w(0.0))
                .children(show),
        );

    let lower = match m.watching {
        Some((addr, ty)) => col()
            .w_full()
            .gap(14.0)
            .child(editable_value::live_value(t, &m.live, ty, &fmt_addr(addr)))
            .child(
                col()
                    .key("write-card")
                    .w_full()
                    .padding(20.0)
                    .radius(radius::CARD)
                    .fill(t.surface)
                    .border(1.0, t.border)
                    .child(editable_value::write_row(
                        t,
                        k,
                        &m.new_value,
                        ty,
                        m.value_error.as_deref(),
                        true,
                        |s: &mut App| &mut s.memory.new_value,
                        on_write,
                    )),
            ),
        None => placeholder(t),
    };

    let body = col()
        .key("memory-body")
        .w_full()
        .max_w(820.0)
        .gap(14.0)
        .child(form)
        .child(lower);
    Screen {
        subtitle,
        actions: vec![],
        body: col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .child(body),
    }
}

fn placeholder(t: &Theme) -> El {
    row()
        .key("memory-placeholder")
        .w_full()
        .h(150.0)
        .gap(16.0)
        .px(24.0)
        .items_center()
        .radius(radius::CARD)
        .border(1.0, t.border)
        .child(
            row()
                .size(44.0, 44.0)
                .radius(14.0)
                .center()
                .fill(t.accent.alpha(0.10))
                .border(1.0, t.accent.alpha(0.28))
                .child(icon(&icons::PULSE, 20.0).color(t.accent)),
        )
        .child(
            col()
                .gap(4.0)
                .grow(1.0)
                .min_w(0.0)
                .child(text("Aucune adresse lue").font(type_::subtitle()).color(t.text))
                .child(
                    text("Saisissez une adresse et un type, puis « Lire » : la valeur s'affichera ici et se mettra à jour en direct, avec un bref surlignage quand elle change.")
                        .font(type_::body())
                        .color(t.muted)
                        .wrap(),
                ),
        )
        .child(el())
}

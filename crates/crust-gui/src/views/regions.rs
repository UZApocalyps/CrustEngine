//! Vue Régions : l'espace d'adresses filtré par `crust-core` (`RegionFilter`), triable.

use crate::app::{fmt_addr, human_size, thousands, App};
use crate::theme::{radius, type_, Theme};
use crate::views::modules::{loading, table_frame};
use crate::views::Screen;
use crate::widgets::{self, icons};
use crust_core::platform::RegionKind;
use crust_core::region::RegionFilter;
use rune::{col, el, row, text, Align, El};
use rune_kit::{glyphs, Cell, Checkbox, IconButton, IconButtonVariant, Kit, Table, TableColumn};
use std::borrow::Cow;

pub fn kind_label(k: RegionKind) -> &'static str {
    match k {
        RegionKind::Image => "Image",
        RegionKind::Mapped => "Mappée",
        RegionKind::Private => "Privée",
    }
}

pub fn screen(s: &App, t: &Theme, k: &Kit) -> Screen {
    let r = &s.regions;
    let total: usize = r.shown.iter().map(|x| x.size).sum();
    let subtitle = if r.loading && r.all.is_empty() {
        "Énumération des régions…".to_string()
    } else {
        format!(
            "{} régions affichées sur {} · {}",
            thousands(r.shown.len()),
            thousands(r.all.len()),
            human_size(total)
        )
    };
    let refresh = IconButton::new(&icons::REFRESH)
        .variant(IconButtonVariant::Neutral)
        .label("Rafraîchir les régions")
        .help("Rafraîchir (F5)")
        .on_press(|s: &mut App| s.load_regions())
        .build(k)
        .key("region-refresh");

    let content = if r.loading && r.all.is_empty() {
        loading(t, k, "Énumération des régions…")
    } else if let (Some(e), true) = (&r.error, r.all.is_empty()) {
        widgets::empty_state(
            t,
            "regions-error",
            &glyphs::WARNING,
            "Régions illisibles",
            e,
            None,
        )
    } else if r.shown.is_empty() {
        widgets::empty_state(
            t,
            "regions-none",
            &icons::REGIONS,
            "Aucune région ne correspond aux filtres",
            "Cochez au moins un type (Image, Mappée ou Privée), ou décochez « Inscriptibles seulement ».",
            None,
        )
    } else {
        table_frame(t, table(s, t, k))
    };
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .child(filters(&r.filter, t, k))
        .child(content);
    Screen {
        subtitle,
        actions: vec![refresh],
        body,
    }
}

fn check(k: &Kit, key: &str, label: &str, on: bool, f: fn(&mut RegionFilter)) -> El {
    Checkbox::new(on)
        .label(label)
        .on_toggle(move |s: &mut App| s.set_region_filter(f))
        .build(k)
        .key(key.to_string())
}

fn filters(f: &RegionFilter, t: &Theme, k: &Kit) -> El {
    let group = |title: &str| {
        text(title.to_string())
            .font(type_::overline())
            .color(t.faint)
    };
    let sep = el().w(1.0).h(20.0).fill(t.border);
    row()
        .key("region-filters")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(18.0)
        .items_center()
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(group("PROTECTION"))
        .child(check(
            k,
            "f-writable",
            "Inscriptibles seulement",
            f.writable_only,
            |f| f.writable_only = !f.writable_only,
        ))
        .child(check(
            k,
            "f-exec",
            "Exécutables",
            f.include_executable,
            |f| f.include_executable = !f.include_executable,
        ))
        .child(sep)
        .child(group("TYPE"))
        .child(check(k, "f-image", "Image", f.include_image, |f| {
            f.include_image = !f.include_image
        }))
        .child(check(k, "f-mapped", "Mappées", f.include_mapped, |f| {
            f.include_mapped = !f.include_mapped
        }))
        .child(check(k, "f-private", "Privées", f.include_private, |f| {
            f.include_private = !f.include_private
        }))
}

fn table(s: &App, t: &Theme, k: &Kit) -> El {
    let tt = *t;
    Table::new(
        |s: &App| &s.regions.table,
        |s: &mut App| &mut s.regions.table,
        |s: &App| s.regions.shown.len(),
        |s: &App, i| Cow::Owned(format!("{:x}", s.regions.shown[i].base)),
    )
    .name("Régions mémoire")
    .style(t.table_style(k))
    .column(
        TableColumn::new("base", "Début")
            .width(190.0)
            .min(150.0)
            .sortable(),
    )
    .column(TableColumn::new("end", "Fin").width(190.0).min(150.0))
    .column(
        TableColumn::new("size", "Taille")
            .width(120.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("protection", "Protection")
            .width(130.0)
            .sortable(),
    )
    .column(
        TableColumn::new("kind", "Type")
            .flex(1.0)
            .min(110.0)
            .sortable(),
    )
    .cell(move |s: &App, i, col| {
        let r = &s.regions.shown[i];
        match col {
            "base" => Cell::el(crate::views::memory::address_menu_trigger(
                text(fmt_addr(r.base))
                    .font(type_::mono(13.0))
                    .color(tt.address)
                    .key(format!("region-base-{:x}", r.base)),
                r.base,
            ))
            .label(fmt_addr(r.base)),
            "end" => Cell::text(fmt_addr(r.base + r.size)).mono().muted(),
            "size" => Cell::text(human_size(r.size)).mono(),
            "protection" => {
                let p = &r.protection;
                let color = if p.executable {
                    tt.copper
                } else if p.writable {
                    tt.accent
                } else {
                    tt.muted
                };
                let label = p.short();
                Cell::el(widgets::tag(label[..3].to_string(), color, true)).label(label)
            }
            _ => {
                let color = match r.kind {
                    RegionKind::Image => tt.text,
                    RegionKind::Mapped => tt.muted,
                    RegionKind::Private => tt.muted,
                };
                Cell::text(kind_label(r.kind)).color(color)
            }
        }
    })
    .on_sort(|s: &mut App, _, _, _| s.regions.refilter())
    // Double-clic ou Entrée : la région dans la vue Mémoire.
    .on_open(|s: &mut App, id, tx: &mut rune::Tx| {
        if let Ok(base) = usize::from_str_radix(id, 16) {
            s.show_in_memory(base, tx);
        }
    })
    .zebra(true)
    .build(s, k)
    .grow(1.0)
    .min_h(0.0)
}

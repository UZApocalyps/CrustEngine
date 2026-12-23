//! Logo CrustEngine (pictogramme de `assets/brand/logo.svg`, sans le flou de la ligne de scan)
//! et logotype « Crust » gras + « Engine » léger.

use crate::theme::Theme;
use rune::{icon, row, text, El, Icon, TextStyle};

pub static LOGO: Icon = Icon {
    name: "crust-logo",
    view: 512.0,
    body: r##"<defs><linearGradient id="cl-bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#232327"/><stop offset="1" stop-color="#060607"/></linearGradient><linearGradient id="cl-s1" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3c3c43"/><stop offset="1" stop-color="#2a2a30"/></linearGradient><linearGradient id="cl-s2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1a1a1e"/><stop offset="1" stop-color="#101013"/></linearGradient><linearGradient id="cl-s3" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#b06a42"/><stop offset="1" stop-color="#7a4528"/></linearGradient><linearGradient id="cl-ac" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#36f1cd"/><stop offset="1" stop-color="#0fb5a8"/></linearGradient></defs><rect x="32" y="32" width="448" height="448" rx="112" fill="url(#cl-bg)"/><rect x="92" y="316" width="328" height="64" rx="28" fill="url(#cl-s3)"/><rect x="92" y="130" width="328" height="64" rx="28" fill="url(#cl-s1)"/><rect x="92" y="216" width="328" height="80" rx="32" fill="url(#cl-s2)" stroke="#ffffff" stroke-opacity=".08" stroke-width="2"/><g fill="url(#cl-ac)"><rect x="116" y="240" width="32" height="32" rx="9"/><rect x="160" y="240" width="32" height="32" rx="9" opacity=".85"/><rect x="204" y="240" width="32" height="32" rx="9" opacity=".7"/><rect x="248" y="240" width="32" height="32" rx="9" opacity=".95"/></g><rect x="352" y="240" width="32" height="32" rx="9" fill="#ffffff" fill-opacity=".1"/><rect x="308" y="96" width="20" height="320" rx="10" fill="#36f1cd" opacity=".22"/><rect x="315" y="96" width="6" height="320" rx="3" fill="url(#cl-ac)"/><rect x="33" y="33" width="446" height="446" rx="111" fill="none" stroke="#ffffff" stroke-opacity=".12" stroke-width="3"/>"##,
};

/// Pictogramme seul.
pub fn mark(size: f32) -> El {
    icon(&LOGO, size)
}

/// Pictogramme + nom.
pub fn wordmark(t: &Theme, size: f32) -> El {
    let font = |w: f32| TextStyle::new(15.0, w).lh(20.0);
    row()
        .key("brand")
        .items_center()
        .gap(10.0)
        .child(mark(size))
        .child(
            row()
                .items_center()
                .child(text("Crust").font(font(800.0)).color(t.text))
                .child(text("Engine").font(font(400.0)).color(t.muted)),
        )
}

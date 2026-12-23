//! Icônes maison (SVG 16×16, dessinées dans la couleur de l'élément).

use rune::Icon;

const fn icon(name: &'static str, body: &'static str) -> Icon {
    Icon {
        name,
        view: 16.0,
        body,
    }
}

pub static MODULES: Icon = icon(
    "crust-modules",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><rect x="2.25" y="2.25" width="4.75" height="4.75" rx="1.2"/><rect x="9" y="2.25" width="4.75" height="4.75" rx="1.2"/><rect x="2.25" y="9" width="4.75" height="4.75" rx="1.2"/><rect x="9" y="9" width="4.75" height="4.75" rx="2.4"/></g>"#,
);

pub static REGIONS: Icon = icon(
    "crust-regions",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><rect x="2" y="2.5" width="12" height="3" rx="1.2"/><rect x="2" y="6.5" width="12" height="3" rx="1.2"/><rect x="2" y="10.5" width="12" height="3" rx="1.2"/></g><rect x="9.5" y="7.4" width="2.6" height="1.2" rx=".6" fill="currentColor"/>"#,
);

pub static MEMORY: Icon = icon(
    "crust-memory",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="3.5" width="9" height="9" rx="1.8"/><path d="M6 1.5v2M10 1.5v2M6 12.5v2M10 12.5v2M1.5 6h2M1.5 10h2M12.5 6h2M12.5 10h2"/></g><rect x="6" y="6" width="4" height="4" rx=".8" fill="currentColor"/>"#,
);

pub static REFRESH: Icon = icon(
    "crust-refresh",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="M13 8a5 5 0 1 1-1.6-3.66"/><path d="M13 2.75v3h-3"/></g>"#,
);

pub static SUN: Icon = icon(
    "crust-sun",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><circle cx="8" cy="8" r="2.9"/><path d="M8 1.5v1.4M8 13.1v1.4M1.5 8h1.4M13.1 8h1.4M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1"/></g>"#,
);

pub static MOON: Icon = icon(
    "crust-moon",
    r#"<path d="M13.2 9.6A5.6 5.6 0 0 1 6.4 2.8a5.6 5.6 0 1 0 6.8 6.8Z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/>"#,
);

pub static PLUG: Icon = icon(
    "crust-plug",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="M6 1.75v3M10 1.75v3"/><path d="M4 4.75h8v2.5a4 4 0 0 1-8 0Z"/><path d="M8 11.25v3"/></g>"#,
);

pub static PIN: Icon = icon(
    "crust-pin",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><path d="M4 2.5h8v11l-4-2.6-4 2.6Z"/></g>"#,
);

pub static PROCESS: Icon = icon(
    "crust-process",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M1.75 5.75h12.5"/></g><circle cx="4" cy="4.25" r=".7" fill="currentColor"/><circle cx="6" cy="4.25" r=".7" fill="currentColor"/>"#,
);

pub static PULSE: Icon = icon(
    "crust-pulse",
    r#"<path d="M1.5 8.5h3l1.6-4 3 8 1.7-4.5h3.7" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static PEN: Icon = icon(
    "crust-pen",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M10.5 2.75l2.75 2.75L6 12.75 2.5 13.5l.75-3.5Z"/><path d="M9 4.25l2.75 2.75"/></g>"#,
);

pub static SCANNER: Icon = icon(
    "crust-scanner",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><circle cx="7" cy="7" r="4.5"/><path d="M10.4 10.4l3.6 3.6"/><path d="M5.2 7h3.6M7 5.2v3.6"/></g>"#,
);

pub static SNOWFLAKE: Icon = icon(
    "crust-snowflake",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M8 1.75v12.5M2.6 4.9l10.8 6.2M2.6 11.1l10.8-6.2"/><path d="M6.4 2.9L8 4.3l1.6-1.4M6.4 13.1L8 11.7l1.6 1.4M2.9 7l2 .7-.5 2M13.1 7l-2 .7.5 2"/></g>"#,
);

pub static UNDO: Icon = icon(
    "crust-undo",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 4L2.75 6.75 5.5 9.5"/><path d="M3 6.75h6.25a3.75 3.75 0 0 1 0 7.5H7.5"/></g>"#,
);

pub static SAVE: Icon = icon(
    "crust-save",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.25v7.5M5 7l3 3 3-3"/><path d="M2.75 10.5v1.75a1.5 1.5 0 0 0 1.5 1.5h7.5a1.5 1.5 0 0 0 1.5-1.5V10.5"/></g>"#,
);

pub static OPEN: Icon = icon(
    "crust-open",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><path d="M1.75 4.25a1.5 1.5 0 0 1 1.5-1.5h2.8l1.5 1.6h5.2a1.5 1.5 0 0 1 1.5 1.5v6.4a1.5 1.5 0 0 1-1.5 1.5h-9.5a1.5 1.5 0 0 1-1.5-1.5Z"/></g>"#,
);

pub static PLAY: Icon = icon(
    "crust-play",
    r#"<path d="M5 3.2v9.6a.6.6 0 0 0 .9.5l7.4-4.8a.6.6 0 0 0 0-1L5.9 2.7a.6.6 0 0 0-.9.5Z" fill="currentColor"/>"#,
);

pub static FILTER: Icon = icon(
    "crust-filter",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><path d="M2.5 4.5h11M4.5 8h7M6.5 11.5h3"/></g>"#,
);

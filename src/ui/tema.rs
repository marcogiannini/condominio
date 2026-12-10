//! Tema grafico: tavolozza chiara e scura (verde acqua), applicata a tutta l'interfaccia.

use eframe::egui::{self, Color32};
use std::sync::atomic::{AtomicBool, Ordering};

static SCURO: AtomicBool = AtomicBool::new(false);

pub fn scuro() -> bool {
    SCURO.load(Ordering::Relaxed)
}

/// Colori semantici, diversi nel tema chiaro e in quello scuro.
#[derive(Clone, Copy)]
pub struct Pal {
    /// sfondo dell'area di lavoro
    pub sfondo: Color32,
    /// pannelli, riquadri, righe dell'elenco
    pub pannello: Color32,
    pub riga_alt: Color32,
    pub testata: Color32,
    pub bordo: Color32,
    pub bordo2: Color32,
    pub testo: Color32,
    pub muto: Color32,
    pub accento: Color32,
    pub su_accento: Color32,
    /// sfondo e testo dell'elemento selezionato/attivo
    pub sel_bg: Color32,
    pub sel_fg: Color32,
    pub hover: Color32,
    pub traccia: Color32,
    pub rosso: Color32,
    pub verde: Color32,
    pub ambra: Color32,
    pub eroe: Color32,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const CHIARO: Pal = Pal {
    sfondo: c(0xF3, 0xF5, 0xF7),
    pannello: c(0xFF, 0xFF, 0xFF),
    riga_alt: c(0xF8, 0xFA, 0xFB),
    testata: c(0xEE, 0xF2, 0xF5),
    bordo: c(0xDD, 0xE3, 0xE9),
    bordo2: c(0xC5, 0xCE, 0xD8),
    testo: c(0x1B, 0x27, 0x33),
    muto: c(0x51, 0x60, 0x6F),
    accento: c(0x0F, 0x76, 0x6E),
    su_accento: c(0xFF, 0xFF, 0xFF),
    sel_bg: c(0xE3, 0xF2, 0xF0),
    sel_fg: c(0x0B, 0x5C, 0x56),
    hover: c(0xEE, 0xF6, 0xF5),
    traccia: c(0xE8, 0xED, 0xF1),
    rosso: c(0xB4, 0x23, 0x18),
    verde: c(0x0B, 0x5C, 0x56),
    ambra: c(0xB5, 0x47, 0x08),
    eroe: c(0x0F, 0x76, 0x6E),
};

const SCURO_PAL: Pal = Pal {
    sfondo: c(0x0F, 0x15, 0x19),
    pannello: c(0x17, 0x20, 0x26),
    riga_alt: c(0x1B, 0x25, 0x2C),
    testata: c(0x22, 0x2E, 0x36),
    bordo: c(0x2B, 0x3A, 0x44),
    bordo2: c(0x3F, 0x52, 0x60),
    testo: c(0xE6, 0xED, 0xF2),
    muto: c(0x9F, 0xB0, 0xBD),
    accento: c(0x2D, 0xD4, 0xBF),
    su_accento: c(0x04, 0x21, 0x1E),
    sel_bg: c(0x12, 0x33, 0x2F),
    sel_fg: c(0x5E, 0xEA, 0xD4),
    hover: c(0x1F, 0x2D, 0x35),
    traccia: c(0x2B, 0x3A, 0x44),
    rosso: c(0xFF, 0x8A, 0x80),
    verde: c(0x5E, 0xEA, 0xD4),
    ambra: c(0xFD, 0xB0, 0x22),
    eroe: c(0x11, 0x5E, 0x59),
};

pub fn pal() -> Pal {
    if scuro() {
        SCURO_PAL
    } else {
        CHIARO
    }
}

/// Imposta il tema (chiaro/scuro) e applica colori e stili a egui.
pub fn applica(ctx: &egui::Context, scuro: bool) {
    SCURO.store(scuro, Ordering::Relaxed);
    let p = pal();
    let mut v = if scuro { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.pannello;
    v.window_fill = p.pannello;
    v.extreme_bg_color = p.pannello;
    v.faint_bg_color = p.riga_alt;
    v.window_stroke = egui::Stroke::new(1.0_f32, p.bordo);
    v.selection.bg_fill = p.sel_bg;
    v.selection.stroke.color = p.sel_fg;
    v.hyperlink_color = p.accento;
    v.override_text_color = Some(p.testo);
    v.widgets.noninteractive.fg_stroke.color = p.testo;
    v.widgets.noninteractive.bg_stroke.color = p.bordo;
    v.widgets.inactive.bg_fill = p.testata;
    v.widgets.inactive.weak_bg_fill = p.testata;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.bordo);
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.accento);
    v.widgets.active.weak_bg_fill = p.sel_bg;
    v.widgets.active.bg_fill = p.sel_bg;
    let r = egui::Rounding::same(6.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
    v.window_rounding = egui::Rounding::same(10.0);
    ctx.set_visuals(v);
    let mut style = (*ctx.style()).clone();
    use egui::{FontFamily, FontId, TextStyle};
    style.text_styles.insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace));
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);
    style.spacing.interact_size.y = 24.0;
    ctx.set_style(style);
}

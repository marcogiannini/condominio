//! Tema grafico: tavolozza chiara e scura (blu con accento arancio, ispirata ai gestionali per condomini), applicata a tutta l'interfaccia.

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
    /// barra laterale scura e relativi testi
    pub lat_bg: Color32,
    pub lat_testo: Color32,
    pub lat_muto: Color32,
    pub lat_sel: Color32,
    pub lat_hover: Color32,
    pub lat_riquadro: Color32,
    /// fascia superiore blu
    pub barra: Color32,
    pub su_barra: Color32,
    /// secondo colore di accento (arancio)
    pub arancio: Color32,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const CHIARO: Pal = Pal {
    sfondo: c(0xE9, 0xEE, 0xF4),
    pannello: c(0xFF, 0xFF, 0xFF),
    riga_alt: c(0xF4, 0xF7, 0xFB),
    testata: c(0xDF, 0xE8, 0xF3),
    bordo: c(0xD3, 0xDD, 0xE9),
    bordo2: c(0xB4, 0xC4, 0xD6),
    testo: c(0x17, 0x25, 0x37),
    muto: c(0x52, 0x64, 0x79),
    accento: c(0x1F, 0x5F, 0xAE),
    su_accento: c(0xFF, 0xFF, 0xFF),
    sel_bg: c(0xDC, 0xE9, 0xF9),
    sel_fg: c(0x14, 0x48, 0x8A),
    hover: c(0xEA, 0xF2, 0xFB),
    traccia: c(0xDD, 0xE5, 0xEE),
    rosso: c(0xC0, 0x2B, 0x1F),
    verde: c(0x1B, 0x7A, 0x4B),
    ambra: c(0xC2, 0x6A, 0x00),
    eroe: c(0x1B, 0x4F, 0x94),
    lat_bg: c(0x12, 0x2B, 0x4A),
    lat_testo: c(0xE4, 0xEC, 0xF6),
    lat_muto: c(0x8F, 0xA9, 0xC6),
    lat_sel: c(0x24, 0x58, 0x9E),
    lat_hover: c(0x1B, 0x3A, 0x61),
    lat_riquadro: c(0x1A, 0x3A, 0x63),
    barra: c(0x1F, 0x5F, 0xAE),
    su_barra: c(0xFF, 0xFF, 0xFF),
    arancio: c(0xF5, 0x9A, 0x23),
};

const SCURO_PAL: Pal = Pal {
    sfondo: c(0x0C, 0x14, 0x1E),
    pannello: c(0x14, 0x1F, 0x2D),
    riga_alt: c(0x18, 0x25, 0x35),
    testata: c(0x1F, 0x2F, 0x44),
    bordo: c(0x29, 0x3C, 0x54),
    bordo2: c(0x3C, 0x55, 0x74),
    testo: c(0xE5, 0xEC, 0xF5),
    muto: c(0x9D, 0xB2, 0xC9),
    accento: c(0x5B, 0xA0, 0xF2),
    su_accento: c(0x06, 0x1A, 0x33),
    sel_bg: c(0x1C, 0x3A, 0x62),
    sel_fg: c(0xA8, 0xCE, 0xFA),
    hover: c(0x1C, 0x2D, 0x42),
    traccia: c(0x29, 0x3C, 0x54),
    rosso: c(0xFF, 0x8F, 0x85),
    verde: c(0x6B, 0xDB, 0xA0),
    ambra: c(0xFF, 0xB5, 0x4A),
    eroe: c(0x1B, 0x3F, 0x73),
    lat_bg: c(0x08, 0x10, 0x1A),
    lat_testo: c(0xDD, 0xE7, 0xF3),
    lat_muto: c(0x7F, 0x96, 0xB2),
    lat_sel: c(0x1F, 0x4A, 0x84),
    lat_hover: c(0x12, 0x20, 0x31),
    lat_riquadro: c(0x12, 0x24, 0x3B),
    barra: c(0x16, 0x3F, 0x73),
    su_barra: c(0xFF, 0xFF, 0xFF),
    arancio: c(0xF5, 0x9A, 0x23),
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

/// Logo di Amministrabile (stesso disegno dell'icona dell'applicazione) dentro `r`.
pub fn logo(pt: &egui::Painter, r: egui::Rect) {
    let p = pal();
    let w = r.width();
    let at = |x: f32, y: f32| egui::pos2(r.left() + x * w, r.top() + y * w);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_two_pos(at(x0, y0), at(x1, y1));
    pt.rect_filled(r, w * 0.22, c(0x1F, 0x5F, 0xAE));
    pt.rect_filled(rect(0.0, 0.5, 1.0, 1.0), egui::Rounding { nw: 0.0, ne: 0.0, sw: w * 0.22, se: w * 0.22 }, c(0x14, 0x40, 0x78));
    let chiaro = c(0xDC, 0xE9, 0xF7);
    let fin = c(0x1B, 0x4B, 0x86);
    let base = 0.78;
    let edificio = |x: f32, alt: f32, larg: f32, col: usize, rig: usize, colore: Color32| {
        pt.rect_filled(rect(x, base - alt, x + larg, base), w * 0.012, colore);
        let cw = larg * 0.28;
        for k in 0..rig {
            for j in 0..col {
                let fx = x + larg * 0.14 + j as f32 * (cw + larg * 0.14);
                let fy = base - alt + alt * 0.07 + k as f32 * (alt * 0.8 / rig as f32);
                pt.rect_filled(rect(fx, fy, fx + cw, fy + (alt * 0.8 / rig as f32) * 0.62), w * 0.006, fin);
            }
        }
    };
    edificio(0.15, 0.30, 0.19, 2, 3, chiaro);
    edificio(0.66, 0.38, 0.19, 2, 4, chiaro);
    edificio(0.33, 0.56, 0.33, 3, 5, Color32::WHITE);
    pt.add(egui::Shape::convex_polygon(vec![at(0.33, base - 0.56), at(0.66, base - 0.56), at(0.495, base - 0.66)], p.arancio, egui::Stroke::NONE));
    pt.rect_filled(rect(0.455, base - 0.10, 0.535, base), 1.0, p.arancio);
    pt.rect_filled(rect(0.11, base, 0.89, base + 0.028), 1.0, p.arancio);
}

//! Tema grafico: tavolozza chiara e scura (blu con accento arancio, ispirata ai gestionali per condomini), applicata a tutta l'interfaccia.

use eframe::egui::{self, Color32};
use std::sync::atomic::{AtomicBool, Ordering};

static SCURO: AtomicBool = AtomicBool::new(false);

pub fn scuro() -> bool {
    SCURO.load(Ordering::Relaxed)
}

/// Colori semantici, diversi nel tema chiaro e in quello scuro.
#[derive(Clone, Copy)]
#[allow(dead_code)]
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
    sfondo: c(0xF3, 0xF5, 0xFB),
    pannello: c(0xFF, 0xFF, 0xFF),
    riga_alt: c(0xF7, 0xF8, 0xFD),
    testata: c(0xEE, 0xF0, 0xFA),
    bordo: c(0xE3, 0xE7, 0xF3),
    bordo2: c(0xC9, 0xD0, 0xE6),
    testo: c(0x1B, 0x21, 0x40),
    muto: c(0x47, 0x50, 0x66),
    accento: c(0x4F, 0x46, 0xE5),
    su_accento: c(0xFF, 0xFF, 0xFF),
    sel_bg: c(0xE0, 0xE7, 0xFF),
    sel_fg: c(0x37, 0x30, 0xA3),
    hover: c(0xF0, 0xF2, 0xFC),
    traccia: c(0xE8, 0xEC, 0xF5),
    rosso: c(0xB9, 0x1C, 0x1C),
    verde: c(0x15, 0x80, 0x3D),
    ambra: c(0xB4, 0x53, 0x09),
    eroe: c(0x43, 0x38, 0xCA),
    lat_bg: c(0xFF, 0xFF, 0xFF),
    lat_testo: c(0x1B, 0x21, 0x40),
    lat_muto: c(0x5B, 0x64, 0x78),
    lat_sel: c(0xE0, 0xE7, 0xFF),
    lat_hover: c(0xF0, 0xF2, 0xFC),
    lat_riquadro: c(0xF3, 0xF5, 0xFB),
    barra: c(0xF3, 0xF5, 0xFB),
    su_barra: c(0x1B, 0x21, 0x40),
    arancio: c(0xF5, 0x9E, 0x0B),
};

const SCURO_PAL: Pal = Pal {
    sfondo: c(0x0F, 0x12, 0x20),
    pannello: c(0x18, 0x1C, 0x2F),
    riga_alt: c(0x1C, 0x21, 0x36),
    testata: c(0x22, 0x27, 0x3F),
    bordo: c(0x2A, 0x30, 0x50),
    bordo2: c(0x3B, 0x43, 0x70),
    testo: c(0xE8, 0xEA, 0xF6),
    muto: c(0xB8, 0xBF, 0xD9),
    accento: c(0x8B, 0x93, 0xFF),
    su_accento: c(0x0F, 0x12, 0x20),
    sel_bg: c(0x2A, 0x31, 0x66),
    sel_fg: c(0xC7, 0xCB, 0xFF),
    hover: c(0x20, 0x25, 0x3E),
    traccia: c(0x2A, 0x30, 0x50),
    rosso: c(0xFF, 0x8A, 0x80),
    verde: c(0x6E, 0xE7, 0xA0),
    ambra: c(0xFB, 0xBF, 0x24),
    eroe: c(0x2E, 0x34, 0x80),
    lat_bg: c(0x12, 0x15, 0x2A),
    lat_testo: c(0xE8, 0xEA, 0xF6),
    lat_muto: c(0xA3, 0xAB, 0xC7),
    lat_sel: c(0x2A, 0x31, 0x66),
    lat_hover: c(0x1C, 0x21, 0x40),
    lat_riquadro: c(0x1C, 0x21, 0x40),
    barra: c(0x0F, 0x12, 0x20),
    su_barra: c(0xE8, 0xEA, 0xF6),
    arancio: c(0xF5, 0x9E, 0x0B),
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
    style.text_styles.insert(TextStyle::Body, FontId::new(15.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(15.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Heading, FontId::new(21.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace));
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);
    style.spacing.interact_size.y = 26.0;
    ctx.set_style(style);
}

/// Logo di Amministrabile (stesso disegno dell'icona dell'applicazione) dentro `r`.
pub fn logo(pt: &egui::Painter, r: egui::Rect) {
    let p = pal();
    let w = r.width();
    let at = |x: f32, y: f32| egui::pos2(r.left() + x * w, r.top() + y * w);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_two_pos(at(x0, y0), at(x1, y1));
    pt.rect_filled(r, w * 0.22, c(0x4F, 0x46, 0xE5));
    pt.rect_filled(rect(0.0, 0.5, 1.0, 1.0), egui::Rounding { nw: 0.0, ne: 0.0, sw: w * 0.22, se: w * 0.22 }, c(0x38, 0x30, 0xB8));
    let chiaro = c(0xE0, 0xE7, 0xFF);
    let fin = c(0x43, 0x38, 0xCA);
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

/// Carattere dell'interfaccia: Source Sans 3 (Adobe, licenza OFL), progettato per la lettura a schermo.
/// Molto più leggibile del carattere predefinito di egui. Quelli predefiniti restano come ripiego per simboli ed emoji.
pub fn installa_caratteri(ctx: &egui::Context) {
    let mut fd = egui::FontDefinitions::default();
    fd.font_data.insert("source".into(), egui::FontData::from_static(include_bytes!("../../assets/fonts/SourceSans3-Regular.ttf")));
    fd.font_data.insert("source-bold".into(), egui::FontData::from_static(include_bytes!("../../assets/fonts/SourceSans3-Bold.ttf")));
    fd.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "source".into());
    // Famiglia «grassetto»: Source Sans 3 Bold vero (con i caratteri predefiniti come ripiego per simboli ed emoji).
    let mut grassetto = vec!["source-bold".to_string()];
    grassetto.extend(fd.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default().into_iter().filter(|n| n != "source"));
    fd.families.insert(grassetto_famiglia(), grassetto);
    ctx.set_fonts(fd);
}

/// Fattore di ingrandimento dei caratteri e dell'interfaccia (0,8 – 2,0), salvato nelle impostazioni.
pub const ZOOM_MIN: f32 = 0.8;
pub const ZOOM_MAX: f32 = 2.0;

/// Famiglia di caratteri con il grassetto vero di Source Sans 3.
pub fn grassetto_famiglia() -> egui::FontFamily {
    egui::FontFamily::Name("grassetto".into())
}

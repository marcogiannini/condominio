//! Componenti grafici per l'interfaccia: elenco a righe gialle con riga selezionata ambra,
//! schede (tab) a bordo, pannello di dettaglio a destra, barra delle azioni in basso.

use super::*;
use egui::{pos2, vec2, Align2, FontId, Rect, Sense, Stroke};

pub const ALTEZZA: f32 = 27.0;
const ALTEZZA_TESTATA: f32 = 29.0;
const CORPO: f32 = 15.0;
/// Larghezza massima a cui una colonna può allargarsi per far stare il suo contenuto.
const LARG_MAX_AUTO: f32 = 340.0;

#[derive(Clone)]
pub struct Col {
    pub titolo: std::borrow::Cow<'static, str>,
    /// Larghezza in punti; 0 = occupa lo spazio che resta.
    pub larg: f32,
    pub dx: bool,
}

pub const fn col(titolo: &'static str, larg: f32) -> Col {
    Col { titolo: std::borrow::Cow::Borrowed(titolo), larg, dx: false }
}

/// Colonna numerica con titolo calcolato.
pub fn col_dx_dinamica(titolo: String, larg: f32) -> Col {
    Col { titolo: std::borrow::Cow::Owned(titolo), larg, dx: true }
}

pub const fn col_dx(titolo: &'static str, larg: f32) -> Col {
    Col { titolo: std::borrow::Cow::Borrowed(titolo), larg, dx: true }
}

#[derive(Clone, Default)]
pub struct Cella {
    pub t: String,
    pub colore: Option<Color32>,
    pub forte: bool,
    /// Sfondo arrotondato dietro al testo (stato della cella).
    pub sfondo: Option<Color32>,
}

impl Cella {
    pub fn con_sfondo(mut self, s: Color32) -> Self {
        self.sfondo = Some(s);
        self
    }
}

impl From<&str> for Cella {
    fn from(t: &str) -> Self {
        Cella { t: t.to_string(), ..Default::default() }
    }
}

impl From<String> for Cella {
    fn from(t: String) -> Self {
        Cella { t, ..Default::default() }
    }
}

impl From<&String> for Cella {
    fn from(t: &String) -> Self {
        Cella { t: t.clone(), ..Default::default() }
    }
}

pub fn colorata(t: impl Into<String>, colore: Color32) -> Cella {
    Cella { t: t.into(), colore: Some(colore), forte: false, sfondo: None }
}

pub fn forte(t: impl Into<String>) -> Cella {
    Cella { t: t.into(), colore: None, forte: true, sfondo: None }
}

/// Importo in euro, rosso se negativo.
pub fn cella_eur(c: Cents) -> Cella {
    if c < 0 {
        colorata(format_eur(c), ROSSO)
    } else {
        format_eur(c).into()
    }
}

#[derive(Clone, Default)]
pub struct Riga {
    pub celle: Vec<Cella>,
    /// Rientro (in punti) del testo della prima colonna: serve agli elenchi ad albero.
    pub rientro: f32,
    pub forte: bool,
    pub sfondo: Option<Color32>,
}

impl Riga {
    pub fn new(celle: Vec<Cella>) -> Self {
        Riga { celle, ..Default::default() }
    }
    pub fn rientrata(mut self, r: f32) -> Self {
        self.rientro = r;
        self
    }
    pub fn grassetto(mut self) -> Self {
        self.forte = true;
        self
    }
}

#[derive(Default)]
pub struct Esito {
    pub clic: Option<usize>,
    pub doppio: Option<usize>,
}

fn font(forte: bool) -> FontId {
    if forte {
        FontId::new(CORPO, super::tema::grassetto_famiglia())
    } else {
        FontId::proportional(CORPO)
    }
}

/// Testo numerico (importi, percentuali, date…): le cifre hanno tutte la stessa larghezza, così le colonne
/// di importi restano incolonnate cifra per cifra.
fn solo_numeri(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || " .,-+−€%/:".contains(c))
}

fn testo(p: &egui::Painter, pos: egui::Pos2, al: Align2, t: &str, colore: Color32, forte: bool) {
    let f = font(forte);
    if al == Align2::RIGHT_CENTER && solo_numeri(t) {
        let avanzi: Vec<f32> = p.fonts(|fo| {
            let lc = ('0'..='9').map(|c| fo.glyph_width(&f, c)).fold(0.0_f32, f32::max);
            t.chars().map(|c| if c.is_ascii_digit() { lc } else { fo.glyph_width(&f, c) }).collect()
        });
        let mut x = pos.x;
        for (c, a) in t.chars().rev().zip(avanzi.iter().rev()) {
            x -= a;
            if c != ' ' {
                // la cifra più stretta (es. «1») va centrata nella sua cella
                let w_vera = p.fonts(|fo| fo.glyph_width(&f, c));
                p.text(pos2(x + (a - w_vera) / 2.0, pos.y), Align2::LEFT_CENTER, c.to_string(), f.clone(), colore);
            }
        }
        return;
    }
    p.text(pos, al, t, f, colore);
}

/// Larghezza che serve al testo.
fn larghezza_testo(ui: &Ui, t: &str, forte: bool) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(t.to_string(), font(forte), Color32::WHITE).size().x)
}

/// Elenco a righe con testata, scorrimento verticale (e orizzontale se serve) e riga di totale opzionale.
pub fn elenco(ui: &mut Ui, id: &str, cols: &[Col], righe: &[Riga], sel: Option<usize>, piede: Option<&Riga>) -> Esito {
    let mut esito = Esito::default();
    let larg_disp = ui.available_width();
    let fisse: f32 = cols.iter().map(|c| c.larg).sum();
    let n_flex = cols.iter().filter(|c| c.larg <= 0.0).count();
    let flex_w = if n_flex > 0 { ((larg_disp - fisse - 2.0) / n_flex as f32).max(110.0) } else { 0.0 };
    // Le colonne con larghezza fissa si allargano (fino a un massimo) se il loro contenuto non ci sta.
    let larghezze: Vec<f32> = cols
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let base = if c.larg <= 0.0 { flex_w } else { c.larg };
            let mut w = base.max(larghezza_testo(ui, &c.titolo, true) + 14.0);
            for riga in righe.iter().take(150) {
                if let Some(cl) = riga.celle.get(k) {
                    w = w.max(larghezza_testo(ui, &cl.t, cl.forte || riga.forte) + 14.0 + if k == 0 { riga.rientro } else { 0.0 });
                }
            }
            w.min(base.max(LARG_MAX_AUTO))
        })
        .collect();
    let tot_w: f32 = larghezze.iter().sum::<f32>().max(larg_disp - 2.0);
    let altezza_piede = if piede.is_some() { ALTEZZA + 2.0 } else { 0.0 };
    let alt_corpo = (ui.available_height() - ALTEZZA_TESTATA - altezza_piede - 16.0).max(60.0);

    egui::ScrollArea::horizontal().id_salt((id, "h")).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        // testata
        let (r, _) = ui.allocate_exact_size(vec2(tot_w, ALTEZZA_TESTATA), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 0.0, pal().testata);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, pal().bordo2));
        let mut x = r.left();
        for (c, w) in cols.iter().zip(&larghezze) {
            let cella = Rect::from_min_size(pos2(x, r.top()), vec2(*w, ALTEZZA_TESTATA));
            let pc = p.with_clip_rect(cella.intersect(ui.clip_rect()));
            if c.dx {
                testo(&pc, pos2(cella.right() - 4.0, cella.center().y), Align2::RIGHT_CENTER, &c.titolo, pal().testo, true);
            } else {
                testo(&pc, pos2(cella.left() + 4.0, cella.center().y), Align2::LEFT_CENTER, &c.titolo, pal().testo, true);
            }
            p.line_segment([cella.right_top() + vec2(0.0, 3.0), cella.right_bottom() - vec2(0.0, 3.0)], Stroke::new(1.0_f32, pal().bordo));
            x += *w;
        }

        egui::ScrollArea::vertical().id_salt((id, "v")).max_height(alt_corpo).auto_shrink([false, false]).show_rows(ui, ALTEZZA, righe.len(), |ui, range| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for i in range {
                let riga = &righe[i];
                let (r, risp) = ui.allocate_exact_size(vec2(tot_w, ALTEZZA), Sense::click());
                let sfondo = if sel == Some(i) {
                    pal().sel_bg
                } else if let Some(s) = riga.sfondo {
                    s
                } else if risp.hovered() {
                    pal().hover
                } else if i % 2 == 1 {
                    pal().pannello.lerp_to_gamma(pal().testata, 0.55)
                } else {
                    pal().pannello
                };
                let p = ui.painter();
                p.rect_filled(r, 0.0, sfondo);
                p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, pal().traccia));
                let mut x = r.left();
                for (k, (c, w)) in cols.iter().zip(&larghezze).enumerate() {
                    let cella = Rect::from_min_size(pos2(x, r.top()), vec2(*w, ALTEZZA));
                    if let Some(cl) = riga.celle.get(k) {
                        let pc = p.with_clip_rect(cella.intersect(ui.clip_rect()));
                        let colore = cl.colore.unwrap_or(pal().testo);
                        let f = cl.forte || riga.forte;
                        if let Some(sf) = cl.sfondo {
                            let larg_t = larghezza_testo(ui, &cl.t, f);
                            let rc = Rect::from_min_max(pos2((cella.right() - 4.0 - larg_t - 8.0).max(cella.left() + 2.0), cella.top() + 3.0), pos2(cella.right() - 1.0, cella.bottom() - 3.0));
                            pc.rect_filled(rc, 7.0, sf);
                        }
                        if c.dx {
                            testo(&pc, pos2(cella.right() - 4.0, cella.center().y), Align2::RIGHT_CENTER, &cl.t, colore, f);
                        } else {
                            let rientro = if k == 0 { riga.rientro } else { 0.0 };
                            testo(&pc, pos2(cella.left() + 4.0 + rientro, cella.center().y), Align2::LEFT_CENTER, &cl.t, colore, f);
                        }
                    }
                    x += *w;
                }
                if risp.clicked() {
                    esito.clic = Some(i);
                }
                if risp.double_clicked() {
                    esito.doppio = Some(i);
                }
            }
        });

        if let Some(pie) = piede {
            let (r, _) = ui.allocate_exact_size(vec2(tot_w, ALTEZZA + 2.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 0.0, pal().testata);
            p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0_f32, pal().bordo2));
            let mut x = r.left();
            for (k, (c, w)) in cols.iter().zip(&larghezze).enumerate() {
                let cella = Rect::from_min_size(pos2(x, r.top()), vec2(*w, ALTEZZA + 2.0));
                if let Some(cl) = pie.celle.get(k) {
                    let colore = cl.colore.unwrap_or(pal().testo);
                    let pc = p.with_clip_rect(cella.intersect(ui.clip_rect()));
                    if c.dx {
                        testo(&pc, pos2(cella.right() - 4.0, cella.center().y), Align2::RIGHT_CENTER, &cl.t, colore, true);
                    } else {
                        testo(&pc, pos2(cella.left() + 4.0, cella.center().y), Align2::LEFT_CENTER, &cl.t, colore, true);
                    }
                }
                x += *w;
            }
        }
    });
    esito
}

/// Schede a bordo («Dati generali», «Struttura», …).
pub fn schede(ui: &mut Ui, corrente: &mut usize, nomi: &[&str]) {
    let p0 = pal();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
        for (i, n) in nomi.iter().enumerate() {
            let attiva = *corrente == i;
            let colore = if attiva { p0.accento } else { p0.muto };
            let galley = ui.painter().layout_no_wrap(n.to_string(), FontId::proportional(14.0), colore);
            let dim = galley.size() + vec2(24.0, 14.0);
            let (r, risp) = ui.allocate_exact_size(dim, Sense::click());
            let p = ui.painter();
            if risp.hovered() && !attiva {
                p.rect_filled(r.shrink2(vec2(0.0, 2.0)), 6.0, p0.hover);
            }
            p.galley(r.min + vec2(12.0, 7.0), galley, colore);
            if attiva {
                p.rect_filled(egui::Rect::from_min_max(r.left_bottom() + vec2(6.0, -3.0), r.right_bottom() - vec2(6.0, 0.0)), 2.0, p0.accento);
            }
            if risp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *corrente = i;
            }
        }
    });
    let y = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, p0.bordo));
    ui.add_space(6.0);
}

/// Riquadro (scheda) arrotondato per raggruppare i campi di un modulo.
pub fn riquadro(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let p = pal();
    egui::Frame::none().fill(p.pannello).stroke(Stroke::new(1.0_f32, p.bordo)).rounding(egui::Rounding::same(16.0)).inner_margin(egui::Margin::same(16.0)).show(ui, |ui| {
        f(ui);
    });
}

/// Pulsante dell'azione principale di un modulo.
pub fn primario(ui: &mut Ui, t: &str) -> bool {
    let p = pal();
    ui.add(egui::Button::new(RichText::new(t).strong().family(tema::grassetto_famiglia()).color(p.su_accento)).fill(p.accento).rounding(12.0).min_size(vec2(96.0, 32.0))).clicked()
}

/// Pulsante piatto della barra delle azioni: icona colorata + testo.
pub fn azione(ui: &mut Ui, icona: &str, colore: Color32, t: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(13.0), pal().testo);
    let g_icona = ui.painter().layout_no_wrap(icona.to_string(), FontId::proportional(15.0), colore);
    let dim = vec2(g_icona.size().x + galley.size().x + 18.0, 24.0);
    let (r, risp) = ui.allocate_exact_size(dim, Sense::click());
    let p = ui.painter();
    if risp.hovered() {
        p.rect_filled(r, 3.0, pal().hover);
    }
    let y = r.center().y;
    p.galley(pos2(r.left() + 6.0, y - g_icona.size().y / 2.0), g_icona.clone(), colore);
    p.galley(pos2(r.left() + 10.0 + g_icona.size().x, y - galley.size().y / 2.0), galley, pal().testo);
    risp.clicked()
}

/// Barra delle azioni in basso (Nuovo, Elimina, Stampa, Excel…). Va chiamata PRIMA del contenuto.
pub fn barra_azioni(ui: &mut Ui, id: &str, f: impl FnOnce(&mut Ui)) {
    egui::TopBottomPanel::bottom(egui::Id::new(id.to_string()))
        .exact_height(30.0)
        .resizable(false)
        .frame(egui::Frame::none().fill(pal().sfondo).stroke(Stroke::new(1.0_f32, pal().bordo)).inner_margin(egui::Margin::symmetric(6.0, 2.0)))
        .show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                f(ui);
            });
        });
}

/// Pannello di dettaglio sulla destra, con le sue schede. Va chiamato PRIMA dell'elenco.
pub fn pannello_dettaglio(ui: &mut Ui, id: &str, larghezza: f32, f: impl FnOnce(&mut Ui)) {
    egui::SidePanel::right(egui::Id::new(id.to_string()))
        .default_width(larghezza)
        .min_width(320.0)
        .resizable(true)
        .frame(egui::Frame::none().fill(pal().sfondo).stroke(Stroke::new(1.0_f32, pal().bordo)).inner_margin(egui::Margin::same(8.0)))
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical().id_salt((id, "scroll")).auto_shrink([false, false]).show(ui, f);
        });
}

/// Barra dei filtri (ingranaggio a sinistra, «Cerca» a destra).
pub fn barra_filtri(ui: &mut Ui, cerca: Option<&mut String>, f: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.label(RichText::new("⚙").size(15.0).color(Color32::from_rgb(40, 110, 190)));
        f(ui);
        if let Some(c) = cerca {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(c).hint_text("Cerca").desired_width(190.0));
            });
        }
    });
    ui.add_space(2.0);
}

/// Etichetta + campo di testo a tutta larghezza (dentro una Grid a 2 colonne).
pub fn campo_pieno(ui: &mut Ui, etichetta: &str, v: &mut String) {
    ui.label(etichetta);
    let w = ui.available_width().max(120.0);
    ui.add(egui::TextEdit::singleline(v).desired_width(w));
    ui.end_row();
}

/// Etichetta + testo a sola lettura.
pub fn valore(ui: &mut Ui, etichetta: &str, v: &str) {
    ui.label(etichetta);
    ui.label(v);
    ui.end_row();
}

pub fn grid_scheda(id: &str) -> egui::Grid {
    egui::Grid::new(id.to_string()).num_columns(2).spacing([8.0, 6.0]).min_col_width(78.0)
}

/// Salva un elenco come CSV (apribile con Excel).
pub fn esporta_csv(c: &mut Ctx, nome: &str, cols: &[Col], righe: &[Riga]) {
    let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.csv", nome)).save_file() else { return };
    let campo = |s: &str| {
        if s.contains(';') || s.contains('"') || s.contains('\n') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let mut s = String::from("\u{feff}");
    s.push_str(&cols.iter().map(|x| campo(&x.titolo)).collect::<Vec<_>>().join(";"));
    s.push('\n');
    for r in righe {
        s.push_str(&r.celle.iter().map(|x| campo(&x.t)).collect::<Vec<_>>().join(";"));
        s.push('\n');
    }
    match std::fs::write(&p, s) {
        Ok(_) => c.ok("Elenco esportato in CSV (si apre con Excel)"),
        Err(e) => c.err(e.into()),
    }
}

/// Colori delle icone.
pub const BLU: Color32 = Color32::from_rgb(40, 110, 190);
pub const ROSSO_ICONA: Color32 = Color32::from_rgb(210, 50, 40);
pub const VERDE_ICONA: Color32 = Color32::from_rgb(50, 150, 70);
pub const ARANCIO_ICONA: Color32 = Color32::from_rgb(230, 140, 20);
pub const GRIGIO_ICONA: Color32 = Color32::from_rgb(90, 90, 90);

/// Scheda con un valore in evidenza (totali, saldi): si dispone in fila con altre.
pub fn kpi(ui: &mut Ui, larghezza: f32, titolo: &str, valore: &str, colore: Color32, allarme: bool) {
    let p = pal();
    let (sfondo, txt, muto) = if allarme { (colore, Color32::WHITE, Color32::from_rgb(254, 226, 226)) } else { (p.pannello, colore, p.muto) };
    egui::Frame::none().fill(sfondo).stroke(Stroke::new(1.0_f32, if allarme { colore } else { p.bordo })).rounding(egui::Rounding::same(14.0)).inner_margin(egui::Margin::symmetric(14.0, 9.0)).show(ui, |ui| {
        ui.set_width((larghezza - 30.0).max(80.0));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(titolo).size(13.0).color(muto));
            ui.label(RichText::new(valore).size(21.0).family(tema::grassetto_famiglia()).color(txt));
        });
    });
}

/// Fila di schede KPI di uguale larghezza.
pub fn riga_kpi(ui: &mut Ui, voci: &[(&str, String, Color32, bool)]) {
    let n = voci.len().max(1) as f32;
    let w = (ui.available_width() - 10.0 * (n - 1.0)) / n;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (t, v, c, a) in voci {
            kpi(ui, w, t, v, *c, *a);
        }
    });
}

/// Indicatore dei passaggi di una procedura guidata (0 = primo).
pub fn passi(ui: &mut Ui, nomi: &[&str], corrente: usize) {
    let p = pal();
    ui.horizontal(|ui| {
        for (i, n) in nomi.iter().enumerate() {
            let fatto = i < corrente;
            let attivo = i == corrente;
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            let pt = ui.painter();
            pt.circle(r.center(), 12.5, if fatto || attivo { p.accento } else { p.pannello }, Stroke::new(1.5_f32, if fatto || attivo { p.accento } else { p.bordo2 }));
            pt.text(r.center(), Align2::CENTER_CENTER, if fatto { "✓".to_string() } else { (i + 1).to_string() }, FontId::new(13.0, tema::grassetto_famiglia()), if fatto || attivo { p.su_accento } else { p.muto });
            if attivo {
                ui.label(RichText::new(*n).family(tema::grassetto_famiglia()));
            } else {
                ui.label(RichText::new(*n).color(p.muto));
            }
            if i + 1 < nomi.len() {
                ui.label(RichText::new("──").color(if fatto { p.accento } else { p.bordo }));
            }
        }
    });
}

//! Scheda del condominio: dati fiscali, conto corrente ed esercizi non ancora chiusi, a colpo d'occhio.

use super::*;
use egui::{Frame, Margin, Rounding, Stroke};

#[derive(Default)]
pub struct Stato {}

fn riquadro(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let p = pal();
    Frame::none().fill(p.pannello).stroke(Stroke::new(1.0_f32, p.bordo)).rounding(Rounding::same(14.0)).inner_margin(Margin::same(16.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui);
    });
}

fn dato(ui: &mut Ui, etichetta: &str, valore: &str, grande: bool) {
    let p = pal();
    ui.label(RichText::new(etichetta).small().color(p.muto));
    let mut t = RichText::new(if valore.is_empty() { "—" } else { valore }).strong().family(tema::grassetto_famiglia());
    if grande {
        t = t.size(17.0);
    }
    ui.label(t);
    ui.add_space(4.0);
}

pub fn mostra(c: &mut Ctx, _st: &mut Stato, ui: &mut Ui) {
    let p = pal();
    let Ok(condomini) = c.db.elenco_condomini() else { return };
    let Some(k) = condomini.into_iter().find(|k| k.id == c.cond) else { return };
    let esercizi = c.db.elenco_esercizi(c.cond).unwrap_or_default();
    let aperti: Vec<_> = esercizi.iter().filter(|e| e.stato != "chiuso").collect();
    let conti = c.db.elenco_conti_correnti(c.cond).unwrap_or_default();
    let unita = c.db.elenco_unita(c.cond).map(|u| u.len()).unwrap_or(0);
    let da_incassare = c.db.situazione_gestione(c.cond).map(|s| s.crediti_condomini).unwrap_or(0);
    let indirizzo = [k.indirizzo.as_str(), k.citta.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
    let oggi = oggi_iso();
    let mut apri_es = None;
    let mut modifica = false;

    // intestazione colorata
    Frame::none().fill(p.eroe).rounding(Rounding::same(18.0)).inner_margin(Margin::symmetric(24.0, 18.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.columns(2, |col| {
            col[0].vertical(|ui| {
                ui.label(RichText::new("CONDOMINIO ATTIVO").small().color(Color32::WHITE));
                ui.label(RichText::new(&k.nome).strong().family(tema::grassetto_famiglia()).size(28.0).color(Color32::WHITE));
                ui.label(RichText::new(if indirizzo.is_empty() { "indirizzo non indicato" } else { &indirizzo }).color(Color32::WHITE));
            });
            col[1].with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                ui.label(RichText::new("Da incassare").small().color(Color32::WHITE));
                ui.label(RichText::new(format_eur(da_incassare)).strong().family(tema::grassetto_famiglia()).size(26.0).color(Color32::WHITE));
            });
        });
    });
    ui.add_space(14.0);

    ui.columns(2, |col| {
        riquadro(&mut col[0], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Dati del condominio").strong().family(tema::grassetto_famiglia()).size(15.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Modifica").clicked() {
                        modifica = true;
                    }
                });
            });
            ui.add_space(6.0);
            dato(ui, "Codice fiscale", &k.codice_fiscale, true);
            ui.horizontal(|ui| {
                ui.vertical(|ui| dato(ui, "Unità", &unita.to_string(), false));
                ui.add_space(30.0);
                ui.vertical(|ui| dato(ui, "Esercizi non chiusi", &aperti.len().to_string(), false));
            });
        });
        riquadro(&mut col[1], |ui| {
            ui.label(RichText::new(if conti.len() > 1 { "Conti correnti" } else { "Conto corrente" }).strong().family(tema::grassetto_famiglia()).size(15.0));
            ui.add_space(6.0);
            if conti.is_empty() {
                ui.label(RichText::new("Nessun conto corrente registrato.").color(p.muto));
                if ui.small_button("Aggiungi in «Condomìni ed esercizi»").clicked() {
                    modifica = true;
                }
            }
            for (id, nome, iban) in &conti {
                dato(ui, "IBAN", &iban_a_gruppi(iban), true);
                let saldo = c.db.saldo_conto_corrente(*id).unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| dato(ui, "Conto", nome, false));
                    ui.add_space(30.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Saldo").small().color(p.muto));
                        ui.label(RichText::new(format_eur(saldo)).strong().family(tema::grassetto_famiglia()).color(if saldo < 0 { p.rosso } else { p.testo }));
                    });
                });
            }
        });
    });
    ui.add_space(14.0);

    riquadro(ui, |ui| {
        ui.label(RichText::new("Esercizi non ancora chiusi").strong().family(tema::grassetto_famiglia()).size(15.0));
        ui.add_space(4.0);
        if aperti.is_empty() {
            ui.label(RichText::new("Tutti gli esercizi sono chiusi.").color(p.muto));
        }
        for e in &aperti {
            ui.separator();
            let scaduto = e.al < oggi;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(220.0);
                    let attivo = c.esercizio == Some(e.id);
                    ui.label(RichText::new(format!("{}{}", e.nome, if attivo { "   (in uso)" } else { "" })).strong().family(tema::grassetto_famiglia()));
                    ui.label(RichText::new(format!("{} – {}", data_it(&e.dal), data_it(&e.al))).small().color(p.muto));
                });
                let tipo = match e.tipo.as_str() {
                    "straordinario" => "Straordinario",
                    "ausiliario" => "Ausiliario",
                    _ => "Ordinario",
                };
                ui.label(RichText::new(tipo).color(p.muto));
                ui.add_space(20.0);
                let (testo, col) = if scaduto { ("Da chiudere", p.ambra) } else { ("In corso", p.verde) };
                ui.label(RichText::new(testo).strong().family(tema::grassetto_famiglia()).color(col));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Usa questo esercizio").clicked() {
                        apri_es = Some(e.id);
                    }
                    let tot = c.db.totale_preventivo(e.id).unwrap_or(0);
                    ui.label(RichText::new(format_eur(tot)).strong().family(tema::grassetto_famiglia()));
                    ui.label(RichText::new("preventivo").small().color(p.muto));
                });
            });
        }
    });

    if let Some(es) = apri_es {
        *c.app = Some(AzioneApp::Contesto(c.cond, Some(es)));
    } else if modifica {
        *c.app = Some(AzioneApp::Vai(Sezione::Condomini, None));
    }
}

/// IBAN scritto a gruppi di quattro caratteri, più leggibile.
fn iban_a_gruppi(iban: &str) -> String {
    let compatto: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    compatto.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

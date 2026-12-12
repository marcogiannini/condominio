//! Avviso di nuova versione e finestra «Novità» con il pulsante per aggiornare.

use crate::aggiorna::{self, Avanzamento, Esito, Installazione, Novita};
use eframe::egui::{self, Color32, RichText};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

use super::tema::pal;

pub struct Agg {
    attesa: Option<Receiver<Result<Option<Novita>, String>>>,
    pub novita: Option<Novita>,
    pub finestra: bool,
    /// Ricerca chiesta dall'utente: l'esito si mostra anche se non c'è nulla di nuovo.
    manuale: bool,
    pub messaggio: Option<String>,
    corso: Option<Arc<Mutex<Avanzamento>>>,
    inst: Installazione,
}

impl Agg {
    pub fn nuovo() -> Self {
        aggiorna::pulizia();
        let mut a = Agg { attesa: None, novita: None, finestra: false, manuale: false, messaggio: None, corso: None, inst: aggiorna::installazione() };
        a.cerca(false);
        a
    }

    /// Avvia il controllo in secondo piano (non blocca l'interfaccia).
    pub fn cerca(&mut self, manuale: bool) {
        if self.attesa.is_some() {
            return;
        }
        self.manuale = manuale;
        let (tx, rx) = channel();
        self.attesa = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(aggiorna::controlla().map_err(|e| format!("{e:#}")));
        });
    }

    /// Da chiamare a ogni fotogramma: raccoglie l'esito del controllo e chiude l'app a fine aggiornamento.
    pub fn passo(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.attesa {
            match rx.try_recv() {
                Ok(r) => {
                    self.attesa = None;
                    match r {
                        Ok(Some(n)) => {
                            self.novita = Some(n);
                            if self.manuale {
                                self.finestra = true;
                            }
                        }
                        Ok(None) => {
                            if self.manuale {
                                self.messaggio = Some(if aggiorna::versione_corrente().is_some() { "Il programma è già aggiornato all'ultima versione." } else { "Questa è una compilazione locale: il controllo degli aggiornamenti è disattivato.".into() }.to_string());
                            }
                        }
                        Err(e) => {
                            if self.manuale {
                                self.messaggio = Some(format!("Controllo non riuscito: {e}"));
                            }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(300)),
                Err(_) => self.attesa = None,
            }
        }
        if let Some(c) = &self.corso {
            let fine = c.lock().unwrap().fine.clone();
            match fine {
                Some(Esito::Riavvia) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Some(_) => {}
                None => ctx.request_repaint_after(std::time::Duration::from_millis(150)),
            }
        }
    }

    /// Pulsante arancione nell'intestazione, visibile solo se c'è una versione nuova.
    pub fn pulsante(&mut self, ui: &mut egui::Ui) {
        let Some(n) = &self.novita else { return };
        let t = format!("⬇  Aggiornamento disponibile · {}", n.ultima.tag);
        let b = egui::Button::new(RichText::new(t).strong().family(super::tema::grassetto_famiglia()).color(Color32::from_rgb(0x1B, 0x1B, 0x1B))).fill(pal().arancio).rounding(12.0).min_size(egui::vec2(0.0, 34.0));
        if ui.add(b).on_hover_text("Leggi le novità e aggiorna").clicked() {
            self.finestra = true;
        }
    }

    pub fn finestra(&mut self, ctx: &egui::Context) {
        if !self.finestra {
            return;
        }
        let Some(n) = self.novita.clone() else {
            self.finestra = false;
            return;
        };
        let p = pal();
        let mut aperta = true;
        let mut avvia = false;
        let mut pagina = false;
        let occupato = self.corso.as_ref().map(|c| c.lock().unwrap().fine.is_none()).unwrap_or(false);
        egui::Window::new("Nuova versione di Amministrabile").open(&mut aperta).collapsible(false).resizable(true).default_width(560.0).default_height(460.0).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let attuale = aggiorna::versione_corrente().map(|n| format!("versione 1.0.{n}")).unwrap_or_else(|| "compilazione locale".into());
            ui.label(RichText::new(format!("Disponibile la versione {}", n.ultima.tag.trim_start_matches('v'))).size(18.0).strong().family(super::tema::grassetto_famiglia()).color(p.accento));
            ui.label(RichText::new(format!("Stai usando la {attuale}. Ecco cosa c'è di nuovo:").replace("la compilazione", "una compilazione")).color(p.muto));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                for v in &n.elenco {
                    if n.elenco.len() > 1 {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("Versione {}", v.tag.trim_start_matches('v'))).strong().family(super::tema::grassetto_famiglia()));
                    }
                    let mut visto = false;
                    for riga in v.note.lines() {
                        let r = riga.trim();
                        let rientro = (riga.len() - riga.trim_start().len()) as f32 * 6.0;
                        if r.is_empty() || r.starts_with("Versione ") || r == "Novità" || r.starts_with("Setup.exe") {
                            continue;
                        }
                        visto = true;
                        if let Some(t) = r.strip_prefix("- ").or_else(|| r.strip_prefix("* ")) {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(rientro);
                                ui.label(RichText::new(if rientro > 0.0 { "–" } else { "•" }).color(p.arancio));
                                ui.label(t);
                            });
                        } else {
                            ui.label(RichText::new(r.trim_start_matches('#').trim()).strong().family(super::tema::grassetto_famiglia()));
                        }
                    }
                    if !visto {
                        ui.label(RichText::new("Miglioramenti e correzioni.").color(p.muto));
                    }
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.label(RichText::new(aggiorna::descrizione(self.inst)).color(p.muto));
            ui.label(RichText::new("Prima di aggiornare conviene fare un backup da Strumenti › Opzioni e backup.").color(p.muto).size(12.0));
            ui.add_space(6.0);
            if let Some(c) = &self.corso {
                let s = c.lock().unwrap().clone();
                match &s.fine {
                    None => {
                        let f = if s.totale > 0 { s.scaricati as f32 / s.totale as f32 } else { 0.0 };
                        ui.add(egui::ProgressBar::new(f).show_percentage().text(format!("Scarico… {:.1} MB", s.scaricati as f64 / 1e6)));
                    }
                    Some(Esito::Riavvia) => {
                        ui.label(RichText::new("Aggiornamento pronto: il programma si riavvia.").color(Color32::from_rgb(0x2E, 0x8B, 0x57)).strong().family(super::tema::grassetto_famiglia()));
                    }
                    Some(Esito::Manuale(m)) => {
                        ui.label(RichText::new(m).color(Color32::from_rgb(0x2E, 0x8B, 0x57)).strong().family(super::tema::grassetto_famiglia()));
                    }
                    Some(Esito::Errore(e)) => {
                        ui.label(RichText::new(format!("Aggiornamento non riuscito: {e}")).color(Color32::from_rgb(0xC0, 0x39, 0x2B)).strong().family(super::tema::grassetto_famiglia()));
                    }
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!occupato, |ui| {
                    if super::elenco::primario(ui, "Aggiorna ora") {
                        avvia = true;
                    }
                    if ui.button("Più tardi").clicked() {
                        self.finestra = false;
                    }
                    if ui.button("Apri la pagina della release").clicked() {
                        pagina = true;
                    }
                });
            });
        });
        if !aperta && !occupato {
            self.finestra = false;
        }
        if pagina {
            let _ = opener::open(aggiorna::pagina_release(&n.ultima));
        }
        if avvia {
            let stato = Arc::new(Mutex::new(Avanzamento::default()));
            self.corso = Some(stato.clone());
            let v = n.ultima.clone();
            let inst = self.inst;
            std::thread::spawn(move || {
                let esito = aggiorna::applica(&v, inst, &stato).unwrap_or_else(|e| Esito::Errore(format!("{e:#}")));
                stato.lock().unwrap().fine = Some(esito);
            });
        }
    }
}

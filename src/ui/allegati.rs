//! Allegati (immagini e PDF di ricevute, fatture, F24): pulsante «📎» nelle tabelle e pannello per allegare, scansionare, aprire.

use super::elenco::riquadro;
use super::*;
use crate::allegati::{dimensione_leggibile, scansiona, Allegato, Scansione, ESTENSIONI, TIPI_ALLEGATO};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};

type EsitoScan = Result<Scansione, String>;

#[derive(Default)]
pub struct Stato {
    /// Registrazione di cui si vedono gli allegati: (entità, id, titolo).
    pub aperto: Option<(&'static str, i64, String)>,
    tipo: String,
    note: String,
    scan: Option<(Receiver<EsitoScan>, &'static str, i64, String)>,
    /// Pagine già scansionate, in attesa di essere riunite in un PDF.
    pagine: Vec<Vec<u8>>,
}

impl Stato {
    /// Apre il pannello per una registrazione (con il tipo di documento più probabile).
    pub fn apri(&mut self, entita: &'static str, id: i64, titolo: &str) {
        self.tipo = tipo_predefinito(entita).to_string();
        if !matches!(&self.aperto, Some((e, i, _)) if *e == entita && *i == id) {
            self.pagine.clear();
        }
        self.aperto = Some((entita, id, titolo.to_string()));
    }
}

fn tipo_predefinito(entita: &str) -> &'static str {
    match entita {
        "fattura" => "fattura",
        "f24" => "f24",
        "incasso" => "ricevuta",
        _ => "ricevuta",
    }
}

/// Pulsante «📎 n» da mettere in una riga di tabella.
pub fn pulsante(ui: &mut Ui, st: &mut Stato, conteggi: &HashMap<i64, i64>, entita: &'static str, id: i64, titolo: &str) {
    let n = conteggi.get(&id).copied().unwrap_or(0);
    let t = if n > 0 { format!("📎 {n}") } else { "📎".to_string() };
    let attivo = matches!(&st.aperto, Some((e, i, _)) if *e == entita && *i == id);
    let mut b = egui::Button::new(RichText::new(t).size(12.5)).small();
    if attivo {
        b = b.fill(pal().sel_bg);
    }
    if ui.add(b).on_hover_text(if n > 0 { "Vedi gli allegati o aggiungine" } else { "Allega ricevute, fatture o F24 (file o scanner)" }).clicked() {
        if attivo {
            st.aperto = None;
        } else {
            st.apri(entita, id, titolo);
        }
    }
}

fn icona(a: &Allegato) -> &'static str {
    if a.nome_file.to_lowercase().ends_with(".pdf") {
        "📄"
    } else {
        "🖼"
    }
}

/// Pannello degli allegati della registrazione aperta (da disegnare sotto la tabella).
pub fn pannello(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, ammessi: &[&str]) {
    // risultato di una scansione terminata
    let mut finita = None;
    if let Some((rx, ent, id, _)) = &st.scan {
        match rx.try_recv() {
            Ok(r) => finita = Some((r, *ent, *id)),
            Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)),
            Err(_) => finita = Some((Err("Scansione interrotta".to_string()), "", 0)),
        }
    }
    if let Some((r, _, _)) = finita {
        st.scan = None;
        match r {
            Ok(Scansione::Immagine(dati, _)) => {
                st.pagine.push(dati);
                c.ok(&format!("Pagina {} acquisita: aggiungine un'altra oppure crea il PDF", st.pagine.len()));
            }
            Ok(Scansione::Annullata) => c.errore("Scansione annullata: nessuna immagine acquisita"),
            Err(e) => c.errore(&e),
        }
    }

    let Some((ent, id, titolo)) = st.aperto.clone() else { return };
    if !ammessi.contains(&ent) {
        return;
    }
    ui.add_space(8.0);
    let mut chiudi = false;
    let mut da_allegare: Vec<std::path::PathBuf> = vec![];
    let mut avvia_scan = false;
    let mut crea_pdf = false;
    riquadro(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("📎 Allegati – {titolo}")).strong().family(tema::grassetto_famiglia()).size(15.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Chiudi").clicked() {
                    chiudi = true;
                }
            });
        });
        let elenco = c.db.elenco_allegati(c.cond, ent, id).unwrap_or_default();
        if elenco.is_empty() {
            ui.label(RichText::new("Nessun allegato: allega la ricevuta di pagamento, la fattura o l'F24, oppure scansionali.").color(pal().muto));
        }
        for a in &elenco {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icona(a)).size(16.0));
                ui.label(RichText::new(&a.nome_file).strong().family(tema::grassetto_famiglia()));
                ui.label(RichText::new(format!("{} · {} · {}{}", a.tipo, dimensione_leggibile(a.dimensione), a.creato_il, if a.origine == "scanner" { " · da scanner" } else { "" })).color(pal().muto).size(12.0));
                if !a.note.is_empty() {
                    ui.label(RichText::new(format!("«{}»", a.note)).italics().size(12.0));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if mini(ui, "Elimina") {
                        c.chiedi(&format!("Eliminare l'allegato «{}»?", a.nome_file), Azione::EliminaAllegato(a.id));
                    }
                    if mini(ui, "Salva con nome…") {
                        if let Some(dest) = rfd::FileDialog::new().set_file_name(&a.nome_file).save_file() {
                            let r = std::fs::copy(&a.percorso, &dest).map(|_| ()).map_err(|e| anyhow::anyhow!("{e}"));
                            c.esito(r, "Allegato salvato");
                        }
                    }
                    if mini(ui, "Apri") {
                        if let Err(e) = opener::open(&a.percorso) {
                            c.errore(&format!("Impossibile aprire il file: {e}"));
                        }
                    }
                });
            });
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Tipo");
            if st.tipo.is_empty() {
                st.tipo = tipo_predefinito(ent).to_string();
            }
            scegli_str(ui, "all_tipo", &mut st.tipo, &TIPI_ALLEGATO);
            ui.label("Nota");
            ui.add(egui::TextEdit::singleline(&mut st.note).desired_width(220.0).hint_text("facoltativa"));
            if super::elenco::primario(ui, "📎 Allega file…") {
                if let Some(v) = rfd::FileDialog::new().add_filter("PDF e immagini", &ESTENSIONI).set_title("Scegli ricevute, fatture o F24").pick_files() {
                    da_allegare.extend(v);
                }
            }
            let scansione_in_corso = st.scan.is_some();
            if ui.add_enabled(!scansione_in_corso, egui::Button::new(if scansione_in_corso { "Scansione in corso…" } else if st.pagine.is_empty() { "Scansiona da scanner" } else { "Scansiona un'altra pagina" }).rounding(12.0).min_size(egui::vec2(0.0, 32.0))).on_hover_text("Acquisisce una pagina dallo scanner collegato").clicked() {
                avvia_scan = true;
            }
            if cfg!(target_os = "macos") && ui.button("Apri Cattura Immagine").clicked() {
                let _ = std::process::Command::new("open").args(["-a", "Image Capture"]).spawn();
            }
        });
        if !st.pagine.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("📑 {} {} acquisite", st.pagine.len(), if st.pagine.len() == 1 { "pagina" } else { "pagine" })).strong().family(tema::grassetto_famiglia()));
                if super::elenco::primario(ui, "Crea PDF e allega") {
                    crea_pdf = true;
                }
                if ui.button("Scarta le pagine").clicked() {
                    st.pagine.clear();
                }
            });
        }
        ui.label(RichText::new("Puoi anche trascinare qui i file dal computer. Formati: PDF, JPG, PNG, TIFF, WebP, GIF, BMP (max 40 MB).").size(12.0).color(pal().muto));
    });

    // file trascinati sulla finestra
    let rilasciati: Vec<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    da_allegare.extend(rilasciati);

    if chiudi {
        st.aperto = None;
    }
    for p in da_allegare {
        let tipo = if st.tipo.is_empty() { tipo_predefinito(ent).to_string() } else { st.tipo.clone() };
        let r = c.db.aggiungi_allegato_file(c.cond, ent, id, &tipo, &p, &st.note);
        if c.esito(r, "Allegato aggiunto").is_some() {
            st.note.clear();
        }
    }
    if crea_pdf {
        let tipo = if st.tipo.is_empty() { tipo_predefinito(ent).to_string() } else { st.tipo.clone() };
        let nome = format!("scansione_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S"));
        let r = crate::allegati::pdf_da_immagini(&st.pagine).and_then(|pdf| c.db.aggiungi_allegato_bytes(c.cond, ent, id, &tipo, &nome, &pdf, &st.note, "scanner"));
        if c.esito(r, "Scansione allegata come PDF").is_some() {
            st.pagine.clear();
            st.note.clear();
        }
    }
    if avvia_scan {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(scansiona().map_err(|e| format!("{e:#}")));
        });
        st.scan = Some((rx, ent, id, titolo));
    }
}

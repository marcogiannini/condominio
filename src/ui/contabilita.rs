use super::elenco::*;
use super::*;
use crate::movimenti::{nome_origine, Movimento};

pub struct Stato {
    tab: usize,
    all: super::allegati::Stato,
    cc_nome: String,
    cc_iban: String,
    g_da: Option<i64>,
    g_a: Option<i64>,
    g_importo: String,
    g_data: String,
    g_descr: String,
    // filtri movimenti
    f_conto: Option<i64>,
    dal: String,
    al: String,
    // movimento manuale
    m_conto: Option<i64>,
    m_data: String,
    m_descr: String,
    m_importo: String,
    m_entrata: bool,
    m_voce: Option<i64>,
    m_sotto: Option<i64>,
    m_forn: Option<i64>,
    m_numero: String,
    m_pagata: bool,
    m_rit: bool,
    m_base: String,
    m_perc: String,
    cache: Cache<Vec<Movimento>>,
    sel: Option<usize>,
    nuovo: bool,
    cerca: String,
}

impl Default for Stato {
    fn default() -> Self {
        Stato {
            tab: 0,
            cc_nome: String::new(),
            cc_iban: String::new(),
            g_da: None,
            g_a: None,
            g_importo: String::new(),
            g_data: data_it(&oggi_iso()),
            g_descr: String::new(),
            f_conto: None,
            dal: String::new(),
            al: String::new(),
            m_conto: None,
            m_data: data_it(&oggi_iso()),
            m_descr: String::new(),
            m_importo: String::new(),
            m_entrata: false,
            m_voce: None,
            m_sotto: None,
            m_forn: None,
            m_numero: String::new(),
            m_pagata: true,
            m_rit: false,
            m_base: String::new(),
            m_perc: "4".into(),
            cache: Cache::default(),
            sel: None,
            all: Default::default(),
            nuovo: false,
            cerca: String::new(),
        }
    }
}


pub fn mostra(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    if c.schede {
        titolo(ui, "Conti e Movimenti di gestione");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.tab, 0, "Conti correnti");
            ui.selectable_value(&mut st.tab, 1, "Movimenti");
        });
        ui.separator();
    }
    match st.tab {
        0 => {
            if !c.schede {
                ui.add_space(4.0);
            }
            conti(c, st, ui)
        }
        _ => movimenti(c, st, ui),
    }
}

fn conti(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    egui::Grid::new("g_cc").num_columns(2).show(ui, |ui| {
        campo(ui, "Nome conto *", &mut st.cc_nome);
        campo(ui, "IBAN", &mut st.cc_iban);
    });
    if elenco::primario(ui, "Aggiungi conto corrente") {
        let r = c.db.crea_conto_corrente(c.cond, &st.cc_nome, &st.cc_iban);
        if c.esito(r, "Conto corrente creato").is_some() {
            st.cc_nome.clear();
            st.cc_iban.clear();
        }
    }
    ui.separator();
    let elenco = c.db.elenco_conti_correnti(c.cond).unwrap_or_default();
    egui::Grid::new("t_cc").striped(true).num_columns(3).show(ui, |ui| {
        for h in ["Conto", "IBAN", "Saldo"] {
            ui.strong(h);
        }
        ui.end_row();
        for (id, nome, iban) in &elenco {
            ui.label(nome);
            ui.label(iban);
            eur_colorato(ui, c.db.saldo_conto_corrente(*id).unwrap_or(0));
            ui.end_row();
        }
    });
    ui.label(RichText::new("Per caricare il saldo di partenza registra un movimento manuale di entrata («Saldo iniziale»).").small());
    if elenco.len() >= 2 {
        ui.separator();
        ui.label(RichText::new("Giroconto tra conti").strong().family(tema::grassetto_famiglia()));
        let voci: Vec<(i64, String)> = elenco.iter().map(|(i, n, _)| (*i, n.clone())).collect();
        egui::Grid::new("g_giro").num_columns(2).show(ui, |ui| {
            ui.label("Da");
            scegli(ui, "giro_da", &mut st.g_da, &voci, "");
            ui.end_row();
            ui.label("A");
            scegli(ui, "giro_a", &mut st.g_a, &voci, "");
            ui.end_row();
            campo(ui, "Importo (€)", &mut st.g_importo);
            campo(ui, "Data", &mut st.g_data);
            campo(ui, "Causale", &mut st.g_descr);
        });
        if ui.button("Esegui giroconto").clicked() {
            match (st.g_da, st.g_a, parse_eur(&st.g_importo), data_iso(&st.g_data)) {
                (Some(da), Some(a), Some(imp), Some(d)) => {
                    let r = c.db.giroconto(c.cond, da, a, imp, &d, &st.g_descr);
                    if c.esito(r, "Giroconto registrato").is_some() {
                        st.g_importo.clear();
                    }
                }
                _ => c.errore("Controlla conti, importo e data"),
            }
        }
    }
}

const COLONNE_MOV: [Col; 5] = [col("Data", 90.0), col("Descrizione", 0.0), col_dx("Importo", 110.0), col("Tipo", 150.0), col("Conto", 170.0)];

fn movimenti(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    let conti: Vec<(i64, String)> = c.db.elenco_conti_correnti(c.cond).unwrap_or_default().into_iter().map(|(i, n, _)| (i, n)).collect();
    if conti.is_empty() {
        ui.add_space(10.0);
        ui.colored_label(ARANCIO, "Crea prima un conto corrente (Condomìni → Conti correnti).");
        return;
    }
    if st.m_conto.is_none() {
        st.m_conto = conti.first().map(|x| x.0);
    }
    let dal = data_iso(&st.dal);
    let al = data_iso(&st.al);
    let (db, cond, fc) = (c.db, c.cond, st.f_conto);
    let chiave = format!("{:?}|{:?}|{:?}", fc, dal, al);
    let tutti: Vec<Movimento> = st.cache.get(*c.rev, &chiave, || db.elenco_movimenti(cond, fc, dal.as_deref(), al.as_deref()).unwrap_or_default()).clone();
    let f = st.cerca.to_lowercase();
    let movs: Vec<&Movimento> = tutti.iter().filter(|m| f.is_empty() || m.descrizione.to_lowercase().contains(&f) || m.conto.to_lowercase().contains(&f)).collect();
    let (entrate, uscite) = c.db.riepilogo_cassa(c.cond, dal.as_deref(), al.as_deref()).unwrap_or((0, 0));
    let grigio = pal().muto;
    let righe: Vec<Riga> = movs
        .iter()
        .map(|m| {
            let spento = m.stornato || m.storno_di.is_some();
            let t = |s: String| -> Cella {
                if spento {
                    colorata(s, grigio)
                } else {
                    s.into()
                }
            };
            let descr = if m.stornato { format!("{} (stornato)", m.descrizione) } else { m.descrizione.clone() };
            let imp = if spento { colorata(format_eur(m.importo), grigio) } else { cella_eur(m.importo) };
            Riga::new(vec![t(data_it(&m.data)), t(descr), imp, t(nome_origine(&m.origine).to_string()), t(m.conto.clone())])
        })
        .collect();
    let piede = Riga::new(vec![
        forte(""),
        forte(format!("Totale ({} movimenti)   Entrate {} · Uscite {}", movs.len(), format_eur(entrate), format_eur(uscite))),
        if entrate - uscite < 0 { colorata(format_eur(entrate - uscite), ROSSO) } else { forte(format_eur(entrate - uscite)) },
    ]);
    if st.sel.map(|i| i >= righe.len()).unwrap_or(false) {
        st.sel = None;
    }
    let scelto: Option<&Movimento> = st.sel.and_then(|i| movs.get(i).copied());

    barra_azioni(ui, "az_mov", |ui| {
        if azione(ui, "📄", BLU, "Nuovo") {
            st.nuovo = true;
        }
        if azione(ui, "↩", ROSSO_ICONA, "Storna") {
            match scelto {
                Some(m) if !m.stornato && m.storno_di.is_none() => c.chiedi(&format!("Stornare il movimento «{}» di {}?", m.descrizione, format_eur(m.importo)), Azione::StornaMovimento(m.id)),
                Some(_) => c.errore("Il movimento è già uno storno o è già stato stornato"),
                None => c.errore("Seleziona un movimento"),
            }
        }
        if azione(ui, "📎", BLU, "Allegati") {
            match scelto {
                Some(m) => st.all.apri("movimento", m.id, &format!("Movimento del {} – {}", data_it(&m.data), m.descrizione)),
                None => c.errore("Seleziona un movimento a cui allegare ricevute o documenti"),
            }
        }
        if azione(ui, "📗", VERDE_ICONA, "Excel") {
            esporta_csv(c, "movimenti", &COLONNE_MOV, &righe);
        }
        if azione(ui, "📥", ARANCIO_ICONA, "Importa fatture") {
            *c.app = Some(AzioneApp::Vai(Sezione::Fornitori, Some(1)));
        }
        if azione(ui, "🔔", ARANCIO_ICONA, "Scadenze fornitori") {
            *c.app = Some(AzioneApp::Vai(Sezione::Agenda, None));
        }
    });

    // finestra «nuovo movimento»
    if st.nuovo {
        let mut aperta = true;
        let tutte: Vec<crate::preventivo::VoceSpesa> = c.esercizio.map(|es| c.db.elenco_voci(es).unwrap_or_default()).unwrap_or_default();
        let conti_spesa: Vec<(i64, String)> = tutte.iter().filter(|v| v.parent_id.is_none()).map(|v| (v.id, format!("{} {}", v.codice, v.descrizione))).collect();
        let sotto: Vec<(i64, String)> = tutte.iter().filter(|v| v.parent_id.is_some() && v.parent_id == st.m_voce).map(|v| (v.id, format!("{} {}", v.codice, v.descrizione))).collect();
        let fornitori = c.db.elenco_fornitori(c.cond).unwrap_or_default();
        let forn_el: Vec<(i64, String)> = fornitori.iter().map(|f| (f.id, f.ragione_sociale.clone())).collect();
        egui::Window::new("Nuovo movimento di gestione").open(&mut aperta).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
            ui.label(RichText::new("Spese a fornitori, ritenute, interessi, spese bancarie, saldo iniziale…").small().weak());
            let importo = parse_eur(&st.m_importo).unwrap_or(0);
            egui::Grid::new("g_mov").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Tipo");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut st.m_entrata, true, "Entrata");
                    ui.selectable_value(&mut st.m_entrata, false, "Uscita (spesa)");
                });
                ui.end_row();
                campo(ui, "Data (GG/MM/AAAA)", &mut st.m_data);
                ui.label("Conto di spesa");
                let prima = st.m_voce;
                scegli(ui, "mov_voce", &mut st.m_voce, &conti_spesa, "(nessuno)");
                if prima != st.m_voce {
                    st.m_sotto = None;
                }
                ui.end_row();
                ui.label("Sottoconto");
                if sotto.is_empty() {
                    ui.label(RichText::new(if st.m_voce.is_some() { "(il conto non ha sottoconti)" } else { "(scegli prima il conto)" }).weak());
                } else {
                    scegli(ui, "mov_sotto", &mut st.m_sotto, &sotto, "(nessuno)");
                }
                ui.end_row();
                if !st.m_entrata {
                    ui.label("Fornitore");
                    scegli(ui, "mov_forn", &mut st.m_forn, &forn_el, "(nessuno)");
                    ui.end_row();
                    if st.m_forn.is_some() {
                        campo(ui, "N. documento / fattura", &mut st.m_numero);
                    }
                }
                campo(ui, "Descrizione *", &mut st.m_descr);
                campo(ui, "Importo totale (€)", &mut st.m_importo);
                ui.label(if st.m_entrata { "Incassato sul conto" } else { "Pagamento dal conto" });
                scegli(ui, "mov_cc", &mut st.m_conto, &conti, "");
                ui.end_row();
            });
            let con_forn = !st.m_entrata && st.m_forn.is_some();
            if con_forn {
                ui.checkbox(&mut st.m_pagata, "Già pagata (esce dal conto alla data indicata)");
                ui.checkbox(&mut st.m_rit, "Aggiungi ritenuta d'acconto");
                if st.m_rit {
                    // regime del fornitore come proposta
                    if st.m_base.is_empty() {
                        st.m_base = st.m_importo.clone();
                    }
                    if let Some(f) = fornitori.iter().find(|f| Some(f.id) == st.m_forn) {
                        if ui.small_button(format!("Usa il regime del fornitore ({})", f.regime_ritenuta)).clicked() {
                            st.m_perc = match f.regime_ritenuta.as_str() {
                                "appalti4" => "4".into(),
                                "professionista20" => "20".into(),
                                _ => "0".into(),
                            };
                        }
                    }
                    egui::Grid::new("g_rit").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        campo(ui, "Base imponibile (€)", &mut st.m_base);
                        campo(ui, "Aliquota ritenuta (%)", &mut st.m_perc);
                    });
                    let base = parse_eur(&st.m_base).unwrap_or(0);
                    let perc: f64 = st.m_perc.replace(',', ".").trim().parse().unwrap_or(0.0);
                    let rit = ((base as f64) * perc / 100.0).round() as i64;
                    ui.label(format!("Ritenuta {}  ·  Netto al fornitore {}  ·  Da versare con F24 il 16 del mese successivo", format_eur(rit), format_eur(importo - rit)));
                }
            }
            if elenco::primario(ui, "Registra movimento") {
                let voce = st.m_sotto.or(st.m_voce);
                match (st.m_conto, parse_eur(&st.m_importo), data_iso(&st.m_data)) {
                    (Some(cc), Some(imp), Some(d)) if imp > 0 => {
                        if con_forn {
                            // spesa a fornitore: fattura (con eventuale ritenuta) ed, se pagata, uscita dal conto
                            let (Some(es), Some(forn)) = (c.esercizio, st.m_forn) else {
                                c.errore("Serve un esercizio aperto e un fornitore");
                                return;
                            };
                            let base = if st.m_rit { parse_eur(&st.m_base).unwrap_or(imp) } else { imp };
                            let base = base.min(imp).max(1);
                            let numero = if st.m_numero.trim().is_empty() { format!("s.n. {}", chrono::Local::now().format("%d%m%Y%H%M%S")) } else { st.m_numero.trim().to_string() };
                            let n = crate::fornitori::NuovaFattura {
                                condominio_id: c.cond,
                                esercizio_id: es,
                                fornitore_id: forn,
                                voce_id: voce,
                                numero,
                                data: d.clone(),
                                descrizione: st.m_descr.trim().to_string(),
                                imponibile: base,
                                iva: imp - base,
                            };
                            let rit = if st.m_rit {
                                let perc: f64 = st.m_perc.replace(',', ".").trim().parse().unwrap_or(0.0);
                                Some(((base as f64) * perc / 100.0).round() as i64)
                            } else {
                                Some(0)
                            };
                            let r = c.db.registra_fattura_con_ritenuta(&n, rit);
                            if let Some(id) = c.esito(r, "Spesa registrata") {
                                if st.m_pagata {
                                    let r = c.db.paga_fattura(id, &d, cc);
                                    c.esito(r, "Spesa pagata");
                                }
                                st.m_descr.clear();
                                st.m_importo.clear();
                                st.m_numero.clear();
                                st.m_base.clear();
                                st.m_rit = false;
                                st.nuovo = false;
                            }
                        } else {
                            let r = c.db.registra_movimento_manuale(c.cond, cc, &d, &st.m_descr, if st.m_entrata { imp } else { -imp }, voce);
                            if c.esito(r, "Movimento registrato").is_some() {
                                st.m_descr.clear();
                                st.m_importo.clear();
                                st.nuovo = false;
                            }
                        }
                    }
                    _ => c.errore("Controlla conto, data e importo (positivo)"),
                }
            }
        });
        if !aperta {
            st.nuovo = false;
        }
    }

    barra_filtri(ui, Some(&mut st.cerca), |ui| {
        ui.label("Conto");
        scegli(ui, "mov_f_cc", &mut st.f_conto, &conti, "Tutti");
        ui.label("Dal");
        ui.add(egui::TextEdit::singleline(&mut st.dal).hint_text("GG/MM/AAAA").desired_width(90.0));
        ui.label("Al");
        ui.add(egui::TextEdit::singleline(&mut st.al).hint_text("GG/MM/AAAA").desired_width(90.0));
    });
    match c.db.verifica_movimenti(c.cond) {
        Ok(v) if v.is_empty() => {}
        Ok(v) => {
            for m in v {
                ui.colored_label(ROSSO, m);
            }
        }
        Err(e) => {
            ui.colored_label(ROSSO, e.to_string());
        }
    }
    let esito = elenco(ui, "t_mov", &COLONNE_MOV, &righe, st.sel, Some(&piede));
    if let Some(i) = esito.clic {
        st.sel = Some(i);
    }
    super::allegati::pannello(c, &mut st.all, ui, &["movimento"]);
}

#[allow(dead_code)]
impl Stato {
    pub fn imposta_tab(&mut self, t: usize) {
        self.tab = t;
    }
}

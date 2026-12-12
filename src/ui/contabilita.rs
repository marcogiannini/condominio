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
    m_confatt: bool,
    m_data_fatt: String,
    m_data_pag: String,
    m_base_netto: bool,
    m_agev: bool,
    m_iva: String,
    m_rperc: String,
    m_cassa: String,
    m_esenti: String,
    m_multi: bool,
    m_righe: Vec<(String, String)>,
    m_rit_pagata: bool,
    m_rit_data: String,
    m_rit_int: String,
    m_rit_diff: String,
    m_rit_rif: String,
    m_rit_cc: Option<i64>,
    m_tab_rit: usize,
    m_cod_trib: String,
    m_periodo: String,
    m_causale: String,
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
            m_confatt: true,
            m_data_fatt: data_it(&oggi_iso()),
            m_data_pag: data_it(&oggi_iso()),
            m_base_netto: true,
            m_agev: false,
            m_iva: "22".into(),
            m_rperc: "20".into(),
            m_cassa: String::new(),
            m_esenti: String::new(),
            m_multi: false,
            m_righe: vec![("22".into(), String::new()), ("10".into(), String::new()), ("4".into(), String::new())],
            m_rit_pagata: false,
            m_rit_data: data_it(&oggi_iso()),
            m_rit_int: String::new(),
            m_rit_diff: String::new(),
            m_rit_rif: String::new(),
            m_rit_cc: None,
            m_tab_rit: 0,
            m_cod_trib: String::new(),
            m_periodo: String::new(),
            m_causale: String::new(),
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
    // ritenuta d'acconto delle fatture pagate: sotto il movimento compare la riga «Erario»
    let ritenute: std::collections::HashMap<i64, Cents> = c.db.elenco_fatture(c.cond, None).unwrap_or_default().into_iter().filter(|f| f.ritenuta > 0).map(|f| (f.id, f.ritenuta)).collect();
    let mut righe: Vec<Riga> = vec![];
    let mut mappa: Vec<usize> = vec![]; // riga della tabella -> movimento
    for (k, m) in movs.iter().enumerate() {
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
        righe.push(Riga::new(vec![t(data_it(&m.data)), t(descr), imp, t(nome_origine(&m.origine).to_string()), t(m.conto.clone())]));
        mappa.push(k);
        if !spento && m.origine == "pagamento_fattura" {
            if let Some(rit) = m.origine_id.and_then(|f| ritenute.get(&f)) {
                righe.push(Riga::new(vec![colorata("", grigio), colorata("      Erario – ritenuta d'acconto da versare", grigio), colorata(format_eur(-*rit), grigio), colorata("Ritenuta", grigio), colorata("(F24)", grigio)]));
                mappa.push(k);
            }
        }
    }
    let piede = Riga::new(vec![
        forte(""),
        forte(format!("Totale ({} movimenti)   Entrate {} · Uscite {}", movs.len(), format_eur(entrate), format_eur(uscite))),
        if entrate - uscite < 0 { colorata(format_eur(entrate - uscite), ROSSO) } else { forte(format_eur(entrate - uscite)) },
    ]);
    if st.sel.map(|i| i >= righe.len()).unwrap_or(false) {
        st.sel = None;
    }
    let scelto: Option<&Movimento> = st.sel.and_then(|i| mappa.get(i)).and_then(|k| movs.get(*k).copied());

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
            let alt = (ui.ctx().screen_rect().height() - 150.0).max(300.0);
            egui::ScrollArea::vertical().max_height(alt).auto_shrink([true, true]).show(ui, |ui| {
            ui.label(RichText::new("Spese a fornitori, ritenute, interessi, spese bancarie, saldo iniziale…").small().weak());
            let importo = parse_eur(&st.m_importo).unwrap_or(0);
            let con_forn = !st.m_entrata && st.m_forn.is_some();
            egui::Grid::new("g_mov").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Tipo");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut st.m_entrata, true, "Entrata");
                    ui.selectable_value(&mut st.m_entrata, false, "Uscita (spesa)");
                });
                ui.end_row();
                campo(ui, "Data di competenza", &mut st.m_data);
                if con_forn {
                    ui.label("Fattura");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut st.m_confatt, "con fattura del");
                        ui.add_enabled(st.m_confatt, egui::TextEdit::singleline(&mut st.m_data_fatt).desired_width(90.0));
                    });
                    ui.end_row();
                    ui.label("Pagamento");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut st.m_pagata, "pagata il");
                        ui.add_enabled(st.m_pagata, egui::TextEdit::singleline(&mut st.m_data_pag).desired_width(90.0));
                    });
                    ui.end_row();
                }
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
                    if con_forn && st.m_confatt {
                        campo(ui, "N. documento / fattura", &mut st.m_numero);
                    }
                }
                campo(ui, "Causale *", &mut st.m_descr);
                let etichetta = if con_forn && st.m_rit { if st.m_base_netto { "Netto a pagare (€)" } else { "Totale documento (€)" } } else { "Importo (€)" };
                campo(ui, etichetta, &mut st.m_importo);
                ui.label(if st.m_entrata { "Incassato sul conto" } else { "Pagamento dal conto" });
                scegli(ui, "mov_cc", &mut st.m_conto, &conti, "");
                ui.end_row();
            });
            let mut calc: Option<crate::fornitori::CalcoloFattura> = None;
            if con_forn {
                ui.checkbox(&mut st.m_rit, "Aggiungi ritenuta d'acconto");
                if st.m_rit {
                    if let Some(f) = fornitori.iter().find(|f| Some(f.id) == st.m_forn) {
                        if ui.small_button(format!("Proponi i dati del fornitore ({})", match f.regime_ritenuta.as_str() { "appalti4" => "ritenuta 4%", "professionista20" => "ritenuta 20%", _ => "nessuna ritenuta" })).clicked() {
                            st.m_rperc = match f.regime_ritenuta.as_str() {
                                "appalti4" => "4".into(),
                                "professionista20" => "20".into(),
                                _ => "0".into(),
                            };
                        }
                    }
                    elenco::riquadro(ui, |ui| {
                        ui.label(RichText::new("Calcolo ritenuta d'acconto").family(tema::grassetto_famiglia()));
                        ui.label(RichText::new("Base di partenza").small().color(pal().muto));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut st.m_base_netto, true, "Netto a pagare");
                            ui.selectable_value(&mut st.m_base_netto, false, "Totale documento");
                        });
                        ui.checkbox(&mut st.m_agev, "Fornitore in regime agevolato (forfettario): senza IVA e senza ritenuta");
                        ui.add_enabled_ui(!st.m_agev, |ui| {
                            egui::Grid::new("g_rit").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                ui.label("Aliquota IVA in fattura (%)");
                                egui::ComboBox::from_id_salt("rit_iva").selected_text(format!("{}%", st.m_iva)).show_ui(ui, |ui| {
                                    for v in ["0", "4", "5", "10", "22"] {
                                        ui.selectable_value(&mut st.m_iva, v.to_string(), format!("{}%", v));
                                    }
                                });
                                ui.end_row();
                                ui.label("Aliquota ritenuta d'acconto (%)");
                                egui::ComboBox::from_id_salt("rit_perc").selected_text(format!("{}%", st.m_rperc)).show_ui(ui, |ui| {
                                    for v in ["0", "4", "10", "20", "23"] {
                                        ui.selectable_value(&mut st.m_rperc, v.to_string(), format!("{}%", v));
                                    }
                                });
                                ui.end_row();
                                campo(ui, "Cassa professionale esclusa da ritenuta (€)", &mut st.m_cassa);
                                campo(ui, "Redditi esenti, es. spese anticipate (€)", &mut st.m_esenti);
                            });
                        });
                        ui.checkbox(&mut st.m_multi, "In fattura vengono applicate più aliquote IVA");
                        if st.m_multi && !st.m_agev {
                            egui::Grid::new("g_multi").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                ui.strong("Aliquota IVA");
                                ui.strong("Imponibile (€)");
                                ui.end_row();
                                for (i, (aliq, imp)) in st.m_righe.iter_mut().enumerate() {
                                    egui::ComboBox::from_id_salt(("multi_iva", i)).selected_text(format!("{}%", aliq)).show_ui(ui, |ui| {
                                        for v in ["0", "4", "5", "10", "22"] {
                                            ui.selectable_value(aliq, v.to_string(), format!("{}%", v));
                                        }
                                    });
                                    ui.add(egui::TextEdit::singleline(imp).desired_width(110.0));
                                    ui.end_row();
                                }
                            });
                            ui.label(RichText::new("Il totale del documento si ricava dalle righe: l'importo indicato sopra non viene usato.").small().color(pal().muto));
                        }
                        let iva: f64 = st.m_iva.replace(',', ".").trim().parse().unwrap_or(22.0);
                        let rp: f64 = st.m_rperc.replace(',', ".").trim().parse().unwrap_or(0.0);
                        let base = if st.m_base_netto { crate::fornitori::BaseCalcolo::Netto } else { crate::fornitori::BaseCalcolo::Totale };
                        let cassa = parse_eur(&st.m_cassa).unwrap_or(0);
                        let esenti = parse_eur(&st.m_esenti).unwrap_or(0);
                        let r = if st.m_multi {
                            let righe: Vec<(f64, Cents)> = st.m_righe.iter().filter_map(|(a, i)| parse_eur(i).filter(|x| *x > 0).map(|x| (a.parse::<f64>().unwrap_or(0.0), x))).collect();
                            crate::fornitori::calcola_fattura_multi(&righe, rp, cassa, esenti, st.m_agev)
                        } else {
                            crate::fornitori::calcola_fattura(base, importo, iva, rp, cassa, esenti, st.m_agev)
                        };
                        ui.separator();
                        for (k, v) in [("Totale documento", r.totale), ("Imponibile IVA", r.imponibile), ("IVA", r.iva), ("Base della ritenuta", r.base_ritenuta), ("Ritenuta d'acconto (da versare all'Erario)", r.ritenuta), ("Netto a pagare al fornitore", r.netto)] {
                            ui.horizontal(|ui| {
                                ui.label(k);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(format_eur(v)).family(tema::grassetto_famiglia())));
                            });
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut st.m_tab_rit, 0, "Ritenuta d'acconto");
                            ui.selectable_value(&mut st.m_tab_rit, 1, "Dati fiscali");
                        });
                        if st.m_tab_rit == 0 {
                            let possibile = st.m_pagata && r.ritenuta > 0;
                            ui.add_enabled(possibile, egui::Checkbox::new(&mut st.m_rit_pagata, "Ritenuta già versata con F24"));
                            if !st.m_pagata {
                                ui.label(RichText::new("Per versare la ritenuta la fattura deve risultare pagata; altrimenti resta nell'elenco F24 della sezione Fornitori.").small().color(pal().muto));
                            }
                            if possibile && st.m_rit_pagata {
                                egui::Grid::new("g_rit_vers").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                    campo(ui, "Data versamento", &mut st.m_rit_data);
                                    ui.label("Ritenuta operata");
                                    ui.label(RichText::new(format_eur(r.ritenuta)).family(tema::grassetto_famiglia()));
                                    ui.end_row();
                                    campo(ui, "Interessi (€)", &mut st.m_rit_int);
                                    campo(ui, "Differenza di versamento (€)", &mut st.m_rit_diff);
                                    ui.label("Risorsa");
                                    if st.m_rit_cc.is_none() {
                                        st.m_rit_cc = st.m_conto;
                                    }
                                    scegli(ui, "rit_cc", &mut st.m_rit_cc, &conti, "");
                                    ui.end_row();
                                    campo(ui, "Riferimento pagamento", &mut st.m_rit_rif);
                                });
                                let tot = r.ritenuta + parse_eur(&st.m_rit_int).unwrap_or(0) + parse_eur(&st.m_rit_diff).unwrap_or(0);
                                ui.label(format!("Uscita totale F24: {}", format_eur(tot)));
                            }
                        } else {
                            egui::Grid::new("g_dati_fisc").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                ui.label("Codice tributo F24");
                                egui::ComboBox::from_id_salt("cod_trib").selected_text(if st.m_cod_trib.is_empty() { "(secondo il regime del fornitore)".to_string() } else { st.m_cod_trib.clone() }).show_ui(ui, |ui| {
                                    ui.selectable_value(&mut st.m_cod_trib, String::new(), "(secondo il regime del fornitore)");
                                    for (v, d) in [("1019", "1019 – ritenute 4% appalti (IRPEF)"), ("1020", "1020 – ritenute 4% appalti (IRES)"), ("1040", "1040 – lavoro autonomo")] {
                                        ui.selectable_value(&mut st.m_cod_trib, v.to_string(), d);
                                    }
                                });
                                ui.end_row();
                                campo(ui, "Periodo di riferimento (MM/AAAA)", &mut st.m_periodo);
                                campo(ui, "Causale della prestazione (CU)", &mut st.m_causale);
                            });
                            ui.label(RichText::new(format!("Cassa professionale {} · importi esenti {}: registrati con la fattura. Periodo vuoto = mese del pagamento.", format_eur(parse_eur(&st.m_cassa).unwrap_or(0)), format_eur(parse_eur(&st.m_esenti).unwrap_or(0)))).small().color(pal().muto));
                        }
                        ui.label(RichText::new("La ritenuta va versata con F24 entro il 16 del mese successivo al pagamento.").small().color(pal().muto));
                        calc = Some(r);
                    });
                }
            }
            let importo = match &calc {
                Some(r) if st.m_multi => r.totale,
                _ => importo,
            };
            if elenco::primario(ui, "Registra movimento") {
                let voce = st.m_sotto.or(st.m_voce);
                match (st.m_conto, data_iso(&st.m_data)) {
                    (Some(cc), Some(comp)) if importo > 0 => {
                        if con_forn {
                            let Some(forn) = st.m_forn else { return };
                            let Some(data_fatt) = (if st.m_confatt { data_iso(&st.m_data_fatt) } else { Some(comp.clone()) }) else {
                                c.errore("Data fattura non valida");
                                return;
                            };
                            let Some(data_pag) = (if st.m_pagata { data_iso(&st.m_data_pag) } else { Some(comp.clone()) }) else {
                                c.errore("Data di pagamento non valida");
                                return;
                            };
                            let es = c.db.esercizio_alla_data(c.cond, &comp).or(c.esercizio);
                            let Some(es) = es else {
                                c.errore("Nessun esercizio comprende la data di competenza");
                                return;
                            };
                            // senza calcolo: importo = totale, nessuna IVA scorporata, nessuna ritenuta
                            let r = calc.clone().unwrap_or(crate::fornitori::CalcoloFattura { totale: importo, imponibile: importo, netto: importo, ..Default::default() });
                            let numero = if !st.m_confatt || st.m_numero.trim().is_empty() { format!("s.n. {}", chrono::Local::now().format("%d%m%Y%H%M%S")) } else { st.m_numero.trim().to_string() };
                            let n = crate::fornitori::NuovaFattura {
                                condominio_id: c.cond,
                                esercizio_id: es,
                                fornitore_id: forn,
                                voce_id: voce,
                                numero,
                                data: data_fatt,
                                descrizione: st.m_descr.trim().to_string(),
                                imponibile: r.totale - r.iva,
                                iva: r.iva,
                            };
                            let reg = c.db.registra_fattura_con_ritenuta(&n, Some(r.ritenuta));
                            if let Some(id) = c.esito(reg, "Spesa registrata") {
                                let _ = c.db.imposta_competenza_fattura(id, &comp);
                                let periodo = if st.m_periodo.trim().is_empty() { data_pag.get(5..7).map(|m| format!("{}/{}", m, &data_pag[0..4])).unwrap_or_default() } else { st.m_periodo.trim().to_string() };
                                let _ = c.db.imposta_dati_fiscali(id, &st.m_cod_trib, &periodo, st.m_causale.trim(), parse_eur(&st.m_cassa).unwrap_or(0), parse_eur(&st.m_esenti).unwrap_or(0));
                                if st.m_pagata {
                                    let p = c.db.paga_fattura(id, &data_pag, cc);
                                    if c.esito(p, "Spesa pagata").is_some() && st.m_rit && st.m_rit_pagata && r.ritenuta > 0 {
                                        match data_iso(&st.m_rit_data) {
                                            Some(dv) => {
                                                let v = c.db.versa_ritenuta_fattura(id, &dv, st.m_rit_cc.unwrap_or(cc), parse_eur(&st.m_rit_int).unwrap_or(0), parse_eur(&st.m_rit_diff).unwrap_or(0), st.m_rit_rif.trim());
                                                c.esito(v, "Ritenuta versata con F24");
                                            }
                                            None => c.errore("Spesa registrata, ma la data di versamento della ritenuta non è valida"),
                                        }
                                    }
                                }
                                st.m_descr.clear();
                                st.m_importo.clear();
                                st.m_numero.clear();
                                st.m_cassa.clear();
                                st.m_esenti.clear();
                                st.m_rit = false;
                                st.m_rit_pagata = false;
                                st.m_multi = false;
                                for r in st.m_righe.iter_mut() {
                                    r.1.clear();
                                }
                                st.nuovo = false;
                            }
                        } else {
                            let reg = c.db.registra_movimento_manuale(c.cond, cc, &comp, &st.m_descr, if st.m_entrata { importo } else { -importo }, voce);
                            if c.esito(reg, "Movimento registrato").is_some() {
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

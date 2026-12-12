use super::*;
use crate::incassi::*;
use std::collections::HashMap;

pub struct Stato {
    persona: Option<i64>,
    data: String,
    importo: String,
    usa: String,
    conto: Option<i64>,
    metodo: String,
    note: String,
    manuale: bool,
    per_rata: HashMap<i64, String>,
    tab: usize,
    cache_estratto: Cache<Vec<MovEstratto>>,
    all: super::allegati::Stato,
    unita: Option<i64>,
    piano: Option<i64>,
    ordine: Ordine,
    accessori: bool,
    add_descr: String,
    add_importo: String,
    multipla: bool,
    righe_multi: Vec<RigaMulti>,
    competenza: String,
    rif_pagamento: String,
    rif_documento: String,
    per_avviso: bool,
    avviso_testo: String,
    avviso_trovato: Option<Result<Avviso, String>>,
    avviso_data: String,
    avviso_metodo: String,
    avviso_rif: String,
    avvisi_stato: Option<&'static str>,
    multi_piano: Option<i64>,
    multi_rata: i64,
    guidata: bool,
    passo: usize,
    ricevuta: usize,
    spese_inc: bool,
    spese_imp: String,
    spese_forn: Option<i64>,
}

#[derive(Clone, Default)]
struct RigaMulti {
    persona: Option<i64>,
    importo: String,
    metodo: String,
    note: String,
}

impl Default for Stato {
    fn default() -> Self {
        Stato {
            persona: None,
            data: data_it(&oggi_iso()),
            importo: String::new(),
            usa: String::new(),
            conto: None,
            metodo: "bonifico".into(),
            note: String::new(),
            manuale: false,
            per_rata: HashMap::new(),
            tab: 0,
            cache_estratto: Cache::default(),
            all: Default::default(),
            unita: None,
            piano: None,
            ordine: Ordine::default(),
            accessori: false,
            add_descr: "Spese di sollecito".into(),
            add_importo: String::new(),
            multipla: false,
            righe_multi: vec![RigaMulti::default(); 5],
            competenza: String::new(),
            rif_pagamento: String::new(),
            rif_documento: String::new(),
            per_avviso: false,
            avviso_testo: String::new(),
            avviso_trovato: None,
            avviso_data: data_it(&oggi_iso()),
            avviso_metodo: "bollettino".into(),
            avviso_rif: String::new(),
            avvisi_stato: Some("emesso"),
            multi_piano: None,
            multi_rata: 1,
            guidata: false,
            passo: 0,
            ricevuta: 0,
            spese_inc: false,
            spese_imp: String::new(),
            spese_forn: None,
        }
    }
}

fn csv_campo(s: &str) -> String {
    if s.contains(';') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn mostra(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    titolo(ui, "Incassi e Salvadanaio");
    let persone: Vec<(i64, String)> = c.db.persone_del_condominio(c.cond).unwrap_or_default().iter().map(|p| (p.id, p.nome_completo())).collect();
    let conti: Vec<(i64, String)> = c.db.elenco_conti_correnti(c.cond).unwrap_or_default().into_iter().map(|(i, n, _)| (i, n)).collect();
    if st.conto.is_none() {
        st.conto = conti.first().map(|x| x.0);
    }
    ui.horizontal(|ui| {
        let mut modo = if st.per_avviso { 3 } else if st.multipla { 2 } else if st.guidata { 1 } else { 0 };
        ui.selectable_value(&mut modo, 0, "Un condòmino");
        ui.selectable_value(&mut modo, 1, "Registrazione guidata");
        ui.selectable_value(&mut modo, 2, "Più versamenti insieme");
        ui.selectable_value(&mut modo, 3, "Per numero di avviso");
        st.guidata = modo == 1;
        st.multipla = modo == 2;
        st.per_avviso = modo == 3;
    });
    if st.guidata {
        guidata(c, st, ui, &persone, &conti);
        return;
    }
    if st.per_avviso {
        per_avviso(c, st, ui, &conti);
        return;
    }
    if st.multipla {
        multipla(c, st, ui, &persone, &conti);
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Condòmino").strong().family(tema::grassetto_famiglia()));
        let prima = st.persona;
        scegli(ui, "inc_p", &mut st.persona, &persone, "");
        if prima != st.persona {
            st.unita = None;
            st.piano = None;
            st.per_rata.clear();
            st.importo.clear();
            st.usa.clear();
        }
    });
    let Some(pers) = st.persona else {
        ui.label("Scegli un condòmino per registrare incassi e vedere l'estratto conto.");
        return;
    };
    let nome = persone.iter().find(|x| x.0 == pers).map(|x| x.1.clone()).unwrap_or_default();
    let sit = c.db.situazione_persona(c.cond, pers).unwrap_or_default();
    if let Some(es) = c.esercizio {
        if ui.button("Stampa situazione versamenti").clicked() {
            match c.db.html_versamenti_persona(es, pers) {
                Ok(h) => apri_html(c, "situazione_versamenti", &h),
                Err(e) => c.err(e),
            }
        }
    }
    elenco::riga_kpi(
        ui,
        &[
            ("Dovuto", format_eur(sit.dovuto), pal().testo, false),
            ("Versato", format_eur(sit.versato), VERDE, false),
            ("Residuo da versare", format_eur(sit.residuo), if sit.residuo > 0 { ARANCIO } else { VERDE }, false),
            ("Salvadanaio (credito)", format_eur(sit.salvadanaio), pal().testo, false),
        ],
    );
    ui.add_space(4.0);
    ui.separator();
    ui.horizontal(|ui| {
        if c.schede {
            ui.selectable_value(&mut st.tab, 0, "Registra incasso");
        }
        if c.schede {
            ui.selectable_value(&mut st.tab, 1, "Storico incassi");
        }
        if c.schede {
            ui.selectable_value(&mut st.tab, 2, "Estratto conto");
        }
        if c.schede {
            ui.selectable_value(&mut st.tab, 3, "Movimenti Salvadanaio");
        }
    });
    ui.separator();
    match st.tab {
        0 => {
            let oggi = oggi_iso();
            let aperte = c.db.rate_aperte(c.cond, pers).unwrap_or_default();
            ui.columns(2, |col| {
                col[0].label(RichText::new("Rate da pagare").size(17.0).family(tema::grassetto_famiglia()));
                col[0].label(RichText::new("In rosso le rate scadute. Le puoi spuntare nella distribuzione manuale.").color(pal().muto));
                let mut tot = 0;
                egui::Grid::new("g_aperte").striped(true).num_columns(4).show(&mut col[0], |ui| {
                    for h in ["Scadenza", "Rata", "Residuo", ""] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for r in &aperte {
                        let scaduta = r.scadenza < oggi;
                        tot += r.residuo();
                        let col_t = if scaduta { ROSSO } else { ui.visuals().text_color() };
                        ui.label(RichText::new(data_it(&r.scadenza)).color(col_t));
                        ui.label(format!("{} n. {}", r.piano, r.numero));
                        ui.label(RichText::new(format_eur(r.residuo())).color(col_t));
                        ui.label(if scaduta { "scaduta" } else { "" });
                        ui.end_row();
                    }
                });
                if aperte.is_empty() {
                    col[0].label("Nessuna rata aperta.");
                }
                col[0].separator();
                col[0].label(RichText::new(format!("{} rate aperte · totale {}", aperte.len(), format_eur(tot))).family(tema::grassetto_famiglia()));
                registra(c, st, &mut col[1], pers, &conti, sit.salvadanaio);
            });
        }
        1 => storico(c, st, ui, pers),
        2 => estratto(c, st, ui, pers, &nome),
        _ => {
            egui::Grid::new("t_wallet").striped(true).num_columns(3).show(ui, |ui| {
                for h in ["Data", "Causale", "Importo"] {
                    ui.strong(h);
                }
                ui.end_row();
                for (d, causale, imp) in c.db.movimenti_salvadanaio(c.cond, pers).unwrap_or_default() {
                    ui.label(data_it(&d));
                    ui.label(causale);
                    eur_colorato(ui, imp);
                    ui.end_row();
                }
            });
        }
    }
}

fn registra(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, pers: i64, conti: &[(i64, String)], wallet: Cents) {
    elenco::riquadro(ui, |ui| registra_corpo(c, st, ui, pers, conti, wallet));
}

fn registra_corpo(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, pers: i64, conti: &[(i64, String)], wallet: Cents) {
    if conti.is_empty() {
        ui.colored_label(ARANCIO, "Aggiungi prima un conto corrente in «Conti e Movimenti».");
    }
    egui::Grid::new("g_inc").num_columns(2).show(ui, |ui| {
        campo(ui, "Data incasso (GG/MM/AAAA)", &mut st.data);
        campo(ui, "Importo versato (€)", &mut st.importo);
        ui.label("Conto corrente");
        scegli(ui, "inc_cc", &mut st.conto, conti, "");
        ui.end_row();
        ui.label("Metodo");
        scegli_str(ui, "inc_met", &mut st.metodo, &["bonifico", "contanti", "assegno", "bollettino", "pagoPA", "altro"]);
        ui.end_row();
        campo(ui, "Data di competenza (opzionale)", &mut st.competenza);
        campo(ui, "Riferimento del pagamento (n. assegno, CRO…)", &mut st.rif_pagamento);
        campo(ui, "Riferimento del documento rilasciato", &mut st.rif_documento);
        campo(ui, "Note", &mut st.note);
    });
    ui.add_space(4.0);
    elenco::riquadro(ui, |ui| {
        ui.label(RichText::new(format!("Salvadanaio disponibile: {}", format_eur(wallet))).strong().family(tema::grassetto_famiglia()));
        ui.horizontal(|ui| {
            ui.label("Credito da compensare con questo incasso (€):");
            ui.add(egui::TextEdit::singleline(&mut st.usa).desired_width(100.0).hint_text("0,00"));
            if wallet > 0 && ui.button("Usa tutto").clicked() {
                st.usa = format_eur(wallet).trim_end_matches(" €").to_string();
            }
            if ui.button("Non usare").clicked() {
                st.usa.clear();
            }
        });
        ui.label("Il credito viene usato solo se lo decidi tu, indicando l'importo qui sopra.");
    });
    ui.add_space(4.0);
    pannello_addebiti(c, st, ui, pers);
    ui.add_space(4.0);
    ui.checkbox(&mut st.accessori, "Imputa prima spese e interessi di mora dovuti, poi il capitale (art. 1194 c.c.)");
    ui.horizontal(|ui| {
        ui.radio_value(&mut st.manuale, false, "Distribuzione automatica");
        ui.radio_value(&mut st.manuale, true, "Distribuzione manuale");
    });
    if !st.manuale {
        let tutte = c.db.rate_aperte(c.cond, pers).unwrap_or_default();
        let nomi_unita: HashMap<i64, String> = c.db.elenco_unita(c.cond).unwrap_or_default().into_iter().map(|u| (u.id, u.etichetta())).collect();
        let mut unita: Vec<(i64, String)> = vec![];
        let mut piani: Vec<(i64, String)> = vec![];
        for r in &tutte {
            if !unita.iter().any(|x| x.0 == r.unita_id) {
                unita.push((r.unita_id, nomi_unita.get(&r.unita_id).cloned().unwrap_or_default()));
            }
            if !piani.iter().any(|x| x.0 == r.piano_id) {
                piani.push((r.piano_id, r.piano.clone()));
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Imputa a:");
            if unita.len() > 1 {
                scegli(ui, "inc_unita", &mut st.unita, &unita, "Tutte le sue unità");
            }
            if piani.len() > 1 {
                scegli(ui, "inc_piano", &mut st.piano, &piani, "Tutti i piani");
            }
            egui::ComboBox::from_id_salt("inc_ordine")
                .selected_text(Ordine::TUTTI.iter().find(|o| o.0 == st.ordine).map(|o| o.1).unwrap_or(""))
                .show_ui(ui, |ui| {
                    for (o, nome) in Ordine::TUTTI {
                        ui.selectable_value(&mut st.ordine, o, nome);
                    }
                });
        });
    }

    let importo = if st.importo.trim().is_empty() { Some(0) } else { parse_eur(&st.importo) };
    let usa = if st.usa.trim().is_empty() { Some(0) } else { parse_eur(&st.usa) };
    let (Some(importo), Some(usa)) = (importo, usa) else {
        ui.colored_label(ROSSO, "Importo non valido");
        return;
    };
    let disponibile = importo + usa;
    let aperte = c.db.rate_aperte(c.cond, pers).unwrap_or_default();
    let base = NuovoIncasso {
        condominio_id: c.cond,
        persona_id: pers,
        conto_corrente_id: st.conto,
        data: data_iso(&st.data).unwrap_or_else(oggi_iso),
        importo,
        usa_salvadanaio: usa,
        distribuzione: None,
        metodo: st.metodo.clone(),
        note: st.note.clone(),
        unita_id: st.unita,
        piano_id: st.piano,
        ordine: st.ordine,
        imputa_accessori: st.accessori,
        ..Default::default()
    };
    let imp = c.db.anteprima_imputazione(&base, disponibile).unwrap_or_default();
    let accessori = imp.totale_accessori();
    if disponibile > 0 && accessori > 0 {
        ui.label(RichText::new("Spese e interessi di mora (imputati per primi)").strong().family(tema::grassetto_famiglia()));
        for (_, d, x) in &imp.spese {
            ui.label(format!("  {}: {}", d, format_eur(*x)));
        }
        for (_, d, x) in &imp.interessi {
            ui.label(format!("  Interessi di mora su {}: {}", d, format_eur(*x)));
        }
    }

    let mut distribuzione: Option<Vec<(i64, Cents)>> = None;
    if st.manuale {
        let mut tot: Cents = 0;
        let mut cambiata = false;
        ui.horizontal(|ui| {
            if ui.button("Seleziona tutte").clicked() {
                for r in &aperte {
                    st.per_rata.insert(r.rata_id, format_eur(r.residuo()).trim_end_matches(" €").to_string());
                }
                cambiata = true;
            }
            if ui.button("Nessuna").clicked() {
                st.per_rata.clear();
                cambiata = true;
            }
            ui.label(RichText::new("Spunta le rate che il condòmino sta pagando: l'importo si compila da solo. Per un pagamento parziale modifica la cifra.").small().color(pal().muto));
        });
        egui::Grid::new("g_man").striped(true).num_columns(6).show(ui, |ui| {
            for h in ["", "Piano", "Rata", "Scadenza", "Residuo", "Importo da imputare"] {
                ui.strong(h);
            }
            ui.end_row();
            for r in &aperte {
                let attiva = st.per_rata.get(&r.rata_id).and_then(|t| parse_eur(t)).map(|x| x > 0).unwrap_or(false);
                let mut sel = attiva;
                if ui.checkbox(&mut sel, "").changed() {
                    if sel {
                        st.per_rata.insert(r.rata_id, format_eur(r.residuo()).trim_end_matches(" €").to_string());
                    } else {
                        st.per_rata.remove(&r.rata_id);
                    }
                    cambiata = true;
                }
                ui.label(&r.piano);
                ui.label(r.numero.to_string());
                ui.label(data_it(&r.scadenza));
                ui.label(format_eur(r.residuo()));
                let e = st.per_rata.entry(r.rata_id).or_default();
                if ui.add(egui::TextEdit::singleline(e).desired_width(100.0).hint_text("0,00")).changed() {
                    cambiata = true;
                }
                ui.end_row();
            }
        });
        let mut v = vec![];
        for r in &aperte {
            let txt = st.per_rata.get(&r.rata_id).cloned().unwrap_or_default();
            if txt.trim().is_empty() {
                continue;
            }
            match parse_eur(&txt) {
                Some(x) if x > 0 => {
                    tot += x;
                    v.push((r.rata_id, x));
                }
                _ => {}
            }
        }
        if cambiata {
            // l'importo versato segue la selezione (al netto del credito del Salvadanaio che si sta usando)
            let da_versare = (tot - usa).max(0);
            st.importo = if da_versare > 0 { format_eur(da_versare).trim_end_matches(" €").to_string() } else { String::new() };
        }
        let diff = disponibile - accessori - tot;
        let col = if diff < 0 { ROSSO } else { ui.visuals().text_color() };
        ui.label(
            RichText::new(format!(
                "Disponibile {} – spese e interessi {} – distribuito {} = eccedenza al Salvadanaio {}",
                format_eur(disponibile),
                format_eur(accessori),
                format_eur(tot),
                format_eur(diff.max(0))
            ))
            .color(col),
        );
        distribuzione = Some(v);
    } else if disponibile > 0 {
        ui.label(RichText::new("Anteprima imputazione al capitale").strong().family(tema::grassetto_famiglia()));
        for (r, a) in &imp.capitale {
            ui.label(format!("  {} rata {} del {}: {} (residuo {})", r.piano, r.numero, data_it(&r.scadenza), format_eur(*a), format_eur(r.residuo() - a)));
        }
        if imp.resto > 0 {
            ui.colored_label(ARANCIO, format!("  Eccedenza {} → va nel Salvadanaio come credito", format_eur(imp.resto)));
        }
    }

    ui.add_space(4.0);
    // movimenti che verranno generati
    {
        let mut gen: Vec<(String, Cents)> = vec![];
        if st.manuale {
            for (rid, x) in distribuzione.as_ref().map(|v| v.as_slice()).unwrap_or(&[]) {
                if let Some(r) = aperte.iter().find(|r| r.rata_id == *rid) {
                    gen.push((format!("Versamento rata · {} n. {}", r.piano, r.numero), *x));
                }
            }
        } else {
            for (r, a) in &imp.capitale {
                gen.push((format!("Versamento rata · {} n. {}", r.piano, r.numero), *a));
            }
        }
        if !gen.is_empty() {
            elenco::riquadro(ui, |ui| {
                ui.label(RichText::new("Movimenti che verranno generati").family(tema::grassetto_famiglia()));
                for (d, x) in &gen {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&st.data).color(pal().muto));
                        ui.label(d);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(format!("+{}", format_eur(*x))));
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Totale incassato").family(tema::grassetto_famiglia()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(format!("+{}", format_eur(gen.iter().map(|x| x.1).sum()))).family(tema::grassetto_famiglia())));
                });
            });
        }
    }
    ui.horizontal(|ui| {
        ui.label("Ricevuta da stampare");
        ui.selectable_value(&mut st.ricevuta, 0, "Nessuna");
        ui.selectable_value(&mut st.ricevuta, 1, "Singola");
        ui.selectable_value(&mut st.ricevuta, 2, "Doppia copia");
    });
    ui.add_space(6.0);
    if elenco::primario(ui, "Registra incasso") {
        match data_iso(&st.data) {
            None => c.errore("Data non valida (GG/MM/AAAA)"),
            Some(d) => {
                let n = NuovoIncasso {
                    condominio_id: c.cond,
                    persona_id: pers,
                    conto_corrente_id: st.conto,
                    data: d,
                    importo,
                    usa_salvadanaio: usa,
                    distribuzione,
                    metodo: st.metodo.clone(),
                    note: st.note.clone(),
                    unita_id: st.unita,
                    piano_id: st.piano,
                    ordine: st.ordine,
                    imputa_accessori: st.accessori,
                    data_competenza: if st.competenza.trim().is_empty() { None } else { data_iso(&st.competenza) },
                    rif_pagamento: st.rif_pagamento.clone(),
                    rif_documento: st.rif_documento.clone(),
                    avviso_id: None,
                };
                if !st.competenza.trim().is_empty() && n.data_competenza.is_none() {
                    c.errore("Data di competenza non valida (GG/MM/AAAA)");
                    return;
                }
                let r = c.db.registra_incasso(&n);
                if let Some(id) = c.esito(r, "Incasso registrato") {
                    registra_spese_incasso(c, st, &data_iso(&st.data).unwrap_or_else(oggi_iso));
                    if st.ricevuta > 0 {
                        match c.db.html_ricevuta_incasso(id) {
                            Ok(h) => apri_html(c, "ricevuta", &h),
                            Err(e) => c.err(e),
                        }
                    }
                    st.rif_pagamento.clear();
                    st.rif_documento.clear();
                    st.competenza.clear();
                    st.importo.clear();
                    st.usa.clear();
                    st.note.clear();
                    st.per_rata.clear();
                }
            }
        }
    }
}

fn storico(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, pers: i64) {
    let cont_all = c.db.conta_allegati(c.cond, "incasso").unwrap_or_default();
    egui::Grid::new("t_storico").striped(true).num_columns(12).show(ui, |ui| {
        for h in ["Prot.", "Data", "Metodo", "Versato", "Da Salvadanaio", "Capitale", "Spese e interessi", "Eccedenza", "Stato", "Allegati", "", ""] {
            ui.strong(h);
        }
        ui.end_row();
        for i in c.db.elenco_incassi(c.cond, Some(pers)).unwrap_or_default() {
            ui.label(RichText::new(format!("R{}", i.id)).family(tema::grassetto_famiglia()));
            ui.label(data_it(&i.data));
            ui.label(&i.metodo);
            ui.label(format_eur(i.importo));
            ui.label(format_eur(i.da_salvadanaio));
            ui.label(format_eur(i.allocato));
            ui.label(format_eur(i.accessori));
            ui.label(format_eur(i.eccedenza));
            ui.colored_label(if i.stato == "valido" { VERDE } else { ROSSO }, &i.stato);
            super::allegati::pulsante(ui, &mut st.all, &cont_all, "incasso", i.id, &format!("Incasso del {} di {}", data_it(&i.data), format_eur(i.importo)));
            if mini(ui, "Ricevuta") {
                match c.db.html_ricevuta_incasso(i.id) {
                    Ok(h) => apri_html(c, "ricevuta", &h),
                    Err(e) => c.err(e),
                }
            }
            if i.stato == "valido" && mini(ui, "Storna") {
                c.chiedi("Stornare l'incasso? Le rate tornano aperte, il Salvadanaio viene ripristinato e la contabilità riceve la scrittura inversa.", Azione::StornaIncasso(i.id));
            }
            ui.end_row();
        }
    });
    super::allegati::pannello(c, &mut st.all, ui, &["incasso"]);
}

fn estratto(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, pers: i64, nome: &str) {
    let db = c.db;
    let cond = c.cond;
    let righe = st.cache_estratto.get(*c.rev, &pers.to_string(), || db.estratto_conto(cond, pers).unwrap_or_default()).clone();
    if ui.button("Esporta in CSV").clicked() {
        if let Some(p) = rfd::FileDialog::new().set_file_name("estratto_conto.csv").save_file() {
            let mut out = String::from("Data;Descrizione;Dare;Avere;Saldo\n");
            for r in &righe {
                out.push_str(&format!("{};{};{};{};{}\n", data_it(&r.data), csv_campo(&r.descrizione), format_eur(r.dare), format_eur(r.avere), format_eur(r.saldo)));
            }
            match std::fs::write(&p, out) {
                Ok(_) => c.ok(&format!("Estratto conto di {} esportato", nome)),
                Err(e) => c.err(e.into()),
            }
        }
    }
    egui::Grid::new("t_estratto").striped(true).num_columns(5).show(ui, |ui| {
        for h in ["Data", "Descrizione", "Dare", "Avere", "Saldo"] {
            ui.strong(h);
        }
        ui.end_row();
        for r in &righe {
            ui.label(data_it(&r.data));
            ui.label(&r.descrizione);
            ui.label(if r.dare != 0 { format_eur(r.dare) } else { String::new() });
            ui.label(if r.avere != 0 { format_eur(r.avere) } else { String::new() });
            eur_colorato(ui, r.saldo);
            ui.end_row();
        }
    });
}

#[allow(dead_code)]
impl Stato {
    pub fn imposta_tab(&mut self, t: usize) {
        self.tab = t;
    }
    /// Mostra i versamenti di un condòmino (modo «Un condòmino», scheda di registrazione).
    pub fn apri_persona(&mut self, id: i64) {
        self.multipla = false;
        self.per_avviso = false;
        self.guidata = false;
        self.tab = 0;
        if self.persona != Some(id) {
            self.persona = Some(id);
            self.unita = None;
            self.piano = None;
            self.per_rata.clear();
            self.importo.clear();
            self.usa.clear();
        }
    }
    pub fn persona_prova(&mut self, id: i64) {
        self.persona = Some(id);
    }
    pub fn multipla_prova(&mut self, si: bool) {
        self.multipla = si;
    }
}

/// Spese di sollecito e altri addebiti a carico del condòmino: si imputano ai versamenti prima di interessi e capitale.
fn pannello_addebiti(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, pers: i64) {
    let spese = c.db.spese_dovute(c.cond, pers).unwrap_or_default();
    egui::CollapsingHeader::new(format!("Spese di sollecito e altri addebiti ({})", spese.len())).id_salt("inc_addebiti").show(ui, |ui| {
        for (id, data, descr, residuo) in &spese {
            ui.horizontal(|ui| {
                ui.label(format!("{} – {}: da pagare {}", data_it(data), descr, format_eur(*residuo)));
                if mini(ui, "Elimina") {
                    let r = c.db.elimina_addebito(*id);
                    c.esito(r, "Addebito eliminato");
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.add_descr).desired_width(200.0).hint_text("Descrizione"));
            ui.add(egui::TextEdit::singleline(&mut st.add_importo).desired_width(80.0).hint_text("0,00"));
            if ui.button("Addebita").clicked() {
                match (parse_eur(&st.add_importo), data_iso(&st.data)) {
                    (Some(imp), Some(d)) => {
                        let r = c.db.registra_addebito(c.cond, pers, &d, &st.add_descr, imp);
                        if c.esito(r, "Addebito registrato").is_some() {
                            st.add_importo.clear();
                        }
                    }
                    _ => c.errore("Importo o data non validi"),
                }
            }
        });
    });
}

/// Più versamenti in una volta (es. bonifici di una giornata): si registrano tutti o nessuno.
fn multipla(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, persone: &[(i64, String)], conti: &[(i64, String)]) {
    ui.label("Inserisci i versamenti ricevuti: ognuno viene imputato alle rate del condòmino (spese e interessi per primi, poi dalla rata più vecchia).");
    egui::Grid::new("g_multi_t").num_columns(2).show(ui, |ui| {
        campo(ui, "Data (GG/MM/AAAA)", &mut st.data);
        ui.label("Conto corrente");
        scegli(ui, "inc_cc_m", &mut st.conto, conti, "");
        ui.end_row();
    });
    ui.checkbox(&mut st.accessori, "Imputa prima spese e interessi di mora dovuti (art. 1194 c.c.)");
    if let Some(es) = c.esercizio {
        let piani: Vec<(i64, String)> = c.db.elenco_piani(es).unwrap_or_default().into_iter().filter(|p| p.stato == "attivo").map(|p| (p.id, p.nome)).collect();
        ui.horizontal_wrapped(|ui| {
            ui.label("Registra i versamenti di una rata:");
            scegli(ui, "inc_m_piano", &mut st.multi_piano, &piani, "Piano…");
            ui.add(egui::DragValue::new(&mut st.multi_rata).range(1..=36).prefix("rata n. "));
            if ui.button("Carica chi deve pagare").clicked() {
                match st.multi_piano {
                    None => c.errore("Scegli il piano"),
                    Some(pi) => match c.db.residui_rata(pi, st.multi_rata) {
                        Ok(v) if v.is_empty() => c.errore("Nessuno ha da versare questa rata"),
                        Ok(v) => {
                            st.righe_multi = v.into_iter().map(|(p, _, x)| RigaMulti { persona: Some(p), importo: format_eur(x).trim_end_matches(" €").to_string(), ..Default::default() }).collect();
                        }
                        Err(e) => c.err(e),
                    },
                }
            }
        });
        ui.label(RichText::new("Compila l'importo solo per chi ha pagato e lascia vuoto (o togli la riga con ✖) per gli altri.").small().color(pal().muto));
    }
    ui.add_space(4.0);
    let mut rimuovi: Option<usize> = None;
    egui::Grid::new("g_multi").striped(true).num_columns(5).show(ui, |ui| {
        for h in ["Condòmino", "Importo (€)", "Metodo", "Note", ""] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in st.righe_multi.iter_mut().enumerate() {
            scegli(ui, &format!("inc_m_p{}", i), &mut r.persona, persone, "");
            ui.add(egui::TextEdit::singleline(&mut r.importo).desired_width(90.0).hint_text("0,00"));
            if r.metodo.is_empty() {
                r.metodo = "bonifico".into();
            }
            scegli_str(ui, &format!("inc_m_m{}", i), &mut r.metodo, &["bonifico", "contanti", "assegno", "bollettino", "pagoPA", "altro"]);
            ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut r.note));
            if mini(ui, "✖") {
                rimuovi = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = rimuovi {
        st.righe_multi.remove(i);
    }
    let totale: Cents = st.righe_multi.iter().filter_map(|r| parse_eur(&r.importo)).sum();
    ui.horizontal(|ui| {
        if ui.button("+ Riga").clicked() {
            st.righe_multi.push(RigaMulti::default());
        }
        ui.label(RichText::new(format!("Totale: {}", format_eur(totale))).strong().family(tema::grassetto_famiglia()));
    });
    ui.add_space(6.0);
    if elenco::primario(ui, "Registra tutti i versamenti") {
        let Some(data) = data_iso(&st.data) else {
            c.errore("Data non valida (GG/MM/AAAA)");
            return;
        };
        let mut v = vec![];
        for (i, r) in st.righe_multi.iter().enumerate() {
            if r.importo.trim().is_empty() {
                continue;
            }
            let (Some(p), Some(imp)) = (r.persona, parse_eur(&r.importo)) else {
                c.errore(&format!("Riga {}: scegli il condòmino e un importo valido", i + 1));
                return;
            };
            v.push(NuovoIncasso {
                condominio_id: c.cond,
                persona_id: p,
                conto_corrente_id: st.conto,
                data: data.clone(),
                importo: imp,
                metodo: r.metodo.clone(),
                note: r.note.clone(),
                imputa_accessori: st.accessori,
                ..Default::default()
            });
        }
        let n = v.len();
        let r = c.db.registra_incassi_multipli(&v);
        if c.esito(r, &format!("{} versamenti registrati", n)).is_some() {
            st.righe_multi = vec![RigaMulti::default(); 5];
        }
    }
}

/// Registrazione per numero di avviso: si digita (o si legge col lettore di codici a barre) il numero stampato
/// sull'avviso, si controlla il riepilogo e si conferma con la data di effettivo pagamento.
fn per_avviso(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, conti: &[(i64, String)]) {
    elenco::riquadro(ui, |ui| {
        ui.label("Il numero compare sull'avviso di pagamento stampato dalle Rate e nella causale del pagamento (es. «Avv. 67»).");
        let mut cerca = false;
        ui.horizontal(|ui| {
            ui.label("Numero avviso");
            let r = ui.add(egui::TextEdit::singleline(&mut st.avviso_testo).desired_width(160.0).hint_text("es. 67 o Avv. 67"));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                cerca = true;
            }
            if ui.button("Visualizza").clicked() {
                cerca = true;
            }
        });
        if cerca {
            st.avviso_trovato = Some(c.db.cerca_avviso(c.cond, &st.avviso_testo).map_err(|e| e.to_string()));
        }
        match st.avviso_trovato.clone() {
            None => {}
            Some(Err(e)) => {
                ui.colored_label(ROSSO, e);
            }
            Some(Ok(av)) => {
                let rate = c.db.rate_dell_avviso(&av).unwrap_or_default();
                let da_incassare: Cents = rate.iter().map(|x| x.1).sum();
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Avviso n. {} – {}", av.numero, av.persona)).strong().family(tema::grassetto_famiglia()));
                ui.label(format!("{} · rata {} · scadenza {} · emesso il {}", av.piano, av.numero_rata, data_it(&av.scadenza), data_it(&av.emesso_il)));
                ui.label(format!("Importo dell'avviso: {}", format_eur(av.importo)));
                match av.stato.as_str() {
                    "incassato" => {
                        ui.colored_label(VERDE, "Già incassato.");
                        if let Some(i) = av.incasso_id {
                            if ui.button("Apri la ricevuta").clicked() {
                                match c.db.html_ricevuta_incasso(i) {
                                    Ok(h) => apri_html(c, "ricevuta", &h),
                                    Err(e) => c.err(e),
                                }
                            }
                        }
                    }
                    "annullato" => {
                        ui.colored_label(ARANCIO, "Avviso annullato.");
                    }
                    _ if da_incassare == 0 => {
                        ui.colored_label(ARANCIO, "Le rate di questo avviso risultano già pagate: puoi annullare l'avviso.");
                        if ui.button("Annulla avviso").clicked() {
                            let r = c.db.annulla_avviso(av.id);
                            c.esito(r, "Avviso annullato");
                            st.avviso_trovato = None;
                        }
                    }
                    _ => {
                        ui.label(RichText::new(format!("Da incassare: {}", format_eur(da_incassare))).strong().family(tema::grassetto_famiglia()).color(ARANCIO));
                        if da_incassare != av.importo {
                            ui.colored_label(ARANCIO, "Attenzione: l'importo ancora dovuto è cambiato dopo l'emissione dell'avviso.");
                        }
                        ui.add_space(4.0);
                        egui::Grid::new("g_avv").num_columns(2).show(ui, |ui| {
                            campo(ui, "Data di effettivo pagamento", &mut st.avviso_data);
                            ui.label("Conto corrente");
                            scegli(ui, "inc_cc_avv", &mut st.conto, conti, "");
                            ui.end_row();
                            ui.label("Metodo");
                            scegli_str(ui, "inc_met_avv", &mut st.avviso_metodo, &["bollettino", "bonifico", "contanti", "assegno", "pagoPA", "altro"]);
                            ui.end_row();
                            campo(ui, "Riferimento del pagamento", &mut st.avviso_rif);
                        });
                        ui.add_space(4.0);
                        if elenco::primario(ui, "Registra avviso") {
                            match data_iso(&st.avviso_data) {
                                None => c.errore("Data non valida (GG/MM/AAAA)"),
                                Some(d) => {
                                    let r = c.db.registra_avviso(av.id, &d, st.conto, &st.avviso_metodo, &st.avviso_rif);
                                    if c.esito(r, &format!("Avviso n. {} incassato", av.numero)).is_some() {
                                        st.avviso_testo.clear();
                                        st.avviso_trovato = None;
                                        st.avviso_rif.clear();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    ui.add_space(6.0);
    elenco::riquadro(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Avvisi emessi").strong().family(tema::grassetto_famiglia()));
            ui.selectable_value(&mut st.avvisi_stato, Some("emesso"), "Da incassare");
            ui.selectable_value(&mut st.avvisi_stato, Some("incassato"), "Incassati");
            ui.selectable_value(&mut st.avvisi_stato, None, "Tutti");
        });
        let avvisi = c.db.elenco_avvisi(c.cond, st.avvisi_stato).unwrap_or_default();
        if avvisi.is_empty() {
            ui.label(RichText::new("Nessun avviso: si numerano quando stampi gli avvisi o i bollettini dalle Rate.").color(pal().muto));
            return;
        }
        let cols = [elenco::col("N.", 50.0), elenco::col("Condòmino", 0.0), elenco::col("Piano", 140.0), elenco::col("Rata", 50.0), elenco::col("Scadenza", 90.0), elenco::col_dx("Importo", 100.0), elenco::col("Stato", 90.0)];
        let righe: Vec<elenco::Riga> = avvisi
            .iter()
            .map(|a| elenco::Riga::new(vec![a.numero.to_string().into(), a.persona.clone().into(), a.piano.clone().into(), a.numero_rata.to_string().into(), data_it(&a.scadenza).into(), elenco::cella_eur(a.importo), a.stato.clone().into()]))
            .collect();
        let e = elenco::elenco(ui, "elenco_avvisi", &cols, &righe, None, None);
        if let Some(i) = e.clic.or(e.doppio) {
            st.avviso_testo = avvisi[i].numero.to_string();
            st.avviso_trovato = Some(Ok(avvisi[i].clone()));
        }
    });
}

/// Registrazione guidata: una domanda per schermata (chi paga, quali rate, come, conferma).
fn guidata(c: &mut Ctx, st: &mut Stato, ui: &mut Ui, persone: &[(i64, String)], conti: &[(i64, String)]) {
    elenco::passi(ui, &["Chi paga", "Rate", "Pagamento", "Conferma"], st.passo);
    ui.add_space(6.0);
    let pers = st.persona;
    let aperte = pers.map(|p| c.db.rate_aperte(c.cond, p).unwrap_or_default()).unwrap_or_default();
    let tot_sel: Cents = aperte.iter().filter_map(|r| st.per_rata.get(&r.rata_id).and_then(|t| parse_eur(t))).filter(|x| *x > 0).sum();
    elenco::riquadro(ui, |ui| match st.passo {
        0 => {
            ui.label(RichText::new("Chi sta pagando?").size(19.0).family(tema::grassetto_famiglia()));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (id, n) in persone {
                    if ui.selectable_label(st.persona == Some(*id), n).clicked() {
                        st.persona = Some(*id);
                        st.per_rata.clear();
                        st.importo.clear();
                        st.unita = None;
                        st.piano = None;
                    }
                }
            });
        }
        1 => {
            ui.label(RichText::new("Quali rate sta pagando?").size(19.0).family(tema::grassetto_famiglia()));
            ui.label(RichText::new("Spunta le rate: l'importo si compila da solo.").color(pal().muto));
            egui::Grid::new("g_guid").striped(true).num_columns(5).show(ui, |ui| {
                for h in ["", "Piano", "Rata", "Scadenza", "Residuo"] {
                    ui.strong(h);
                }
                ui.end_row();
                for r in &aperte {
                    let mut sel = st.per_rata.contains_key(&r.rata_id);
                    if ui.checkbox(&mut sel, "").changed() {
                        if sel {
                            st.per_rata.insert(r.rata_id, format_eur(r.residuo()).trim_end_matches(" €").to_string());
                        } else {
                            st.per_rata.remove(&r.rata_id);
                        }
                        let t: Cents = aperte.iter().filter_map(|x| st.per_rata.get(&x.rata_id).and_then(|t| parse_eur(t))).sum();
                        st.importo = if t > 0 { format_eur(t).trim_end_matches(" €").to_string() } else { String::new() };
                    }
                    ui.label(&r.piano);
                    ui.label(r.numero.to_string());
                    ui.label(data_it(&r.scadenza));
                    ui.label(format_eur(r.residuo()));
                    ui.end_row();
                }
            });
            if aperte.is_empty() {
                ui.label("Questo condòmino non ha rate aperte.");
            }
            ui.label(RichText::new(format!("Selezionato: {}", format_eur(tot_sel))).family(tema::grassetto_famiglia()));
        }
        2 => {
            ui.label(RichText::new("Come ha pagato?").size(19.0).family(tema::grassetto_famiglia()));
            ui.horizontal(|ui| {
                for (v, n) in [("bollettino", "Bollettino"), ("bonifico", "Bonifico"), ("contanti", "Contanti"), ("assegno", "Assegno"), ("pagoPA", "pagoPA")] {
                    if ui.selectable_label(st.metodo == v, n).clicked() {
                        st.metodo = v.to_string();
                    }
                }
            });
            egui::Grid::new("g_guid2").num_columns(2).show(ui, |ui| {
                campo(ui, "Importo versato (€)", &mut st.importo);
                campo(ui, "Data pagamento (GG/MM/AAAA)", &mut st.data);
                ui.label("Conto corrente");
                scegli(ui, "gu_cc", &mut st.conto, conti, "");
                ui.end_row();
                campo(ui, "Riferimento del pagamento", &mut st.rif_pagamento);
                campo(ui, "Riferimento documento", &mut st.rif_documento);
            });
            ui.horizontal(|ui| {
                ui.label("Ricevuta");
                ui.selectable_value(&mut st.ricevuta, 0, "Nessuna");
                ui.selectable_value(&mut st.ricevuta, 1, "Singola");
                ui.selectable_value(&mut st.ricevuta, 2, "Doppia copia");
            });
            spese_incasso_ui(c, st, ui);
        }
        _ => {
            let nome = persone.iter().find(|x| Some(x.0) == st.persona).map(|x| x.1.clone()).unwrap_or_default();
            let importo = parse_eur(&st.importo).unwrap_or(0);
            ui.label(RichText::new("Riepilogo").size(19.0).family(tema::grassetto_famiglia()));
            for (k, v) in [("Condòmino", nome), ("Rate", format!("{} selezionate", st.per_rata.len())), ("Metodo", st.metodo.clone()), ("Data", st.data.clone()), ("Importo", format_eur(importo))] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(k).color(pal().muto));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(v).family(tema::grassetto_famiglia())));
                });
            }
            if importo != tot_sel && tot_sel > 0 {
                ui.colored_label(ARANCIO, format!("L'importo ({}) è diverso dalle rate selezionate ({}): la differenza va al Salvadanaio o resta da versare.", format_eur(importo), format_eur(tot_sel)));
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if st.passo > 0 && ui.button("← Indietro").clicked() {
            st.passo -= 1;
        }
        let pronto = match st.passo {
            0 => st.persona.is_some(),
            1 => !st.per_rata.is_empty(),
            2 => parse_eur(&st.importo).map(|x| x > 0).unwrap_or(false) && data_iso(&st.data).is_some(),
            _ => true,
        };
        if st.passo < 3 {
            if ui.add_enabled(pronto, egui::Button::new("Avanti →")).clicked() {
                st.passo += 1;
            }
        } else if elenco::primario(ui, "Conferma versamento") {
            let (Some(pers), Some(d), Some(importo)) = (st.persona, data_iso(&st.data), parse_eur(&st.importo)) else {
                c.errore("Controlla data e importo");
                return;
            };
            let distribuzione: Vec<(i64, Cents)> = aperte.iter().filter_map(|r| st.per_rata.get(&r.rata_id).and_then(|t| parse_eur(t)).filter(|x| *x > 0).map(|x| (r.rata_id, x))).collect();
            let n = NuovoIncasso {
                condominio_id: c.cond,
                persona_id: pers,
                conto_corrente_id: st.conto,
                data: d,
                importo,
                distribuzione: Some(distribuzione),
                metodo: st.metodo.clone(),
                rif_pagamento: st.rif_pagamento.clone(),
                rif_documento: st.rif_documento.clone(),
                imputa_accessori: st.accessori,
                ..Default::default()
            };
            let r = c.db.registra_incasso(&n);
            if let Some(id) = c.esito(r, "Versamento registrato") {
                registra_spese_incasso(c, st, &data_iso(&st.data).unwrap_or_else(oggi_iso));
                if st.ricevuta > 0 {
                    match c.db.html_ricevuta_incasso(id) {
                        Ok(h) => apri_html(c, "ricevuta", &h),
                        Err(e) => c.err(e),
                    }
                }
                st.per_rata.clear();
                st.importo.clear();
                st.rif_pagamento.clear();
                st.rif_documento.clear();
                st.passo = 0;
            }
        }
    });
}

/// Opzione «Addebita spese d'incasso»: una commissione (es. del bollettino) pagata al fornitore con il conto del versamento.
fn spese_incasso_ui(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    ui.checkbox(&mut st.spese_inc, "Addebita spese d'incasso (commissione pagata a un fornitore)");
    if st.spese_inc {
        let forn: Vec<(i64, String)> = c.db.elenco_fornitori(c.cond).unwrap_or_default().iter().map(|f| (f.id, f.ragione_sociale.clone())).collect();
        ui.horizontal(|ui| {
            ui.label("Importo (€)");
            ui.add(egui::TextEdit::singleline(&mut st.spese_imp).desired_width(80.0));
            ui.label("Fornitore");
            scegli(ui, "inc_sp_forn", &mut st.spese_forn, &forn, "");
        });
    }
}

/// Registra e paga la spesa d'incasso, se richiesta (stesso conto e stessa data del versamento).
fn registra_spese_incasso(c: &mut Ctx, st: &mut Stato, data: &str) {
    if !st.spese_inc {
        return;
    }
    let (Some(es), Some(forn), Some(imp), Some(cc)) = (c.esercizio, st.spese_forn, parse_eur(&st.spese_imp), st.conto) else {
        c.errore("Versamento registrato, ma le spese d'incasso no: indica importo e fornitore");
        return;
    };
    if imp <= 0 {
        return;
    }
    let n = crate::fornitori::NuovaFattura {
        condominio_id: c.cond,
        esercizio_id: es,
        fornitore_id: forn,
        voce_id: None,
        numero: format!("incasso {}", data_it(data)),
        data: data.to_string(),
        descrizione: "Spese d'incasso".into(),
        imponibile: imp,
        iva: 0,
    };
    let r = c.db.registra_fattura(&n).and_then(|id| c.db.paga_fattura(id, data, cc));
    if c.esito(r, "Spese d'incasso registrate e pagate").is_some() {
        st.spese_inc = false;
        st.spese_imp.clear();
    }
}

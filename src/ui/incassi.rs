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
            accessori: true,
            add_descr: "Spese di sollecito".into(),
            add_importo: String::new(),
            multipla: false,
            righe_multi: vec![RigaMulti::default(); 5],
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
        ui.selectable_value(&mut st.multipla, false, "Un condòmino");
        ui.selectable_value(&mut st.multipla, true, "Più versamenti insieme");
    });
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
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("Dovuto: {}", format_eur(sit.dovuto)));
        ui.separator();
        ui.label(format!("Versato: {}", format_eur(sit.versato)));
        ui.separator();
        ui.label(RichText::new(format!("Residuo: {}", format_eur(sit.residuo))).strong().family(tema::grassetto_famiglia()).color(if sit.residuo > 0 { ARANCIO } else { VERDE }));
        ui.separator();
        ui.label(RichText::new(format!("Salvadanaio: {}", format_eur(sit.salvadanaio))).strong().family(tema::grassetto_famiglia()));
    });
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
        0 => registra(c, st, ui, pers, &conti, sit.salvadanaio),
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
        egui::Grid::new("g_man").striped(true).num_columns(5).show(ui, |ui| {
            for h in ["Piano", "Rata", "Scadenza", "Residuo", "Importo da imputare"] {
                ui.strong(h);
            }
            ui.end_row();
            for r in &aperte {
                ui.label(&r.piano);
                ui.label(r.numero.to_string());
                ui.label(data_it(&r.scadenza));
                ui.label(format_eur(r.residuo()));
                let e = st.per_rata.entry(r.rata_id).or_default();
                ui.add(egui::TextEdit::singleline(e).desired_width(100.0).hint_text("0,00"));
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
                };
                let r = c.db.registra_incasso(&n);
                if c.esito(r, "Incasso registrato").is_some() {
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
    egui::Grid::new("t_storico").striped(true).num_columns(11).show(ui, |ui| {
        for h in ["Data", "Metodo", "Versato", "Da Salvadanaio", "Capitale", "Spese e interessi", "Eccedenza", "Stato", "Allegati", "", ""] {
            ui.strong(h);
        }
        ui.end_row();
        for i in c.db.elenco_incassi(c.cond, Some(pers)).unwrap_or_default() {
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
            if r.persona.is_none() && r.importo.trim().is_empty() {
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

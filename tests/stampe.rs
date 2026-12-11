//! Stampe da consegnare ai condòmini: rendiconto, preventivo, bilanci individuali.

use condominio::Db;

fn demo() -> (Db, i64, i64) {
    let db = Db::in_memoria().unwrap();
    let cond = db.carica_demo().unwrap();
    let es = db.elenco_esercizi(cond).unwrap().first().unwrap().id;
    (db, cond, es)
}

#[test]
fn rendiconto_ha_le_tre_parti_di_legge() {
    let (db, _, es) = demo();
    let h = db.html_rendiconto(es).unwrap();
    for parte in ["Registro di contabilità", "Riepilogo finanziario", "Nota sintetica esplicativa", "Conto economico", "Riparto fra i condòmini"] {
        assert!(h.contains(parte), "manca la sezione «{parte}»");
    }
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/rendiconto.html"), &h).unwrap();
    }
}

#[test]
fn preventivo_mostra_voci_riparto_e_rate() {
    let (db, _, es) = demo();
    let h = db.html_preventivo(es).unwrap();
    assert!(h.contains("Spese previste") && h.contains("Riparto del preventivo"));
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/preventivo.html"), &h).unwrap();
    }
}

#[test]
fn bilanci_individuali_uno_per_condomino_e_quadrano() {
    let (db, cond, es) = demo();
    let tutti = db.html_individuali(es).unwrap();
    let persone = db.posizioni_esercizio(es, condominio::rendiconto::Base::Consuntivo).unwrap();
    assert!(!persone.is_empty());
    assert_eq!(tutti.matches("<section class=\"pag\">").count(), persone.len());
    // la somma delle quote individuali coincide con il totale ripartito per condomino
    let quote = db.quote_consuntivo(es).unwrap();
    for p in &persone {
        let q = quote.iter().find(|q| q.persona_id == p.persona_id).map(|q| q.consuntivo).unwrap_or(0);
        assert!((p.totale() - q).abs() <= 100, "{}: dettaglio {} contro quota {}", p.persona, p.totale(), q);
    }
    let singolo = db.html_individuale(es, persone[0].persona_id).unwrap();
    assert!(singolo.contains("La sua situazione contabile"));
    let _ = cond;
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/individuali.html"), &tutti).unwrap();
    }
}

#[test]
fn situazione_versamenti_generale_e_individuale() {
    let (db, _, es) = demo();
    let h = db.html_situazione_versamenti(es, false).unwrap();
    assert!(h.contains("Riepilogo per condòmino") && h.contains("Rata per rata"));
    let solo = db.html_situazione_versamenti(es, true).unwrap();
    assert!(solo.contains("limitata ai condòmini"));
    let persone = db.posizioni_esercizio(es, condominio::rendiconto::Base::Consuntivo).unwrap();
    let ind = db.html_versamenti_persona(es, persone[0].persona_id).unwrap();
    assert!(ind.contains("I versamenti registrati"));
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/versamenti.html"), &h).unwrap();
        std::fs::write(format!("{dir}/versamenti_persona.html"), &ind).unwrap();
    }
}

/// Prepara un archivio di esempio per guardare le schermate (solo se STAMPE_DB è impostata).
#[test]
fn prepara_archivio_di_esempio() {
    if let Ok(p) = std::env::var("STAMPE_DB") {
        let _ = std::fs::remove_file(&p);
        let db = Db::apri(std::path::Path::new(&p), &std::env::temp_dir().join("arch-demo")).unwrap();
        db.carica_demo().unwrap();
    }
}

#[test]
fn bollettini_postali_avviso_modulo_e_prova() {
    use condominio::bollettini::*;
    assert_eq!(importo_in_lettere(123_456), "milleduecentotrentaquattro/56");
    assert_eq!(importo_in_lettere(2_100), "ventuno/00");
    assert_eq!(importo_in_lettere(8_000_050), "ottantamila/50");
    assert_eq!(importo_in_lettere(100_000_000), "unmilione/00");
    assert_eq!(numero_conto_postale("IT00 A 07601 03200 000012345678").as_deref(), Some("000012345678"));
    assert!(numero_conto_postale("IT60X0542811101000000123456").is_none());

    let (db, cond, es) = demo();
    // il conto del demo non è postale: errore chiaro
    let piano = db.elenco_piani(es).unwrap().into_iter().find(|p| p.stato == "attivo").unwrap();
    let mut o = OpzioniBollettino { piano_id: piano.id, numero_rata: 3, modo: ModoBollettino::Avviso, modulo: ModuloPostale::Td123, dx: 0.0, dy: 0.0 };
    let e = db.html_bollettini(&o).unwrap_err().to_string();
    assert!(e.contains("BancoPosta"), "{e}");
    db.crea_conto_corrente(cond, "Conto postale", "IT00A0760103200000012345678").unwrap();
    let h = db.html_bollettini(&o).unwrap();
    assert!(h.contains("000012345678") && h.contains("Avviso di pagamento") && h.contains("non è un bollettino postale"));
    o.modo = ModoBollettino::SuModulo;
    let m = db.html_bollettini(&o).unwrap();
    assert!(m.contains("class=\"foglio\"") && m.contains("000012345678"));
    o.modulo = ModuloPostale::Td451;
    assert!(!db.html_bollettini(&o).unwrap().contains("000012345678"), "il TD 451 ha già il conto stampato");
    o.modo = ModoBollettino::Prova;
    let p = db.html_bollettini(&o).unwrap();
    assert!(p.contains("PAGINA DI PROVA"));
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        o.modulo = ModuloPostale::Td123;
        std::fs::write(format!("{dir}/bollettino_prova.html"), db.html_bollettini(&o).unwrap()).unwrap();
        o.modo = ModoBollettino::SuModulo;
        std::fs::write(format!("{dir}/bollettino_modulo.html"), db.html_bollettini(&o).unwrap()).unwrap();
        o.modo = ModoBollettino::Avviso;
        std::fs::write(format!("{dir}/bollettino_avviso.html"), db.html_bollettini(&o).unwrap()).unwrap();
    }
}

#[test]
fn situazione_patrimoniale_quadra() {
    let (db, cond, es) = demo();
    let p = db.patrimonio(cond, es, &condominio::util::oggi_iso()).unwrap();
    assert_eq!(p.attivita(), p.debiti() + p.totale_fondi() + p.avanzo());
    let h = db.html_situazione_patrimoniale(es).unwrap();
    assert!(h.contains("TOTALE ATTIVITÀ") && h.contains("TOTALE A PAREGGIO") && h.contains("Crediti verso i condòmini"));
    let r = db.html_rendiconto(es).unwrap();
    assert!(r.contains("TOTALE A PAREGGIO"));
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/patrimoniale.html"), h).unwrap();
    }
}

#[test]
fn convocazione_e_verbale_assemblea() {
    use condominio::assemblee::*;
    use condominio::convocazione::*;
    let (db, cond, es) = demo();
    let tab = db.elenco_tabelle(cond).unwrap()[0].id;
    let base = |tipo: &str, modalita: &str| Assemblea {
        condominio_id: cond,
        esercizio_id: Some(es),
        tipo: tipo.into(),
        modalita: modalita.into(),
        luogo: "Sala condominiale, via Roma 10".into(),
        data_prima: "10/02/2027".into(),
        ora_prima: "08:00".into(),
        data_seconda: Some("12/02/2027".into()),
        ora_seconda: "18:30".into(),
        tabella_id: Some(tab),
        ..Default::default()
    };
    // ---- straordinaria online: senza link e motivo ci sono rilievi
    let s = db.salva_assemblea(&base("straordinaria", "online")).unwrap();
    db.salva_punto(&Punto { assemblea_id: s, titolo: "Rifacimento del tetto".into(), maggioranza: "qualificata".into(), tipo_delibera: "straordinaria".into(), ..Default::default() }).unwrap();
    let r = db.verifica_convocazione(s).unwrap();
    assert!(r.iter().any(|x| x.grave && x.testo.contains("collegamento")));
    assert!(r.iter().any(|x| x.testo.contains("motivo")));
    db.salva_dati_assemblea(s, &DatiAssemblea { convocata_da: "amministratore".into(), motivo: "Infiltrazioni dal tetto".into(), link: "https://meet.example/xyz".into(), data_avviso: "01/02/2027".into(), ..Default::default() }).unwrap();
    let h = db.html_convocazione(s).unwrap();
    assert!(h.contains("assemblea straordinaria") && h.contains("Infiltrazioni dal tetto") && h.contains("meet.example") && h.contains("Seconda convocazione"));

    // ---- ordinaria
    let id = db.salva_assemblea(&base("ordinaria", "presenza")).unwrap();
    for (t, m, k) in [("Approvazione del rendiconto 2026", "ordinaria", "rendiconto"), ("Approvazione del preventivo 2027", "ordinaria", "preventivo"), ("Conferma dell'amministratore", "qualificata", "altro")] {
        db.salva_punto(&Punto { assemblea_id: id, titolo: t.into(), maggioranza: m.into(), tipo_delibera: k.into(), ..Default::default() }).unwrap();
    }
    // avviso spedito troppo tardi
    db.salva_dati_assemblea(id, &DatiAssemblea { convocata_da: "amministratore".into(), data_avviso: "07/02/2027".into(), ..Default::default() }).unwrap();
    assert!(db.verifica_convocazione(id).unwrap().iter().any(|x| x.grave && x.testo.contains("Preavviso insufficiente")));
    assert!(db.convoca_assemblea(id, chrono::NaiveDate::from_ymd_opt(2027, 2, 7).unwrap()).is_err());
    db.salva_dati_assemblea(id, &DatiAssemblea { convocata_da: "amministratore".into(), data_avviso: "01/02/2027".into(), documentazione: "Rendiconto consultabile presso lo studio".into(), ..Default::default() }).unwrap();
    let dest = db.destinatari_assemblea(id).unwrap();
    assert!(dest.len() >= 2);
    assert!(db.verifica_convocazione(id).unwrap().iter().any(|x| x.testo.contains("Invio non registrato")));
    assert_eq!(db.registra_invio_a_tutti(id, "pec", "01/02/2027").unwrap(), dest.len());
    assert!(!db.verifica_convocazione(id).unwrap().iter().any(|x| x.grave), "{:?}", db.verifica_convocazione(id).unwrap());
    // un invio in ritardo viene segnalato
    db.registra_invio(id, dest[0].persona_id, "email", "08/02/2027").unwrap();
    assert!(db.verifica_convocazione(id).unwrap().iter().any(|x| x.grave && x.testo.contains("oltre il termine")));
    db.registra_invio(id, dest[0].persona_id, "mano", "02/02/2027").unwrap();
    let ind = db.html_convocazioni_individuali(id).unwrap();
    assert_eq!(ind.matches("MODELLO DI DELEGA").count(), dest.len());
    assert!(ind.contains("non possono essere conferite all'amministratore"));
    let reg = db.html_registro_invii(id).unwrap();
    assert!(reg.contains("Consegna a mano") && reg.contains("PEC") && reg.contains("nei termini"));
    db.convoca_assemblea(id, chrono::NaiveDate::from_ymd_opt(2027, 2, 1).unwrap()).unwrap();

    // ---- svolgimento in seconda convocazione e verbale
    assert!(db.html_verbale(id).is_err(), "il verbale esiste solo dopo lo svolgimento");
    let unita = db.elenco_unita(cond).unwrap();
    for u in unita.iter().take(3) {
        db.imposta_presenza(id, u.id, if u.id == unita[1].id { "Delegato Test" } else { "" }).unwrap();
    }
    db.apri_assemblea(id, 2, "Presidente Prova", "Segretario Prova").unwrap();
    let punti = db.elenco_punti(id).unwrap();
    db.salva_dati_punto(punti[0].id, &DatiPunto { discussione: "Il presidente illustra il rendiconto.".into(), dichiarazioni: "Il condomino chiede un chiarimento sulle spese di pulizia.".into(), delibera_testo: "L'assemblea approva il rendiconto 2026.".into() }).unwrap();
    db.voto_a_tutti_i_presenti(punti[0].id, "favorevole").unwrap();
    db.salva_dati_assemblea(id, &DatiAssemblea { ora_chiusura: "19:45".into(), dichiarazioni: "Nessuna altra dichiarazione.".into(), data_avviso: "01/02/2027".into(), convocata_da: "amministratore".into(), prima_deserta: "Nessun condomino presente.".into(), ..Default::default() }).unwrap();
    let v = db.html_verbale(id).unwrap();
    for atteso in ["Verbale di prima convocazione deserta", "Verbale di assemblea ordinaria", "Delegato Test", "per delega", "Il presidente illustra", "L&#39;assemblea approva il rendiconto", "DELIBERA APPROVATA", "senza che si sia proceduto a votazione", "19:45", "Presidente Prova", "regolarmente costituita", "art. 66 c. 6"] {
        let alt = atteso.replace("&#39;", "'");
        assert!(v.contains(atteso) || v.contains(&alt), "manca «{atteso}»");
    }
    db.verbalizza_assemblea(id).unwrap();
    assert!(db.salva_dati_assemblea(id, &DatiAssemblea::default()).is_err());
    let rv = db.html_registro_verbali(cond).unwrap();
    assert!(rv.contains("Registro dei verbali") && rv.contains("Presidente Prova"));
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/conv_generica.html"), db.html_convocazione(s).unwrap()).unwrap();
        std::fs::write(format!("{dir}/conv_individuali.html"), ind).unwrap();
        std::fs::write(format!("{dir}/conv_registro.html"), reg).unwrap();
        std::fs::write(format!("{dir}/verbale.html"), v).unwrap();
        std::fs::write(format!("{dir}/registro_verbali.html"), rv).unwrap();
    }
}

#[test]
fn le_stampe_hanno_la_copertina_ma_le_lettere_no() {
    let (db, cond, es) = demo();
    let h = db.html_rendiconto(es).unwrap();
    assert!(h.contains("class=\"copertina\""));
    assert!(h.contains("Cosa contiene"));
    assert!(db.html_testo(cond, "Verbale di assemblea", "testo").unwrap().find("class=\"copertina\"").is_none());
    db.imposta("stampe_copertina", "0").unwrap();
    assert!(!db.html_rendiconto(es).unwrap().contains("class=\"copertina\""));
}

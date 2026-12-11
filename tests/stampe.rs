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

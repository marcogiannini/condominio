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

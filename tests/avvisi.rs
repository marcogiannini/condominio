//! Avvisi di pagamento numerati, registrazione per numero, competenza e riferimenti, ripartizione proporzionale.

use condominio::bollettini::*;
use condominio::incassi::*;
use condominio::Db;

fn demo() -> (Db, i64, i64) {
    let db = Db::in_memoria().unwrap();
    let cond = db.carica_demo().unwrap();
    let es = db.elenco_esercizi(cond).unwrap().first().unwrap().id;
    db.crea_conto_corrente(cond, "Conto postale", "IT00A0760103200000012345678").unwrap();
    (db, cond, es)
}

/// Piano attivo e prima rata che ha ancora qualcuno da far pagare.
fn rata_da_pagare(db: &Db, es: i64) -> (i64, i64) {
    let piano = db.elenco_piani(es).unwrap().into_iter().find(|p| p.stato == "attivo").unwrap();
    for n in 1..=piano.n_rate {
        if !db.residui_rata(piano.id, n).unwrap().is_empty() {
            return (piano.id, n);
        }
    }
    panic!("nessuna rata da pagare nel demo");
}

fn opzioni(piano: i64, rata: i64) -> OpzioniBollettino {
    OpzioniBollettino { piano_id: piano, numero_rata: rata, modo: ModoBollettino::Avviso, modulo: ModuloPostale::Td123, dx: 0.0, dy: 0.0 }
}

#[test]
fn riconosce_il_numero_dell_avviso_da_testi_diversi() {
    for (t, n) in [("67", 67), ("Ric 67", 67), ("avv. n. 67", 67), ("AVV-0067", 67), (" Avv. 12 saldo rata 3", 3)] {
        assert_eq!(numero_avviso_da_testo(t), Some(n), "{t}");
    }
    assert_eq!(numero_avviso_da_testo("nessun numero"), None);
}

#[test]
fn la_ripartizione_proporzionale_non_perde_centesimi() {
    let (q, avanzo) = ripartisci_proporzionale(1_000, &[3_000, 1_000, 2_000]);
    assert_eq!(q.iter().sum::<i64>(), 1_000);
    assert_eq!(avanzo, 0);
    assert!(q[0] > q[2] && q[2] > q[1]);
    let (q, avanzo) = ripartisci_proporzionale(1, &[100, 100, 100]);
    assert_eq!((q.iter().sum::<i64>(), avanzo), (1, 0));
    // tutto il dovuto e oltre: avanza il resto
    let (q, avanzo) = ripartisci_proporzionale(10_000, &[3_000, 1_000]);
    assert_eq!((q, avanzo), (vec![3_000, 1_000], 6_000));
    let (q, avanzo) = ripartisci_proporzionale(0, &[100]);
    assert_eq!((q, avanzo), (vec![0], 0));
}

#[test]
fn gli_avvisi_sono_numerati_riusati_e_si_incassano_per_numero() {
    let (db, cond, es) = demo();
    let (piano, rata) = rata_da_pagare(&db, es);
    let chi = db.residui_rata(piano, rata).unwrap();
    assert!(!chi.is_empty());

    let h = db.html_bollettini(&opzioni(piano, rata)).unwrap();
    assert!(h.contains("Avviso di pagamento n. 1 "), "il primo avviso porta il numero 1");
    assert!(h.contains("Avv. 1"), "il numero compare anche nella causale");
    let avvisi = db.elenco_avvisi(cond, Some("emesso")).unwrap();
    assert_eq!(avvisi.len(), chi.len());

    // ristampare non crea nuovi numeri
    db.html_bollettini(&opzioni(piano, rata)).unwrap();
    assert_eq!(db.elenco_avvisi(cond, None).unwrap().len(), chi.len());

    // ricerca con testi diversi
    let av = db.cerca_avviso(cond, "Ric 1").unwrap();
    assert_eq!(av.numero, 1);
    assert!(db.cerca_avviso(cond, "avv 9999").is_err());
    assert!(db.cerca_avviso(cond, "niente").is_err());

    // incasso per numero: versa esattamente quanto dice l'avviso
    let conto = db.elenco_conti_correnti(cond).unwrap()[0].0;
    let prima = db.situazione_persona(cond, av.persona_id).unwrap().versato;
    let inc = db.registra_avviso(av.id, "2026-03-05", Some(conto), "bollettino", "CCP 123").unwrap();
    let dopo = db.situazione_persona(cond, av.persona_id).unwrap().versato;
    assert_eq!(dopo - prima, av.importo);
    let av2 = db.cerca_avviso(cond, &av.numero.to_string()).unwrap();
    assert_eq!((av2.stato.as_str(), av2.incasso_id), ("incassato", Some(inc)));

    // la competenza è la scadenza della rata; ricevuta con numero avviso e riferimento
    let ric = db.html_ricevuta_incasso(inc).unwrap();
    assert!(ric.contains("Avviso di pagamento n. 1"));
    assert!(ric.contains("CCP 123"));
    assert!(ric.contains("Data di competenza"));

    // non si incassa due volte
    assert!(db.registra_avviso(av.id, "2026-03-06", Some(conto), "bollettino", "").is_err());
    // un nuovo avviso non riusa il numero di quello incassato
    db.html_bollettini(&opzioni(piano, rata)).unwrap();
    assert_eq!(db.elenco_avvisi(cond, Some("emesso")).unwrap().len(), chi.len() - 1);

    // lo storno rimette l'avviso da incassare
    db.storna_incasso(inc, "2026-03-07").unwrap();
    assert_eq!(db.cerca_avviso(cond, "1").unwrap().stato, "emesso");
    assert_eq!(db.situazione_persona(cond, av.persona_id).unwrap().versato, prima);
    db.registra_avviso(av.id, "2026-03-08", Some(conto), "bollettino", "").unwrap();

    // annullare solo se ancora da incassare
    let altro = db.elenco_avvisi(cond, Some("emesso")).unwrap().into_iter().next().unwrap();
    db.annulla_avviso(altro.id).unwrap();
    assert!(db.annulla_avviso(altro.id).is_err());
    assert!(db.registra_avviso(altro.id, "2026-03-08", Some(conto), "bollettino", "").is_err());
}

#[test]
fn il_numero_dell_avviso_nella_causale_guida_l_abbinamento_bancario() {
    let (db, cond, es) = demo();
    let (piano, rata) = rata_da_pagare(&db, es);
    db.html_bollettini(&opzioni(piano, rata)).unwrap();
    let av = db.elenco_avvisi(cond, Some("emesso")).unwrap().into_iter().last().unwrap();
    let conto = db.elenco_conti_correnti(cond).unwrap()[0].0;
    let csv = format!("Data;Descrizione;Importo\n10/03/2026;BOLLETTINO CCP Avv. {} saldo;{},{:02}\n", av.numero, av.importo / 100, av.importo % 100);
    db.importa_estratto(cond, conto, &csv).unwrap();
    let mov = db.elenco_movimenti_banca(cond, Some("da_abbinare")).unwrap().into_iter().find(|m| m.descrizione.contains("Avv.")).unwrap();
    let p = db.suggerisci_abbinamenti(mov.id).unwrap();
    assert_eq!(p[0].riferimento_id, av.persona_id);
    assert!(p[0].etichetta.contains(&format!("Avviso n. {}", av.numero)), "{:?} / {}", p, av.numero);
}

#[test]
fn imputazione_proporzionale_competenza_e_riferimenti() {
    let (db, cond, es) = demo();
    let (piano, rata) = rata_da_pagare(&db, es);
    let (persona, _, residuo) = db.residui_rata(piano, rata).unwrap().remove(0);
    let conto = db.elenco_conti_correnti(cond).unwrap()[0].0;
    let base = NuovoIncasso { condominio_id: cond, persona_id: persona, conto_corrente_id: Some(conto), data: "2026-03-01".into(), importo: residuo / 2, metodo: "assegno".into(), ordine: Ordine::Proporzionale, ..Default::default() };
    let imp = db.anteprima_imputazione(&base, base.importo).unwrap();
    assert_eq!(imp.capitale.iter().map(|x| x.1).sum::<i64>(), base.importo);
    assert_eq!(imp.resto, 0);

    // data di competenza non valida: rifiutata; valida: conservata nella ricevuta insieme ai riferimenti
    let mut n = base.clone();
    n.data_competenza = Some("non è una data".into());
    assert!(db.registra_incasso(&n).is_err());
    n.data_competenza = Some("2026-01-31".into());
    n.rif_pagamento = "assegno n. 4455".into();
    n.rif_documento = "quietanza 12".into();
    let id = db.registra_incasso(&n).unwrap();
    let r = db.html_ricevuta_incasso(id).unwrap();
    assert!(r.contains("31/01/2026") && r.contains("assegno n. 4455") && r.contains("quietanza 12"));
}

#[test]
fn registrazione_in_blocco_di_una_rata() {
    let (db, cond, es) = demo();
    let (piano, rata) = rata_da_pagare(&db, es);
    let conto = db.elenco_conti_correnti(cond).unwrap()[0].0;
    let incassi: Vec<NuovoIncasso> = db
        .residui_rata(piano, rata)
        .unwrap()
        .into_iter()
        .map(|(p, _, x)| NuovoIncasso { condominio_id: cond, persona_id: p, conto_corrente_id: Some(conto), data: "2026-03-01".into(), importo: x, piano_id: Some(piano), metodo: "bonifico".into(), ..Default::default() })
        .collect();
    db.registra_incassi_multipli(&incassi).unwrap();
    assert!(db.residui_rata(piano, rata).unwrap().is_empty(), "dopo i versamenti nessuno deve più la rata");
}

/// Prepara un archivio di esempio con avvisi emessi per guardare le schermate (solo se AVVISI_DB è impostata).
#[test]
fn prepara_archivio_con_avvisi() {
    if let Ok(p) = std::env::var("AVVISI_DB") {
        let _ = std::fs::remove_file(&p);
        let db = Db::apri(std::path::Path::new(&p), &std::env::temp_dir().join("arch-avvisi")).unwrap();
        let cond = db.carica_demo().unwrap();
        let es = db.elenco_esercizi(cond).unwrap().first().unwrap().id;
        db.crea_conto_corrente(cond, "Conto postale", "IT00A0760103200000012345678").unwrap();
        let (piano, rata) = rata_da_pagare(&db, es);
        db.html_bollettini(&opzioni(piano, rata)).unwrap();
    }
}

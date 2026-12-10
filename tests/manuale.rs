//! Funzioni avanzate: attribuzione proprietario/conduttore, eccezioni, subentri, esercizi, fondi.

use condominio::anagrafica::*;
use condominio::attribuzione::Coefficienti;
use condominio::esercizi::RegolaSuccessivo;
use condominio::fondi::{Fondo, Risorsa};
use condominio::preventivo::*;
use condominio::util::*;
use condominio::Db;

struct S {
    db: Db,
    cond: i64,
    es: i64,
    cc: i64,
    rossi: i64,
    bianchi: i64,
    verdi: i64,
    inq: i64,
    unita: Vec<i64>,
    voce: i64,
    tab: i64,
    delibera: i64,
}

fn persona(db: &Db, cognome: &str) -> i64 {
    db.salva_persona(&Persona { tipo: "fisica".into(), nome: "X".into(), cognome: cognome.into(), ..Default::default() }).unwrap()
}

fn scenario() -> S {
    let db = Db::in_memoria().unwrap();
    let cond = db.salva_condominio(&Condominio { nome: "Condominio Test".into(), ..Default::default() }).unwrap();
    let cc = db.crea_conto_corrente(cond, "Banca", "").unwrap();
    let (rossi, bianchi, verdi, inq) = (persona(&db, "Rossi"), persona(&db, "Bianchi"), persona(&db, "Verdi"), persona(&db, "Inquilino"));
    let mut unita = vec![];
    for i in ["1", "2", "3"] {
        unita.push(db.salva_unita(&Unita { condominio_id: cond, scala: "A".into(), interno: i.into(), tipo: "appartamento".into(), ..Default::default() }).unwrap());
    }
    db.aggiungi_titolarita(unita[0], rossi, "proprietario", 1_000_000, false).unwrap();
    db.aggiungi_titolarita(unita[1], bianchi, "proprietario", 1_000_000, false).unwrap();
    db.aggiungi_titolarita(unita[2], verdi, "proprietario", 1_000_000, false).unwrap();
    db.aggiungi_titolarita(unita[2], inq, "inquilino", 1_000_000, false).unwrap();
    let tab = db.salva_tabella(&Tabella { condominio_id: cond, codice: "A".into(), nome: "Proprietà".into(), totale_micro: 1_000_000, ..Default::default() }).unwrap();
    for (u, m) in unita.iter().zip(["400", "350", "250"]) {
        db.imposta_millesimo(tab, *u, parse_millesimi(m).unwrap()).unwrap();
    }
    let es = db.salva_esercizio(&Esercizio { condominio_id: cond, nome: "2026".into(), dal: "01/01/2026".into(), al: "31/12/2026".into(), stato: "aperto".into(), ..Default::default() }).unwrap();
    let voce = db.salva_voce(&VoceSpesa { esercizio_id: es, codice: "1".into(), descrizione: "Acqua".into(), importo_cents: 146_000, tabella_id: Some(tab), ..Default::default() }).unwrap();
    let delibera = db.salva_delibera(&Delibera { condominio_id: cond, esercizio_id: Some(es), data: "10/01/2026".into(), tipo: "preventivo".into(), oggetto: "Preventivo".into(), riferimento: "Verbale 10/01/2026".into(), ..Default::default() }).unwrap();
    S { db, cond, es, cc, rossi, bianchi, verdi, inq, unita, voce, tab, delibera }
}

fn piano(s: &S, n: i64) -> i64 {
    let p = s.db.crea_piano(&Piano { esercizio_id: s.es, nome: "Ordinario".into(), tipo: "ordinario".into(), delibera_id: Some(s.delibera), n_rate: n, prima_scadenza: "31/01/2026".into(), cadenza_mesi: 1, ..Default::default() }).unwrap();
    s.db.imposta_voce_piano(p, s.voce, 146_000).unwrap();
    p
}

fn da_pagare(s: &S, p: i64, persona: i64) -> Cents {
    s.db.calcola_rate(p).unwrap().iter().filter(|r| r.persona_id == persona).map(|r| r.importo).sum()
}

#[test]
fn attribuzione_proprietario_conduttore_e_ruolo_assente() {
    let s = scenario();
    s.db.imposta_attribuzione_voce(s.voce, Some(Coefficienti { pr: 70, co: 30, us: 0, altro: 0 })).unwrap();
    let p = piano(&s, 1);
    // unità 3 (250‰ = 36.500): 70% al proprietario, 30% al conduttore
    assert_eq!(da_pagare(&s, p, s.verdi), 25_550);
    assert_eq!(da_pagare(&s, p, s.inq), 10_950);
    // unità 1 non ha conduttore: la quota del conduttore passa al proprietario (584,00 totali)
    assert_eq!(da_pagare(&s, p, s.rossi), 58_400);
    // somma = preventivo
    let tot: Cents = s.db.calcola_rate(p).unwrap().iter().map(|r| r.importo).sum();
    assert_eq!(tot, 146_000);
}

#[test]
fn eccezione_per_unita_e_propagazione() {
    let s = scenario();
    let figlia = s.db.salva_voce(&VoceSpesa { esercizio_id: s.es, parent_id: Some(s.voce), codice: "1.1".into(), descrizione: "Sottoconto".into(), importo_cents: 0, tabella_id: Some(s.tab), ..Default::default() }).unwrap();
    s.db.imposta_attribuzione_voce(s.voce, Some(Coefficienti { pr: 100, co: 0, us: 0, altro: 0 })).unwrap();
    // l'unità 3 paga tutto il conduttore, propagato ai sottoconti dello stesso conto
    let n = s.db.imposta_eccezione(s.voce, s.unita[2], Coefficienti { pr: 0, co: 100, us: 0, altro: 0 }, Some(false)).unwrap();
    assert_eq!(n, 2);
    assert_eq!(s.db.eccezioni_voce(figlia).unwrap().len(), 1);
    let p = piano(&s, 1);
    assert_eq!(da_pagare(&s, p, s.inq), 36_500);
    assert_eq!(da_pagare(&s, p, s.verdi), 0);
    s.db.rimuovi_eccezione(s.voce, s.unita[2]).unwrap();
    assert_eq!(da_pagare(&s, p, s.verdi), 36_500);
}

#[test]
fn subentro_ripartisce_il_consuntivo_per_giorni() {
    let s = scenario();
    // spesa effettiva 146.000 → unità 3 = 36.500 (365 giorni: 100 centesimi al giorno)
    s.db.registra_movimento_manuale(s.cond, s.cc, "2026-03-01", "Bolletta", -146_000, Some(s.voce)).unwrap();
    let nuovo = persona(&s.db, "Nuovo");
    // la proprietà passa a Nuovo dal 1° luglio (181 giorni a Verdi, 184 a Nuovo); l'inquilino resta
    s.db.effettua_subentro(s.unita[2], "proprietario", "01/07/2026", Some(nuovo)).unwrap();
    let q = s.db.quote_consuntivo(s.es).unwrap();
    let di = |p: i64| q.iter().find(|x| x.persona_id == p).map(|x| x.consuntivo).unwrap_or(0);
    assert_eq!(di(s.verdi), 18_100);
    assert_eq!(di(nuovo), 18_400);
    assert_eq!(di(s.rossi) + di(s.bianchi) + di(s.verdi) + di(nuovo) + di(s.inq), 146_000);
    // situazione subentri: giorni e percentuali
    let sit = s.db.situazione_subentri(s.es).unwrap();
    let r = sit.iter().find(|r| r.persona == "Verdi X").unwrap();
    assert_eq!(r.giorni, 181);
    assert!(r.al.is_some());
    // il proprietario non può restare vuoto
    assert!(s.db.effettua_subentro(s.unita[0], "proprietario", "01/08/2026", None).is_err());
    // unità sfitta: il conduttore esce
    s.db.effettua_subentro(s.unita[2], "inquilino", "01/09/2026", None).unwrap();
    assert!(s.db.html_situazione_subentri(s.es).unwrap().contains("Nuovo"));
}

#[test]
fn criterio_subentri_a_inizio_esercizio() {
    let s = scenario();
    s.db.registra_movimento_manuale(s.cond, s.cc, "2026-03-01", "Bolletta", -146_000, Some(s.voce)).unwrap();
    s.db.imposta_criterio_subentri(s.voce, "inizio").unwrap();
    let nuovo = persona(&s.db, "Nuovo");
    s.db.effettua_subentro(s.unita[2], "proprietario", "01/07/2026", Some(nuovo)).unwrap();
    let q = s.db.quote_consuntivo(s.es).unwrap();
    let verdi = q.iter().find(|x| x.persona_id == s.verdi).unwrap().consuntivo;
    assert_eq!(verdi, 36_500, "tutta la quota a chi era titolare all'inizio");
}

#[test]
fn esercizio_chiuso_blocca_modifiche_e_il_successivo_porta_i_saldi() {
    let s = scenario();
    s.db.registra_movimento_manuale(s.cond, s.cc, "2026-03-01", "Bolletta", -146_000, Some(s.voce)).unwrap();
    s.db.imposta_saldo_iniziale(s.es, s.bianchi, 0, 5_000).unwrap(); // Bianchi parte con 50 € di credito
    // preventivo gestione successiva: 105% del consuntivo
    s.db.imposta_regola_successivo(s.voce, &RegolaSuccessivo { base: "consuntivo".into(), ppm: 1_050_000, fisso: 0 }).unwrap();
    assert_eq!(s.db.preventivo_successivo(s.voce).unwrap(), 153_300);
    let nuovo = s.db.crea_esercizio_successivo(s.es, None).unwrap();
    let e = s.db.esercizio(nuovo).unwrap();
    assert_eq!((e.dal.as_str(), e.al.as_str(), e.nome.as_str()), ("2027-01-01", "2027-12-31", "2027"));
    let voci = s.db.elenco_voci(nuovo).unwrap();
    assert_eq!(voci.len(), 1);
    assert_eq!(voci[0].importo_cents, 153_300);
    assert_eq!(voci[0].tabella_id, Some(s.tab));
    // saldi: nessun versamento → ognuno resta debitore della propria spesa; Bianchi 50 − 511 = −461
    let sal = s.db.saldi_iniziali(nuovo).unwrap();
    let di = |p: i64| sal.iter().find(|x| x.persona_id == p).map(|x| x.importo).unwrap_or(0);
    assert_eq!(di(s.bianchi), 5_000 - 51_100);
    assert_eq!(di(s.rossi), -58_400);
    // non si crea due volte
    assert!(s.db.crea_esercizio_successivo(s.es, None).is_err());
    // chiusura con lucchetto
    s.db.chiudi_esercizio(s.es).unwrap();
    assert!(s.db.salva_voce(&VoceSpesa { esercizio_id: s.es, codice: "9".into(), descrizione: "Nuova".into(), ..Default::default() }).unwrap_err().to_string().contains("chiuso"));
    s.db.riapri_esercizio(s.es).unwrap();
    s.db.salva_voce(&VoceSpesa { esercizio_id: s.es, codice: "9".into(), descrizione: "Nuova".into(), ..Default::default() }).unwrap();
}

#[test]
fn rapporto_sul_preventivo_con_arrotondamento() {
    let s = scenario();
    s.db.registra_movimento_manuale(s.cond, s.cc, "2026-03-01", "Bolletta", -123_456, Some(s.voce)).unwrap();
    let nuovo = s.db.crea_esercizio_successivo(s.es, None).unwrap();
    // 102% del consuntivo precedente, arrotondato a 10 €
    let n = s.db.applica_rapporto_preventivo(nuovo, true, 1_020_000, 1_000).unwrap();
    assert_eq!(n, 1);
    assert_eq!(s.db.elenco_voci(nuovo).unwrap()[0].importo_cents, 126_000); // 1.259,25 → 1.260,00
}

#[test]
fn copia_conti_da_un_altro_condominio_abbina_le_tabelle_per_codice() {
    let s = scenario();
    let altro = s.db.salva_condominio(&Condominio { nome: "Altro".into(), ..Default::default() }).unwrap();
    let tab2 = s.db.salva_tabella(&Tabella { condominio_id: altro, codice: "A".into(), nome: "Proprietà".into(), totale_micro: 1_000_000, ..Default::default() }).unwrap();
    let es2 = s.db.salva_esercizio(&Esercizio { condominio_id: altro, nome: "2026".into(), dal: "01/01/2026".into(), al: "31/12/2026".into(), stato: "aperto".into(), ..Default::default() }).unwrap();
    let n = s.db.copia_conti_da(s.es, es2, &[s.voce]).unwrap();
    assert_eq!(n, 1);
    let v = s.db.elenco_voci(es2).unwrap();
    assert_eq!(v[0].tabella_id, Some(tab2));
    // seconda copia: nessun duplicato
    assert_eq!(s.db.copia_conti_da(s.es, es2, &[s.voce]).unwrap(), 0);
}

#[test]
fn fondi_accantonamento_utilizzo_smobilizzo_e_riallineamento() {
    let s = scenario();
    s.db.registra_movimento_manuale(s.cond, s.cc, "2026-01-02", "Saldo", 100_000, None).unwrap();
    let risorsa = Risorsa { id: s.cc, condominio_id: s.cond, nome: "Banca c/c".into(), tipo: "banca".into(), saldo_iniziale: 50_000, limite: 10_000, ..Default::default() };
    s.db.salva_risorsa(&risorsa).unwrap();
    assert_eq!(s.db.saldo_conto_corrente(s.cc).unwrap(), 150_000);
    let f = s.db.salva_fondo(&Fondo { condominio_id: s.cond, conto_corrente_id: Some(s.cc), nome: "Lavori facciata".into(), ..Default::default() }).unwrap();
    // l'accantonamento è una spesa dell'esercizio e non cambia il saldo della risorsa
    s.db.registra_operazione_fondo(s.cond, Some(s.es), f, "05/02/2026", "accantonamento", 30_000, "Accantonamento", Some(s.voce)).unwrap();
    assert_eq!(s.db.disponibilita_fondo(f).unwrap(), 30_000);
    assert_eq!(s.db.disponibilita_ordinaria(s.cc).unwrap(), 120_000);
    assert_eq!(s.db.consuntivo_voce(s.voce).unwrap(), 30_000);
    // non si può usare più di quanto c'è
    assert!(s.db.registra_operazione_fondo(s.cond, Some(s.es), f, "06/02/2026", "utilizzo", 40_000, "x", None).is_err());
    s.db.registra_operazione_fondo(s.cond, Some(s.es), f, "06/02/2026", "utilizzo", 10_000, "Acconto", None).unwrap();
    s.db.registra_operazione_fondo(s.cond, Some(s.es), f, "07/02/2026", "smobilizzo", 20_000, "Rientro", None).unwrap();
    assert_eq!(s.db.disponibilita_fondo(f).unwrap(), 0);
    assert!(s.db.elimina_fondo(f).is_err());
    // riallineamento: il saldo noto al 31/01 è 140.000 → il saldo di partenza si corregge di −10.000
    let d = s.db.riallinea_saldo(s.cc, "31/01/2026", 140_000).unwrap();
    assert_eq!(d, -10_000);
    assert_eq!(s.db.saldo_risorsa_al(s.cc, "2026-01-31").unwrap(), 140_000);
    // sconfinamento
    s.db.registra_movimento_manuale(s.cond, s.cc, "2026-02-10", "Pagamento", -200_000, None).unwrap();
    assert_eq!(s.db.sconfinamenti(s.cond).unwrap().len(), 1);
    // estratto conto con saldo progressivo
    let est = s.db.estratto_conto_risorsa(s.cc, None, None).unwrap();
    assert_eq!(est.last().unwrap().saldo, s.db.saldo_conto_corrente(s.cc).unwrap());
    assert!(s.db.html_estratto_conto_risorsa(s.cc, None, None).unwrap().contains("Pagamento"));
}

// ---------------------------------------------------------------- versamenti avanzati

use condominio::incassi::{NuovoIncasso, Ordine};

fn incasso(s: &S, persona: i64, data: &str, importo: Cents) -> NuovoIncasso {
    NuovoIncasso { condominio_id: s.cond, persona_id: persona, conto_corrente_id: Some(s.cc), data: data.into(), importo, metodo: "bonifico".into(), ..Default::default() }
}

#[test]
fn incasso_su_una_sola_unita_e_ordine_ordinarie_straordinarie() {
    let s = scenario();
    // Rossi possiede anche l'unità 2 (oltre alla 1): due unità, rate su entrambe
    s.db.aggiungi_titolarita(s.unita[1], s.rossi, "proprietario", 500_000, false).unwrap();
    let p = piano(&s, 2);
    s.db.attiva_piano(p).unwrap();
    let straord = s.db.crea_piano(&Piano { esercizio_id: s.es, nome: "Lavori".into(), tipo: "straordinario".into(), delibera_id: Some(s.delibera), n_rate: 1, prima_scadenza: "28/02/2026".into(), cadenza_mesi: 1, ..Default::default() }).unwrap();
    s.db.imposta_voce_piano(straord, s.voce, 10_000).unwrap();
    s.db.attiva_piano(straord).unwrap();

    // solo l'unità 2: l'imputazione automatica non tocca le rate dell'unità 1
    let mut n = incasso(&s, s.rossi, "2026-02-01", 1_000);
    n.unita_id = Some(s.unita[1]);
    let imp = s.db.anteprima_imputazione(&n, 1_000).unwrap();
    assert!(!imp.capitale.is_empty() && imp.capitale.iter().all(|(r, _)| r.unita_id == s.unita[1]));

    // ordine: con «prima le straordinarie» la prima rata imputata è del piano straordinario, anche se scade dopo
    let mut n = incasso(&s, s.rossi, "2026-02-01", 100);
    n.ordine = Ordine::StraordinarieAnzitutto;
    let imp = s.db.anteprima_imputazione(&n, 100).unwrap();
    assert_eq!(imp.capitale[0].0.piano_tipo, "straordinario");
    n.ordine = Ordine::Scadenza;
    let imp = s.db.anteprima_imputazione(&n, 100).unwrap();
    assert_eq!(imp.capitale[0].0.piano_tipo, "ordinario");

    // solo un piano
    n.piano_id = Some(straord);
    let imp = s.db.anteprima_imputazione(&n, 100).unwrap();
    assert!(imp.capitale.iter().all(|(r, _)| r.piano_id == straord));
}

#[test]
fn spese_e_interessi_di_mora_si_imputano_prima_del_capitale() {
    let s = scenario();
    let p = piano(&s, 1);
    s.db.attiva_piano(p).unwrap();
    let rata = s.db.rate_aperte(s.cond, s.bianchi).unwrap()[0].clone();
    // spese di sollecito di 10 €
    s.db.registra_addebito(s.cond, s.bianchi, "2026-03-01", "Spese di sollecito", 1_000).unwrap();
    assert!(s.db.registra_addebito(s.cond, s.bianchi, "2026-03-01", "x", 0).is_err());
    // paga con molto ritardo: gli interessi sono maturati
    let data = "2026-12-31";
    let interessi = s.db.interessi_dovuti(s.cond, s.bianchi, parse_data(data).unwrap()).unwrap();
    assert_eq!(interessi.len(), 1);
    let int = interessi[0].2;
    assert!(int > 0);
    let versa = 1_000 + int + 5_000;
    let mut n = incasso(&s, s.bianchi, data, versa);
    n.imputa_accessori = true;
    let id = s.db.registra_incasso(&n).unwrap();
    // 10 € spese + interessi + 50 € di capitale
    let riga = s.db.elenco_incassi(s.cond, Some(s.bianchi)).unwrap().into_iter().find(|i| i.id == id).unwrap();
    assert_eq!(riga.accessori, 1_000 + int);
    assert_eq!(riga.allocato, 5_000);
    assert_eq!(s.db.rate_aperte(s.cond, s.bianchi).unwrap()[0].residuo(), rata.residuo() - 5_000);
    // niente più spese né interessi dovuti
    assert!(s.db.spese_dovute(s.cond, s.bianchi).unwrap().is_empty());
    assert!(s.db.interessi_dovuti(s.cond, s.bianchi, parse_data(data).unwrap()).unwrap().is_empty());
    // la ricevuta mostra le tre voci
    let h = s.db.html_ricevuta_incasso(id).unwrap();
    if let Ok(dir) = std::env::var("STAMPE_OUT") {
        std::fs::write(format!("{dir}/ricevuta.html"), &h).unwrap();
    }
    assert!(h.contains("Spese di sollecito") && h.contains("Interessi di mora") && h.contains("Totale imputato"));
    // lo storno riporta tutto com'era
    s.db.storna_incasso(id, data).unwrap();
    assert_eq!(s.db.spese_dovute(s.cond, s.bianchi).unwrap().len(), 1);
    assert_eq!(s.db.interessi_dovuti(s.cond, s.bianchi, parse_data(data).unwrap()).unwrap()[0].2, int);
    assert!(s.db.html_ricevuta_incasso(id).unwrap().contains("ANNULLATA"));
}

#[test]
fn piu_versamenti_insieme_tutti_o_nessuno() {
    let s = scenario();
    let p = piano(&s, 1);
    s.db.attiva_piano(p).unwrap();
    let ok = vec![incasso(&s, s.rossi, "2026-02-01", 10_000), incasso(&s, s.bianchi, "2026-02-01", 5_000)];
    let ids = s.db.registra_incassi_multipli(&ok).unwrap();
    assert_eq!(ids.len(), 2);
    // la seconda riga è sbagliata (nessun conto): non deve restare nemmeno la prima
    let mut sbagliato = incasso(&s, s.verdi, "2026-02-02", 1_000);
    sbagliato.conto_corrente_id = None;
    let prima = s.db.elenco_incassi(s.cond, None).unwrap().len();
    let err = s.db.registra_incassi_multipli(&[incasso(&s, s.verdi, "2026-02-02", 2_000), sbagliato]).unwrap_err().to_string();
    assert!(err.starts_with("Riga 2"), "{err}");
    assert_eq!(s.db.elenco_incassi(s.cond, None).unwrap().len(), prima);
}

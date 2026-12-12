//! Bollettini postali (conto corrente BancoPosta) per la richiesta delle rate.
//!
//! Tre stampe:
//! * **Avviso con bollettino**: foglio A4 per condòmino con i dati nell'ordine del bollettino, da ricopiare su un
//!   bollettino bianco o da usare per pagare online. Non è un bollettino valido.
//! * **Stampa su modulo prestampato**: i soli dati variabili (importo, causale, versante, ed eventualmente conto e
//!   intestazione) stampati sui moduli ufficiali TD 123 o TD 451 acquistati dall'amministratore. Le posizioni seguono
//!   le specifiche di Poste per la ricevuta di accredito e vanno tarate con la pagina di prova.
//! * **Pagina di prova**: griglia in millimetri per verificare l'allineamento sul modulo.
//!
//! Il TD 896 (precompilato con riga ottica) richiede un'autorizzazione di Poste per la stampa in proprio e non è
//! prodotto da questo programma.

use crate::db::Db;
use crate::stampe::{esc, m};
use crate::util::*;
use anyhow::{bail, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoBollettino {
    Avviso,
    SuModulo,
    Prova,
}

/// Tipo di modulo ufficiale su cui si stampa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuloPostale {
    /// Bianco: vanno stampati anche numero di conto e intestazione.
    Td123,
    /// Con numero di conto e intestazione già stampati.
    Td451,
}

#[derive(Clone, Debug)]
pub struct OpzioniBollettino {
    pub piano_id: i64,
    pub numero_rata: i64,
    pub modo: ModoBollettino,
    pub modulo: ModuloPostale,
    /// Correzioni di allineamento in millimetri.
    pub dx: f64,
    pub dy: f64,
}

/// Importo in lettere come si scrive sul bollettino: «milleduecentotrentaquattro/56».
pub fn importo_in_lettere(c: Cents) -> String {
    let euro = (c.max(0) / 100) as u64;
    let cent = (c.max(0) % 100) as u64;
    format!("{}/{:02}", numero_in_lettere(euro), cent)
}

fn sotto_mille(n: u64) -> String {
    const U: [&str; 20] = [
        "", "uno", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici", "tredici", "quattordici", "quindici", "sedici", "diciassette", "diciotto",
        "diciannove",
    ];
    const D: [&str; 10] = ["", "", "venti", "trenta", "quaranta", "cinquanta", "sessanta", "settanta", "ottanta", "novanta"];
    let mut s = String::new();
    let (c, r) = (n / 100, n % 100);
    if c == 1 {
        s.push_str("cento");
    } else if c > 1 {
        s.push_str(U[c as usize]);
        s.push_str("cento");
    }
    if r < 20 {
        s.push_str(U[r as usize]);
    } else {
        let (d, u) = (r / 10, r % 10);
        let mut dec = D[d as usize].to_string();
        if u == 1 || u == 8 {
            dec.pop(); // ventuno, ventotto
        }
        s.push_str(&dec);
        s.push_str(U[u as usize]);
    }
    s
}

pub fn numero_in_lettere(n: u64) -> String {
    if n == 0 {
        return "zero".into();
    }
    let (mil, rest) = (n / 1_000_000, n % 1_000_000);
    let (mig, unit) = (rest / 1000, rest % 1000);
    let mut s = String::new();
    match mil {
        0 => {}
        1 => s.push_str("unmilione"),
        _ => {
            s.push_str(&sotto_mille(mil));
            s.push_str("milioni");
        }
    }
    match mig {
        0 => {}
        1 => s.push_str("mille"),
        _ => {
            s.push_str(&sotto_mille(mig));
            s.push_str("mila");
        }
    }
    s.push_str(&sotto_mille(unit));
    s
}

/// Numero di conto BancoPosta (12 cifre) ricavato dall'IBAN con ABI 07601.
pub fn numero_conto_postale(iban: &str) -> Option<String> {
    let i: String = iban.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    if i.len() == 27 && i.starts_with("IT") && &i[5..10] == "07601" && i[15..].chars().all(|c| c.is_ascii_digit()) {
        Some(i[15..].to_string())
    } else {
        None
    }
}

struct Pagatore {
    persona_id: i64,
    nome: String,
    indirizzo: String,
    unita: Vec<String>,
    importo: Cents,
}

fn maiuscolo_corto(s: &str, max: usize) -> String {
    s.to_uppercase().chars().take(max).collect()
}

/// Millimetri → stile CSS assoluto.
fn pos(x: f64, y: f64, dx: f64, dy: f64, extra: &str, testo: &str) -> String {
    format!("<div class=\"c\" style=\"left:{:.1}mm;top:{:.1}mm;{}\">{}</div>", x + dx, y + dy, extra, testo)
}

const CSS_MODULO: &str = r#"
@page { size: 297mm 210mm; margin: 0; }
* { box-sizing: border-box; }
body { margin: 0; font-family: "Courier New", "DejaVu Sans Mono", monospace; color: #000; }
.foglio { position: relative; width: 297mm; height: 210mm; page-break-after: always; overflow: hidden; }
.foglio:last-child { page-break-after: auto; }
.mod { position: absolute; left: 0; width: 297mm; height: 102mm; }
.c { position: absolute; font-size: 10pt; font-weight: 700; line-height: 1.15; white-space: pre; letter-spacing: .4mm; }
.cs { font-size: 8.5pt; letter-spacing: .1mm; }
.riq { position: absolute; border: .2mm solid #d33; color: #d33; font: 6pt Arial, sans-serif; letter-spacing: 0; font-weight: 400; }
.croce { position: absolute; width: 6mm; height: 6mm; border-left: .2mm solid #d33; border-top: .2mm solid #d33; }
.avv { position: fixed; top: 2mm; left: 2mm; font: 8pt Arial, sans-serif; color: #d33; }
@media screen { body { background: #ddd; } .foglio { background: #fff; margin: 4mm auto; box-shadow: 0 0 3mm #0004; } }
"#;

impl Db {
    /// Conto BancoPosta del condominio: (numero a 12 cifre, IBAN).
    pub fn conto_postale(&self, cond: i64) -> Result<(String, String)> {
        for (_, _, iban) in self.elenco_conti_correnti(cond)? {
            if let Some(n) = numero_conto_postale(&iban) {
                return Ok((n, iban));
            }
        }
        bail!("Nessun conto BancoPosta: inserisci in «Conti correnti» l'IBAN del conto postale (inizia con IT e ha ABI 07601)")
    }

    fn pagatori_rata(&self, piano: i64, numero: i64) -> Result<Vec<Pagatore>> {
        let cond: i64 = self.conn.query_row("SELECT e.condominio_id FROM piano_rate p JOIN esercizio e ON e.id=p.esercizio_id WHERE p.id=?1", [piano], |r| r.get(0))?;
        let unita: std::collections::HashMap<i64, String> = self.elenco_unita(cond)?.into_iter().map(|u| (u.id, u.etichetta())).collect();
        let mut st = self.conn.prepare("SELECT id,trim(cognome||' '||nome),indirizzo FROM persona")?;
        let persone: std::collections::HashMap<i64, (String, String)> =
            st.query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?))))?.collect::<Result<_, _>>()?;
        drop(st);
        let mut out: Vec<(i64, Pagatore)> = vec![];
        for r in self.rate_piano(piano)?.into_iter().filter(|r| r.numero == numero) {
            let residuo = r.importo - r.pagato;
            if residuo <= 0 {
                continue;
            }
            let u = unita.get(&r.unita_id).cloned().unwrap_or_default();
            match out.iter_mut().find(|x| x.0 == r.persona_id) {
                Some((_, p)) => {
                    p.importo += residuo;
                    p.unita.push(u);
                }
                None => {
                    let (nome, ind) = persone.get(&r.persona_id).cloned().unwrap_or_default();
                    out.push((r.persona_id, Pagatore { persona_id: r.persona_id, nome, indirizzo: ind, unita: vec![u], importo: residuo }));
                }
            }
        }
        let mut v: Vec<Pagatore> = out.into_iter().map(|x| x.1).collect();
        v.sort_by_key(|p| p.nome.to_lowercase());
        Ok(v)
    }

    /// Stampa dei bollettini per la rata `numero_rata` del piano: solo per chi ha ancora qualcosa da versare.
    pub fn html_bollettini(&self, o: &OpzioniBollettino) -> Result<String> {
        let (cond, nome_es, nome_piano, n_rate): (i64, String, String, i64) = self.conn.query_row(
            "SELECT e.condominio_id,e.nome,p.nome,p.n_rate FROM piano_rate p JOIN esercizio e ON e.id=p.esercizio_id WHERE p.id=?1",
            [o.piano_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let (conto, iban) = self.conto_postale(cond)?;
        let nome_cond: String = self.conn.query_row("SELECT nome FROM condominio WHERE id=?1", [cond], |r| r.get(0))?;
        let indirizzo_cond: String = self.conn.query_row("SELECT indirizzo||' '||citta FROM condominio WHERE id=?1", [cond], |r| r.get(0))?;
        let intestazione = if nome_cond.to_lowercase().starts_with("condominio") { nome_cond.clone() } else { format!("Condominio {}", nome_cond) };
        if o.modo == ModoBollettino::Prova {
            return Ok(pagina_prova(o, &conto));
        }
        let pagatori = self.pagatori_rata(o.piano_id, o.numero_rata)?;
        if pagatori.is_empty() {
            bail!("Nessun condòmino ha ancora da versare la rata {} di «{}»", o.numero_rata, nome_piano);
        }
        let scadenza: String = self
            .conn
            .query_row("SELECT MIN(scadenza) FROM rata WHERE piano_id=?1 AND numero=?2", rusqlite::params![o.piano_id, o.numero_rata], |r| r.get(0))
            .unwrap_or_default();
        // ogni avviso ha un numero progressivo: lo si ritrova poi nella causale del pagamento e si può registrare digitandolo
        let mut numeri: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
        for p in &pagatori {
            let base = format!("Rata {}/{} {} {} {}", o.numero_rata, n_rate, nome_piano, nome_es, p.unita.join(" "));
            let n = self.numero_avviso(cond, o.piano_id, o.numero_rata, p.persona_id, p.importo, &base)?;
            numeri.insert(p.persona_id, n);
        }
        let causale = |p: &Pagatore| -> String { format!("Rata {}/{} {} {} {} Avv. {}", o.numero_rata, n_rate, nome_piano, nome_es, p.unita.join(" "), numeri.get(&p.persona_id).copied().unwrap_or(0)) };
        match o.modo {
            ModoBollettino::Avviso => {
                let mut b = String::new();
                for p in &pagatori {
                    b.push_str(&format!(
                        "<section class=\"pag\"><div class=\"fascia\"><div class=\"cond\">{}</div><h1>Avviso di pagamento n. {} – rata {} di {}</h1>\
                         <div class=\"testata\">{} · scadenza {}</div></div>\
                         <p>Gentile <b>{}</b>, ti ricordiamo il versamento della rata riportata qui sotto. Puoi pagare con bollettino postale (ricopiando i dati su un bollettino bianco), con bonifico o con i canali online di Poste Italiane.</p>\
                         <div class=\"box\"><table><tbody>\
                         <tr><td>Conto corrente postale n.</td><td><b style=\"font-size:13pt;letter-spacing:1px\">{}</b></td></tr>\
                         <tr><td>Intestato a</td><td><b>{}</b></td></tr>\
                         <tr><td>Importo in euro</td><td><b style=\"font-size:13pt\">{}</b> <span class=\"muto\">({})</span></td></tr>\
                         <tr><td>Causale</td><td>{}</td></tr>\
                         <tr><td>Eseguito da</td><td>{}{}</td></tr>\
                         </tbody></table></div>\
                         <p>Per il bonifico: IBAN <b>{}</b>.</p>\
                         <p class=\"nota\">Questo avviso non è un bollettino postale e non può essere presentato allo sportello: riporta i dati da ricopiare sul modulo.</p></section>",
                        esc(&maiuscolo_corto(&intestazione, 80)),
                        numeri.get(&p.persona_id).copied().unwrap_or(0),
                        o.numero_rata,
                        esc(&nome_piano),
                        esc(&nome_es),
                        data_it(&scadenza),
                        esc(&p.nome),
                        conto,
                        esc(&intestazione.to_uppercase()),
                        m(p.importo),
                        esc(&importo_in_lettere(p.importo)),
                        esc(&causale(p)),
                        esc(&p.nome),
                        if p.indirizzo.trim().is_empty() { String::new() } else { format!(" – {}", esc(&p.indirizzo)) },
                        esc(&iban)
                    ));
                }
                self.pagina_html(cond, &format!("Avvisi di pagamento – rata {}", o.numero_rata), &b)
            }
            ModoBollettino::SuModulo => {
                let mut fogli = String::new();
                for coppia in pagatori.chunks(2) {
                    fogli.push_str("<div class=\"foglio\">");
                    for (i, p) in coppia.iter().enumerate() {
                        let top = 3.0 + 102.0 * i as f64;
                        fogli.push_str(&format!("<div class=\"mod\" style=\"top:{:.1}mm\">", top));
                        fogli.push_str(&campi_modulo(o, &conto, &intestazione, p, &causale(p), if p.indirizzo.trim().is_empty() { &indirizzo_cond } else { &p.indirizzo }));
                        fogli.push_str("</div>");
                    }
                    fogli.push_str("</div>");
                }
                Ok(format!("<!doctype html><html lang=\"it\"><head><meta charset=\"utf-8\"><title>Bollettini rata {}</title><style>{}</style></head><body>{}</body></html>", o.numero_rata, CSS_MODULO, fogli))
            }
            ModoBollettino::Prova => unreachable!(),
        }
    }
}

/// Posizioni (mm dal bordo sinistro e superiore del modulo) dei dati variabili. Per la ricevuta di accredito sono
/// quelle delle specifiche di Poste (linea di divisione a 132 mm); per la ricevuta di versamento sono approssimate.
fn campi_modulo(o: &OpzioniBollettino, conto: &str, intestazione: &str, p: &Pagatore, causale: &str, indirizzo_versante: &str) -> String {
    let (dx, dy) = (o.dx, o.dy);
    let x0 = 132.0;
    let importo_txt = format!("{:.2}", p.importo as f64 / 100.0).replace('.', ",");
    let int = maiuscolo_corto(intestazione, 55);
    let caus = maiuscolo_corto(causale, 100);
    let (c1, c2) = (caus.chars().take(50).collect::<String>(), caus.chars().skip(50).collect::<String>());
    let nome = maiuscolo_corto(&p.nome, 40);
    let ind = maiuscolo_corto(indirizzo_versante, 40);
    let lettere = maiuscolo_corto(&importo_in_lettere(p.importo), 40);
    let mut h = String::new();
    // ricevuta di accredito (da specifica)
    h.push_str(&pos(x0 + 116.0, 10.0, dx, dy, "", &importo_txt));
    if o.modulo == ModuloPostale::Td123 {
        h.push_str(&pos(x0 + 34.5, 10.0, dx, dy, "letter-spacing:1.0mm", conto));
        h.push_str(&pos(x0 + 7.5, 24.5, dx, dy, "", &esc(&int)));
    }
    h.push_str(&pos(x0 + 8.5, 36.0, dx, dy, "", &format!("{}\n{}", esc(&c1), esc(&c2))));
    h.push_str(&pos(x0 + 58.5, 48.0, dx, dy, "", &format!("{}\n{}", esc(&nome), esc(&ind))));
    h.push_str(&pos(x0 + 8.5, 62.0, dx, dy, "", &format!("{}", esc(&lettere))));
    // ricevuta di versamento (posizioni approssimate)
    h.push_str(&pos(78.0, 10.0, dx, dy, "", &importo_txt));
    if o.modulo == ModuloPostale::Td123 {
        h.push_str(&pos(20.0, 10.0, dx, dy, "letter-spacing:1.0mm", conto));
        h.push_str(&pos(7.5, 24.5, dx, dy, "font-size:7pt", &esc(&int)));
    }
    h.push_str(&pos(8.5, 36.0, dx, dy, "font-size:7.5pt", &format!("{}\n{}", esc(&c1), esc(&c2))));
    h.push_str(&pos(8.5, 50.0, dx, dy, "font-size:7.5pt", &format!("{}\n{}", esc(&nome), esc(&ind))));
    h
}

fn pagina_prova(o: &OpzioniBollettino, conto: &str) -> String {
    let p = Pagatore { persona_id: 0, nome: "Rossi Mario".into(), indirizzo: "Via Roma 10 Milano".into(), unita: vec!["Sc. A Int. 1".into()], importo: 123_456 };
    let mut h = String::from("<div class=\"foglio\"><div class=\"avv\">PAGINA DI PROVA – metti il modulo sotto il foglio, controroluce: i dati devono cadere nelle caselle. Correggi con le regolazioni X e Y.</div>");
    for i in 0..2 {
        let top = 3.0 + 102.0 * i as f64;
        h.push_str(&format!("<div class=\"mod\" style=\"top:{:.1}mm\">", top));
        // righelli ogni 10 mm e linea di divisione
        for x in (0..=29).map(|k| k as f64 * 10.0) {
            h.push_str(&format!("<div class=\"riq\" style=\"left:{:.1}mm;top:0;width:0;height:3mm;border-width:0 0 0 .2mm\"></div><div class=\"riq\" style=\"left:{:.1}mm;top:3mm;border:0\">{}</div>", x, x + 0.5, x as i64));
        }
        h.push_str("<div class=\"riq\" style=\"left:132mm;top:0;width:0;height:102mm;border-width:0 0 0 .2mm\"></div><div class=\"riq\" style=\"left:133mm;top:96mm;border:0\">divisione 132 mm</div>");
        for (x, y, w, hh, e) in [(132.0 + 34.5, 10.0, 40.0, 5.0, "c/c"), (132.0 + 116.0, 10.0, 30.0, 5.0, "importo"), (132.0 + 7.5, 24.5, 148.0, 8.0, "intestazione"), (132.0 + 7.5, 35.0, 148.0, 11.0, "causale"), (132.0 + 58.5, 48.0, 90.0, 12.0, "versante")] {
            h.push_str(&format!("<div class=\"riq\" style=\"left:{:.1}mm;top:{:.1}mm;width:{:.1}mm;height:{:.1}mm\">{}</div>", x, y, w, hh, e));
        }
        h.push_str(&campi_modulo(o, conto, "Condominio Esempio", &p, "Rata 1/4 Ordinaria 2026 Sc. A Int. 1", "Via Roma 10 Milano"));
        h.push_str("</div>");
    }
    h.push_str("</div>");
    format!("<!doctype html><html lang=\"it\"><head><meta charset=\"utf-8\"><title>Pagina di prova bollettini</title><style>{}</style></head><body>{}</body></html>", CSS_MODULO, h)
}

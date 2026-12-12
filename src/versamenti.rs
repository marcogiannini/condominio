//! Situazione versamenti: prospetto rateale di tutti i condòmini (rata per rata: dovuto, versato, scaduto) e
//! situazione del singolo condòmino con l'elenco dei versamenti imputati alle rate.

use crate::db::Db;
use crate::stampe::{esc, m};
use crate::util::*;
use anyhow::Result;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug)]
struct Rata {
    piano_id: i64,
    numero: i64,
    scadenza: String,
    importo: Cents,
    pagato: Cents,
}

#[derive(Clone, Debug, Default)]
struct Pos {
    persona_id: i64,
    persona: String,
    unita: Vec<String>,
    rate: Vec<Rata>,
}

impl Pos {
    fn dovuto(&self) -> Cents {
        self.rate.iter().map(|r| r.importo).sum()
    }
    fn versato(&self) -> Cents {
        self.rate.iter().map(|r| r.pagato).sum()
    }
    fn residuo(&self) -> Cents {
        self.dovuto() - self.versato()
    }
    fn scaduto(&self, oggi_iso: &str) -> Cents {
        self.rate.iter().filter(|r| r.scadenza.as_str() < oggi_iso).map(|r| (r.importo - r.pagato).max(0)).sum()
    }
}

fn stato(p: &Pos, oggi_iso: &str) -> &'static str {
    if p.scaduto(oggi_iso) > 0 {
        "<b class=\"neg\">In ritardo</b>"
    } else if p.residuo() > 0 {
        "In regola"
    } else if p.residuo() < 0 {
        "<span class=\"pos\">A credito</span>"
    } else {
        "<span class=\"pos\">Saldato</span>"
    }
}

/// Cella di una rata: versato, residuo scaduto o da versare, a colpo d'occhio.
fn cella(r: &Rata, oggi_iso: &str) -> String {
    if r.pagato >= r.importo {
        format!("<td class=\"n\"><span class=\"pos\">✓ {}</span></td>", m(r.importo))
    } else if r.pagato > 0 {
        let col = if r.scadenza.as_str() < oggi_iso { "neg" } else { "" };
        format!("<td class=\"n\">{}<br><small class=\"{}\">residuo {}</small></td>", m(r.pagato), col, m(r.importo - r.pagato))
    } else if r.scadenza.as_str() < oggi_iso {
        format!("<td class=\"n neg\"><b>{}</b><br><small>scaduta</small></td>", m(r.importo))
    } else {
        format!("<td class=\"n muto\">{}<br><small>da versare</small></td>", m(r.importo))
    }
}

impl Db {
    fn posizioni_versamenti(&self, esercizio: i64) -> Result<(Vec<crate::preventivo::Piano>, Vec<Pos>)> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let nomi: HashMap<i64, String> = {
            let mut st = self.conn.prepare("SELECT id,trim(cognome||' '||nome) FROM persona")?;
            let v = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            v.into_iter().collect()
        };
        let etichette: HashMap<i64, String> = self.elenco_unita(cond)?.into_iter().map(|u| (u.id, u.etichetta())).collect();
        let piani: Vec<_> = self.elenco_piani(esercizio)?.into_iter().filter(|p| p.stato == "attivo").collect();
        let mut per: BTreeMap<i64, Pos> = BTreeMap::new();
        for p in &piani {
            for r in self.rate_piano(p.id)? {
                let pos = per.entry(r.persona_id).or_insert_with(|| Pos { persona_id: r.persona_id, persona: nomi.get(&r.persona_id).cloned().unwrap_or_default(), ..Default::default() });
                if let Some(e) = etichette.get(&r.unita_id) {
                    if !pos.unita.contains(e) {
                        pos.unita.push(e.clone());
                    }
                }
                pos.rate.push(Rata { piano_id: p.id, numero: r.numero, scadenza: r.scadenza, importo: r.importo, pagato: r.pagato });
            }
        }
        let mut v: Vec<Pos> = per.into_values().collect();
        v.sort_by_key(|p| p.persona.to_lowercase());
        Ok((piani, v))
    }

    /// Prospetto rateale: situazione dei versamenti di tutti i condòmini alla data di stampa.
    /// Con `solo_da_versare` restano solo i condòmini che hanno ancora qualcosa da versare.
    pub fn html_situazione_versamenti(&self, esercizio: i64, solo_da_versare: bool) -> Result<String> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let nome_es: String = self.conn.query_row("SELECT nome FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let oggi_iso = oggi_iso();
        let (piani, tutte) = self.posizioni_versamenti(esercizio)?;
        let pos: Vec<&Pos> = tutte.iter().filter(|p| !solo_da_versare || p.residuo() > 0).collect();
        let dov: Cents = pos.iter().map(|p| p.dovuto()).sum();
        let ver: Cents = pos.iter().map(|p| p.versato()).sum();
        let sca: Cents = pos.iter().map(|p| p.scaduto(&oggi_iso)).sum();
        let ritardo = pos.iter().filter(|p| p.scaduto(&oggi_iso) > 0).count();
        let perc = if dov > 0 { format!("{:.0}%", ver as f64 * 100.0 / dov as f64) } else { "–".into() };

        let mut b = format!(
            "<p>Situazione dei versamenti delle rate dell'esercizio <b>{}</b> aggiornata al <b>{}</b>{}.</p>",
            esc(&nome_es),
            data_it(&oggi_iso),
            if solo_da_versare { ", limitata ai condòmini con rate ancora da versare" } else { "" }
        );
        b.push_str(&format!(
            "<div class=\"kpi\"><div><small>Rate emesse</small><b>{}</b></div><div><small>Versato ({})</small><b>{}</b></div><div><small>Da versare</small><b>{}</b></div>\
             <div><small>Di cui scaduto</small><b class=\"{}\">{}</b></div><div><small>Condòmini in ritardo</small><b>{} su {}</b></div><div><small>Non ancora scaduto</small><b>{}</b></div></div>",
            m(dov),
            perc,
            m(ver),
            m(dov - ver),
            if sca > 0 { "neg" } else { "" },
            m(sca),
            ritardo,
            pos.len(),
            m((dov - ver - sca).max(0))
        ));

        // riepilogo per condòmino
        b.push_str("<h2><span class=\"num\">1</span>Riepilogo per condòmino</h2>");
        b.push_str("<table><thead><tr><th>Condòmino</th><th>Unità</th><th class=\"n\">Rate emesse</th><th class=\"n\">Versato</th><th class=\"n\">Da versare</th><th class=\"n\">Di cui scaduto</th><th>Situazione</th></tr></thead><tbody>");
        for p in &pos {
            b.push_str(&format!(
                "<tr><td>{}</td><td class=\"muto\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\"><b>{}</b></td><td class=\"n\">{}</td><td>{}</td></tr>",
                esc(&p.persona),
                esc(&p.unita.join("; ")),
                m(p.dovuto()),
                m(p.versato()),
                m(p.residuo()),
                if p.scaduto(&oggi_iso) > 0 { format!("<span class=\"neg\">{}</span>", m(p.scaduto(&oggi_iso))) } else { m(0) },
                stato(p, &oggi_iso)
            ));
        }
        b.push_str(&format!(
            "<tr class=\"tot\"><td colspan=\"2\">Totale</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td></td></tr></tbody></table>",
            m(dov),
            m(ver),
            m(dov - ver),
            m(sca)
        ));

        // una matrice per piano: rata per rata
        for (i, piano) in piani.iter().enumerate() {
            let mut scad: BTreeMap<i64, String> = BTreeMap::new();
            for p in &pos {
                for r in p.rate.iter().filter(|r| r.piano_id == piano.id) {
                    scad.entry(r.numero).or_insert_with(|| r.scadenza.clone());
                }
            }
            if scad.is_empty() || scad.len() > 8 {
                continue;
            }
            b.push_str(&format!("<h2><span class=\"num\">{}</span>Rata per rata – {}</h2>", i + 2, esc(&piano.nome)));
            b.push_str("<table><thead><tr><th>Condòmino</th>");
            for (num, s) in &scad {
                b.push_str(&format!("<th class=\"n\">Rata {}<br>{}</th>", num, data_it(s)));
            }
            b.push_str("<th class=\"n\">Da versare</th></tr></thead><tbody>");
            let mut tot_col: BTreeMap<i64, (Cents, Cents)> = BTreeMap::new();
            let mut tot_res = 0;
            for p in &pos {
                let mie: Vec<&Rata> = p.rate.iter().filter(|r| r.piano_id == piano.id).collect();
                if mie.is_empty() {
                    continue;
                }
                b.push_str(&format!("<tr><td>{}</td>", esc(&p.persona)));
                for num in scad.keys() {
                    let (imp, pag) = mie.iter().filter(|r| r.numero == *num).fold((0, 0), |a, r| (a.0 + r.importo, a.1 + r.pagato));
                    if imp == 0 {
                        b.push_str("<td class=\"n muto\">–</td>");
                    } else {
                        let somma = Rata { piano_id: piano.id, numero: *num, scadenza: scad[num].clone(), importo: imp, pagato: pag };
                        b.push_str(&cella(&somma, &oggi_iso));
                        let e = tot_col.entry(*num).or_insert((0, 0));
                        e.0 += imp;
                        e.1 += pag;
                    }
                }
                let res: Cents = mie.iter().map(|r| r.importo - r.pagato).sum();
                tot_res += res;
                b.push_str(&format!("<td class=\"n\"><b>{}</b></td></tr>", m(res)));
            }
            b.push_str("<tr class=\"tot\"><td>Totale</td>");
            for num in scad.keys() {
                let (i, v) = tot_col.get(num).copied().unwrap_or((0, 0));
                b.push_str(&format!("<td class=\"n\">{}<br><small class=\"muto\">versato {}</small></td>", m(i), m(v)));
            }
            b.push_str(&format!("<td class=\"n\">{}</td></tr></tbody></table>", m(tot_res)));
        }
        b.push_str("<p class=\"nota\">✓ = rata versata per intero. Le rate scadute e non (del tutto) versate sono in rosso. Prospetto di uso interno: ai singoli condòmini si consegna di norma la loro situazione individuale.</p>");
        self.pagina_html(cond, &format!("Situazione versamenti – esercizio {}", nome_es), &b)
    }

    /// Situazione versamenti del singolo condòmino: rate, versamenti imputati e quanto resta da versare.
    pub fn html_versamenti_persona(&self, esercizio: i64, persona: i64) -> Result<String> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let nome_es: String = self.conn.query_row("SELECT nome FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let oggi_iso = oggi_iso();
        let (piani, tutte) = self.posizioni_versamenti(esercizio)?;
        let nome: String = self.conn.query_row("SELECT trim(cognome||' '||nome) FROM persona WHERE id=?1", [persona], |r| r.get(0))?;
        let pos = tutte.into_iter().find(|p| p.persona_id == persona).unwrap_or(Pos { persona_id: persona, persona: nome.clone(), ..Default::default() });
        let nomi_piani: HashMap<i64, String> = piani.iter().map(|p| (p.id, p.nome.clone())).collect();

        let mut b = format!(
            "<div class=\"box\"><b style=\"font-size:12pt\">{}</b><br><span class=\"muto\">{}</span><br><span class=\"muto\">Situazione al {}</span></div>",
            esc(&pos.persona),
            if pos.unita.is_empty() { "—".to_string() } else { esc(&pos.unita.join(" · ")) },
            data_it(&oggi_iso)
        );
        b.push_str("<h2><span class=\"num\">1</span>Le rate</h2><table><thead><tr><th>Piano</th><th>Rata</th><th>Scadenza</th><th class=\"n\">Importo</th><th class=\"n\">Versato</th><th class=\"n\">Residuo</th><th>Situazione</th></tr></thead><tbody>");
        let mut rate = pos.rate.clone();
        rate.sort_by(|a, b| (a.scadenza.clone(), a.piano_id, a.numero).cmp(&(b.scadenza.clone(), b.piano_id, b.numero)));
        for r in &rate {
            let res = r.importo - r.pagato;
            let sit = if res <= 0 {
                "<span class=\"pos\">✓ Versata</span>".to_string()
            } else if r.scadenza.as_str() < oggi_iso.as_str() {
                "<b class=\"neg\">Scaduta</b>".to_string()
            } else {
                "<span class=\"muto\">Da versare</span>".to_string()
            };
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td></tr>",
                esc(nomi_piani.get(&r.piano_id).map(|s| s.as_str()).unwrap_or("")),
                r.numero,
                data_it(&r.scadenza),
                m(r.importo),
                m(r.pagato),
                m(res.max(0)),
                sit
            ));
        }
        b.push_str(&format!(
            "<tr class=\"tot\"><td colspan=\"3\">Totale</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td></td></tr></tbody></table>",
            m(pos.dovuto()),
            m(pos.versato()),
            m(pos.residuo().max(0))
        ));

        // versamenti imputati alle rate dell'esercizio
        let mut st = self.conn.prepare(
            "SELECT i.data,i.metodo,p.nome,r.numero,a.importo_cents FROM allocazione a
             JOIN incasso i ON i.id=a.incasso_id JOIN rata r ON r.id=a.rata_id JOIN piano_rate p ON p.id=r.piano_id
             WHERE p.esercizio_id=?1 AND i.persona_id=?2 AND i.stato='valido' ORDER BY i.data,i.id,r.numero",
        )?;
        let vers: Vec<(String, String, String, i64, Cents)> =
            st.query_map(rusqlite::params![esercizio, persona], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
        b.push_str("<h2><span class=\"num\">2</span>I versamenti registrati</h2>");
        if vers.is_empty() {
            b.push_str("<p class=\"muto\">Nessun versamento registrato per questo esercizio.</p>");
        } else {
            b.push_str("<table><thead><tr><th>Data</th><th>Modalità</th><th>Imputato a</th><th class=\"n\">Importo</th></tr></thead><tbody>");
            let mut tot = 0;
            for (d, metodo, piano, num, imp) in &vers {
                tot += imp;
                b.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{} – rata {}</td><td class=\"n\">{}</td></tr>", data_it(d), esc(metodo), esc(piano), num, m(*imp)));
            }
            b.push_str(&format!("<tr class=\"tot\"><td colspan=\"3\">Totale versato</td><td class=\"n\">{}</td></tr></tbody></table>", m(tot)));
        }
        let res = pos.residuo();
        let scad = pos.scaduto(&oggi_iso);
        let (classe, etichetta) = if scad > 0 { ("", "DI CUI SCADUTO DA VERSARE") } else if res > 0 { (" pari", "RESIDUO NON ANCORA SCADUTO") } else { (" credito", "POSIZIONE SALDATA") };
        b.push_str(&format!("<div class=\"saldo{}\"><span>{}</span><b>{}</b></div>", classe, etichetta, m(if scad > 0 { scad } else { res.max(0) })));
        if scad > 0 || res > 0 {
            let iban: String = self
                .conn
                .query_row("SELECT iban FROM conto_corrente WHERE condominio_id=?1 AND iban<>'' ORDER BY id LIMIT 1", [cond], |r| r.get(0))
                .unwrap_or_default();
            if !iban.is_empty() {
                b.push_str(&format!("<div class=\"box\"><b>Per versare</b> – bonifico, IBAN <b>{}</b>, causale «Rate {} – {}».</div>", esc(&iban), esc(&nome_es), esc(&pos.persona)));
            }
        }
        b.push_str("<p class=\"nota\">Se un versamento non risulta, segnalalo allo studio indicando data e modalità: sarà verificato. Salvo errori e omissioni.</p>");
        self.pagina_html(cond, &format!("Situazione versamenti – esercizio {}", nome_es), &b)
    }
}

impl Db {
    /// Ricevuta (quietanza) di un versamento: come è stato imputato fra spese, interessi di mora e rate.
    pub fn html_ricevuta_incasso(&self, incasso: i64) -> Result<String> {
        #[allow(clippy::type_complexity)]
        let (cond, persona, data, importo, da_salv, ecc, metodo, note, stato, data_storno, unita, competenza, rif_pag, rif_doc, avv): (i64, i64, String, Cents, Cents, Cents, String, String, String, Option<String>, Option<i64>, Option<String>, String, String, Option<i64>) =
            self.conn.query_row(
                "SELECT condominio_id,persona_id,data,importo_cents,da_salvadanaio_cents,eccedenza_cents,metodo,note,stato,data_storno,unita_id,data_competenza,rif_pagamento,rif_documento,
                        (SELECT numero FROM avviso WHERE id=incasso.avviso_id) FROM incasso WHERE id=?1",
                [incasso],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?)),
            )?;
        let nome: String = self.conn.query_row("SELECT trim(cognome||' '||nome) FROM persona WHERE id=?1", [persona], |r| r.get(0))?;
        let mut b = String::new();
        if stato != "valido" {
            b.push_str(&format!("<div class=\"saldo\"><span>RICEVUTA ANNULLATA</span><b style=\"font-size:11pt\">stornata il {}</b></div>", data_it(&data_storno.unwrap_or_default())));
        }
        b.push_str(&format!(
            "<div class=\"box\"><b>Ricevuta n. {}/{:04}</b> del {}<br>Ricevuto da <b>{}</b>{}<br>Modalità di pagamento: {}{}</div>",
            &data[..4.min(data.len())],
            incasso,
            data_it(&data),
            esc(&nome),
            match unita {
                Some(u) => self.elenco_unita(cond)?.into_iter().find(|x| x.id == u).map(|x| format!(" – {}", esc(&x.etichetta()))).unwrap_or_default(),
                None => String::new(),
            },
            esc(&metodo),
            {
                let mut extra = String::new();
                if let Some(c) = competenza.as_deref().filter(|c| !c.is_empty()) {
                    extra.push_str(&format!("<br>Data di competenza: {}", data_it(c)));
                }
                if !rif_pag.trim().is_empty() {
                    extra.push_str(&format!("<br>Riferimento del pagamento: {}", esc(&rif_pag)));
                }
                if !rif_doc.trim().is_empty() {
                    extra.push_str(&format!("<br>Riferimento del documento: {}", esc(&rif_doc)));
                }
                if let Some(n) = avv {
                    extra.push_str(&format!("<br>Avviso di pagamento n. {}", n));
                }
                if !note.trim().is_empty() {
                    extra.push_str(&format!("<br><span class=\"muto\">{}</span>", esc(&note)));
                }
                extra
            }
        ));
        b.push_str("<h2><span class=\"num\">1</span>Come è stato imputato il versamento</h2><table><thead><tr><th>Voce</th><th class=\"n\">Importo</th></tr></thead><tbody>");
        let mut tot = 0;
        // spese
        let mut st = self.conn.prepare("SELECT a.descrizione,x.importo_cents FROM incasso_accessorio x JOIN addebito a ON a.id=x.addebito_id WHERE x.incasso_id=?1 AND x.tipo='spese' ORDER BY x.id")?;
        let spese: Vec<(String, Cents)> = st.query_map([incasso], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        drop(st);
        for (d, x) in spese {
            tot += x;
            b.push_str(&format!("<tr><td>{}</td><td class=\"n\">{}</td></tr>", esc(&d), m(x)));
        }
        // interessi
        let mut st = self.conn.prepare(
            "SELECT p.nome,r.numero,r.scadenza,x.importo_cents FROM incasso_accessorio x JOIN rata r ON r.id=x.rata_id JOIN piano_rate p ON p.id=r.piano_id
             WHERE x.incasso_id=?1 AND x.tipo='interessi' ORDER BY r.scadenza,r.numero",
        )?;
        let interessi: Vec<(String, i64, String, Cents)> = st.query_map([incasso], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        drop(st);
        for (p, n, s, x) in interessi {
            tot += x;
            b.push_str(&format!("<tr><td>Interessi di mora – {} rata {} del {}</td><td class=\"n\">{}</td></tr>", esc(&p), n, data_it(&s), m(x)));
        }
        // capitale
        let mut st = self.conn.prepare(
            "SELECT p.nome,r.numero,r.scadenza,r.importo_cents,a.importo_cents,
                    r.importo_cents - COALESCE((SELECT SUM(a2.importo_cents) FROM allocazione a2 JOIN incasso i2 ON i2.id=a2.incasso_id
                                                WHERE a2.rata_id=r.id AND i2.stato='valido' AND (i2.data<?2 OR (i2.data=?2 AND i2.id<=?3))),0)
             FROM allocazione a JOIN rata r ON r.id=a.rata_id JOIN piano_rate p ON p.id=r.piano_id WHERE a.incasso_id=?3 ORDER BY r.scadenza,r.numero",
        )?;
        let cap: Vec<(String, i64, String, Cents, Cents, Cents)> =
            st.query_map(rusqlite::params![0, data, incasso], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<Result<_, _>>()?;
        drop(st);
        for (p, n, s, imp_rata, x, residuo) in cap {
            tot += x;
            b.push_str(&format!(
                "<tr><td>{} – rata {} del {} (importo {}){}</td><td class=\"n\">{}</td></tr>",
                esc(&p),
                n,
                data_it(&s),
                m(imp_rata),
                if residuo > 0 { format!(" <span class=\"muto\">– residuo dopo il versamento {}</span>", m(residuo)) } else { " <span class=\"pos\">– saldata</span>".into() },
                m(x)
            ));
        }
        if ecc > 0 {
            tot += ecc;
            b.push_str(&format!("<tr><td>Eccedenza registrata a credito del condòmino</td><td class=\"n\">{}</td></tr>", m(ecc)));
        }
        b.push_str(&format!("<tr class=\"tot\"><td>Totale imputato</td><td class=\"n\">{}</td></tr></tbody></table>", m(tot)));
        b.push_str(&format!(
            "<table><tbody><tr><td>Importo versato</td><td class=\"n\">{}</td></tr>{}<tr class=\"tot\"><td>Totale</td><td class=\"n\">{}</td></tr></tbody></table>",
            m(importo),
            if da_salv > 0 { format!("<tr><td>Credito precedente utilizzato (Salvadanaio)</td><td class=\"n\">{}</td></tr>", m(da_salv)) } else { String::new() },
            m(importo + da_salv)
        ));
        let sit = self.situazione_persona(cond, persona)?;
        b.push_str(&format!("<p>Alla data di stampa restano da versare <b>{}</b> sulle rate emesse.</p>", m(sit.residuo.max(0))));
        b.push_str("<p>Si rilascia la presente a titolo di quietanza del versamento ricevuto.</p><div class=\"firme\"><div>L'amministratore</div></div>");
        self.pagina_html(cond, "Ricevuta di pagamento", &b)
    }
}

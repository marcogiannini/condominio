//! Situazione patrimoniale del condominio (art. 1130-bis c.c.), a pareggio:
//! attività (liquidità + crediti verso i condòmini) = passività (debiti) + fondi e riserve + avanzo/disavanzo.
//! È redatta per competenza, alla data di stampa, e distingue la gestione corrente dalle gestioni precedenti.

use crate::db::Db;
use crate::stampe::{esc, m, n};
use crate::util::*;
use anyhow::Result;
use std::collections::BTreeMap;

pub struct CreditoEsercizio {
    pub esercizio_id: i64,
    pub nome: String,
    pub scaduto: Cents,
    pub non_scaduto: Cents,
}

pub struct Patrimonio {
    pub liquidita: Vec<(String, Cents)>,
    pub crediti: Vec<CreditoEsercizio>,
    /// (condòmino, scaduto gestione corrente, scaduto gestioni precedenti, non ancora scaduto)
    pub crediti_persone: Vec<(String, Cents, Cents, Cents)>,
    pub debiti_fornitori: Vec<(String, i64, Cents)>,
    pub ritenute: Cents,
    pub anticipi_condomini: Cents,
    pub fondi: Vec<(String, Cents)>,
}

impl Patrimonio {
    pub fn totale_liquidita(&self) -> Cents {
        self.liquidita.iter().map(|x| x.1).sum()
    }
    pub fn totale_crediti(&self) -> Cents {
        self.crediti.iter().map(|c| c.scaduto + c.non_scaduto).sum()
    }
    pub fn attivita(&self) -> Cents {
        self.totale_liquidita() + self.totale_crediti()
    }
    pub fn debiti(&self) -> Cents {
        self.debiti_fornitori.iter().map(|x| x.2).sum::<Cents>() + self.ritenute + self.anticipi_condomini
    }
    pub fn totale_fondi(&self) -> Cents {
        self.fondi.iter().map(|x| x.1).sum()
    }
    /// Avanzo (positivo) o disavanzo (negativo) di gestione non vincolato ai fondi.
    pub fn avanzo(&self) -> Cents {
        self.attivita() - self.debiti() - self.totale_fondi()
    }
}

impl Db {
    pub fn patrimonio(&self, cond: i64, esercizio: i64, al: &str) -> Result<Patrimonio> {
        let mut liquidita = vec![];
        for (id, nome, _) in self.elenco_conti_correnti(cond)? {
            liquidita.push((nome, self.saldo_conto_corrente(id)?));
        }
        let residuo = "r.importo_cents - COALESCE((SELECT SUM(a.importo_cents) FROM allocazione a JOIN incasso i ON i.id=a.incasso_id WHERE a.rata_id=r.id AND i.stato='valido'),0)";
        let mut st = self.conn.prepare(&format!(
            "SELECT e.id,e.nome,e.dal,
                    SUM(CASE WHEN r.scadenza<=?2 THEN {residuo} ELSE 0 END),
                    SUM(CASE WHEN r.scadenza>?2 THEN {residuo} ELSE 0 END)
             FROM rata r JOIN piano_rate p ON p.id=r.piano_id JOIN esercizio e ON e.id=p.esercizio_id
             WHERE e.condominio_id=?1 AND p.stato='attivo' GROUP BY e.id ORDER BY e.dal,e.id"
        ))?;
        let crediti: Vec<CreditoEsercizio> = st
            .query_map(rusqlite::params![cond, al], |r| Ok(CreditoEsercizio { esercizio_id: r.get(0)?, nome: r.get(1)?, scaduto: r.get(3)?, non_scaduto: r.get(4)? }))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|c| c.scaduto != 0 || c.non_scaduto != 0 || c.esercizio_id == esercizio)
            .collect();
        drop(st);

        let mut st = self.conn.prepare(&format!(
            "SELECT r.persona_id,trim(pe.cognome||' '||pe.nome),p.esercizio_id,
                    SUM(CASE WHEN r.scadenza<=?2 THEN {residuo} ELSE 0 END),
                    SUM(CASE WHEN r.scadenza>?2 THEN {residuo} ELSE 0 END)
             FROM rata r JOIN piano_rate p ON p.id=r.piano_id JOIN esercizio e ON e.id=p.esercizio_id JOIN persona pe ON pe.id=r.persona_id
             WHERE e.condominio_id=?1 AND p.stato='attivo' GROUP BY r.persona_id,p.esercizio_id"
        ))?;
        let mut per: BTreeMap<i64, (String, Cents, Cents, Cents)> = BTreeMap::new();
        let rows = st.query_map(rusqlite::params![cond, al], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, Cents>(3)?, r.get::<_, Cents>(4)?)))?;
        for x in rows {
            let (pid, nome, es, sc, ns) = x?;
            let e = per.entry(pid).or_insert((nome, 0, 0, 0));
            if es == esercizio {
                e.1 += sc;
            } else {
                e.2 += sc;
            }
            e.3 += ns;
        }
        drop(st);
        let mut crediti_persone: Vec<_> = per.into_values().filter(|p| p.1 != 0 || p.2 != 0 || p.3 != 0).collect();
        crediti_persone.sort_by_key(|p| std::cmp::Reverse(p.1 + p.2));

        let mut st = self.conn.prepare(
            "SELECT fo.ragione_sociale,COUNT(*),SUM(f.imponibile_cents+f.iva_cents-f.ritenuta_cents)
             FROM fattura f JOIN fornitore fo ON fo.id=f.fornitore_id WHERE f.condominio_id=?1 AND f.stato='da_pagare' GROUP BY fo.id ORDER BY fo.ragione_sociale",
        )?;
        let debiti_fornitori = st.query_map([cond], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        drop(st);
        let sit = self.situazione_gestione(cond)?;
        let fondi = self.elenco_fondi(cond)?.into_iter().map(|(f, d)| (f.nome, d)).collect();
        Ok(Patrimonio { liquidita, crediti, crediti_persone, debiti_fornitori, ritenute: sit.ritenute_da_versare, anticipi_condomini: sit.salvadanaio, fondi })
    }

    /// Corpo HTML della situazione patrimoniale (senza testata). `num` = numero della sezione, se inserita nel rendiconto.
    pub(crate) fn corpo_patrimoniale(&self, cond: i64, esercizio: i64, num: Option<u32>) -> Result<String> {
        let al = oggi_iso();
        let p = self.patrimonio(cond, esercizio, &al)?;
        let titolo = "Situazione patrimoniale";
        let _ = titolo;
        let mut b = match num {
            Some(k) => format!("<h2><span class=\"num\">{}</span>Riepilogo finanziario e {}</h2>", k, titolo.to_lowercase()),
            None => String::new(),
        };
        b.push_str(&format!(
            "<p class=\"muto\">Situazione alla data del {}, per competenza: comprende le posizioni aperte anche di gestioni precedenti. Le attività sono pari alle passività, ai fondi e all'avanzo o disavanzo di gestione.</p>",
            data_it(&al)
        ));
        b.push_str(&format!(
            "<div class=\"kpi\"><div><small>Attività</small><b>{}</b></div><div><small>Passività</small><b>{}</b></div><div><small>Fondi e riserve</small><b>{}</b></div><div><small>Avanzo / disavanzo</small><b>{}</b></div></div>",
            m(p.attivita()),
            m(p.debiti()),
            m(p.totale_fondi()),
            n(p.avanzo())
        ));
        // attività
        b.push_str("<table><thead><tr><th>Attività</th><th class=\"n\">Importo</th></tr></thead><tbody>");
        b.push_str("<tr><td colspan=\"2\"><b>A. Disponibilità liquide</b></td></tr>");
        for (nome, s) in &p.liquidita {
            b.push_str(&format!("<tr><td>&nbsp;&nbsp;Saldo del conto «{}»</td><td class=\"n\">{}</td></tr>", esc(nome), n(*s)));
        }
        b.push_str(&format!("<tr><td><i>Totale disponibilità liquide</i></td><td class=\"n\">{}</td></tr>", n(p.totale_liquidita())));
        b.push_str("<tr><td colspan=\"2\"><b>B. Crediti verso i condòmini</b></td></tr>");
        for c in &p.crediti {
            let corrente = c.esercizio_id == esercizio;
            b.push_str(&format!(
                "<tr><td>&nbsp;&nbsp;Rate scadute e non versate – {}{}</td><td class=\"n\">{}</td></tr>",
                if corrente { "gestione corrente " } else { "gestione precedente " },
                esc(&c.nome),
                n(c.scaduto)
            ));
            if c.non_scaduto != 0 {
                b.push_str(&format!("<tr><td>&nbsp;&nbsp;Rate non ancora scadute – {}</td><td class=\"n\">{}</td></tr>", esc(&c.nome), n(c.non_scaduto)));
            }
        }
        b.push_str(&format!("<tr><td><i>Totale crediti verso i condòmini</i></td><td class=\"n\">{}</td></tr>", n(p.totale_crediti())));
        b.push_str(&format!("<tr class=\"tot\"><td>TOTALE ATTIVITÀ</td><td class=\"n\">{}</td></tr></tbody></table>", n(p.attivita())));

        // passività e fondi
        b.push_str("<table><thead><tr><th>Passività, fondi e avanzo</th><th class=\"n\">Importo</th></tr></thead><tbody>");
        b.push_str("<tr><td colspan=\"2\"><b>C. Debiti</b></td></tr>");
        if p.debiti_fornitori.is_empty() {
            b.push_str("<tr><td>&nbsp;&nbsp;Debiti verso fornitori (fatture da pagare)</td><td class=\"n\">0,00 €</td></tr>");
        }
        for (f, nf, imp) in &p.debiti_fornitori {
            b.push_str(&format!("<tr><td>&nbsp;&nbsp;Fornitore {} ({} fattur{} da pagare)</td><td class=\"n\">{}</td></tr>", esc(f), nf, if *nf == 1 { "a" } else { "e" }, m(*imp)));
        }
        b.push_str(&format!("<tr><td>&nbsp;&nbsp;Ritenute d'acconto da versare all'Erario</td><td class=\"n\">{}</td></tr>", m(p.ritenute)));
        b.push_str(&format!("<tr><td>&nbsp;&nbsp;Debiti verso i condòmini (versamenti in eccedenza, Salvadanaio)</td><td class=\"n\">{}</td></tr>", m(p.anticipi_condomini)));
        b.push_str(&format!("<tr><td><i>Totale debiti</i></td><td class=\"n\">{}</td></tr>", m(p.debiti())));
        b.push_str("<tr><td colspan=\"2\"><b>D. Fondi e riserve</b></td></tr>");
        if p.fondi.is_empty() {
            b.push_str("<tr><td>&nbsp;&nbsp;Nessun fondo costituito</td><td class=\"n\">0,00 €</td></tr>");
        }
        for (f, d) in &p.fondi {
            b.push_str(&format!("<tr><td>&nbsp;&nbsp;{}</td><td class=\"n\">{}</td></tr>", esc(f), n(*d)));
        }
        b.push_str(&format!("<tr><td><i>Totale fondi e riserve</i></td><td class=\"n\">{}</td></tr>", n(p.totale_fondi())));
        b.push_str(&format!(
            "<tr><td><b>E. {}</b></td><td class=\"n\">{}</td></tr>",
            if p.avanzo() >= 0 { "Avanzo di gestione (disponibile)" } else { "Disavanzo di gestione (da ripianare)" },
            n(p.avanzo())
        ));
        b.push_str(&format!("<tr class=\"tot\"><td>TOTALE A PAREGGIO</td><td class=\"n\">{}</td></tr></tbody></table>", n(p.debiti() + p.totale_fondi() + p.avanzo())));

        // dettaglio morosità
        if !p.crediti_persone.is_empty() {
            b.push_str("<h3>Dettaglio dei crediti per condòmino</h3><table><thead><tr><th>Condòmino</th><th class=\"n\">Scaduto gest. corrente</th><th class=\"n\">Scaduto gest. precedenti</th><th class=\"n\">Non ancora scaduto</th><th class=\"n\">Totale</th></tr></thead><tbody>");
            let (mut t1, mut t2, mut t3) = (0, 0, 0);
            for (nome, a, bb, c) in &p.crediti_persone {
                t1 += a;
                t2 += bb;
                t3 += c;
                b.push_str(&format!("<tr><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>", esc(nome), n(*a), n(*bb), n(*c), n(a + bb + c)));
            }
            b.push_str(&format!("<tr class=\"tot\"><td>Totale</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr></tbody></table>", n(t1), n(t2), n(t3), n(t1 + t2 + t3)));
        }
        b.push_str("<p class=\"nota\">Gli interessi di mora maturati non sono iscritti fra i crediti finché non vengono addebitati. Un credito di un condòmino non rimborsato figura fra i debiti; le fatture da pagare e le ritenute da versare figurano fra i debiti anche se riferite a gestioni precedenti.</p>");
        Ok(b)
    }

    pub fn html_situazione_patrimoniale(&self, esercizio: i64) -> Result<String> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let corpo = self.corpo_patrimoniale(cond, esercizio, None)?;
        self.pagina_html(cond, "Situazione patrimoniale", &corpo)
    }
}

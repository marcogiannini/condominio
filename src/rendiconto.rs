//! Documenti da consegnare ai condòmini: rendiconto (art. 1130-bis c.c.), preventivo con piano rate e bilancio
//! individuale. Sono pagine HTML A4, da aprire nel browser e stampare o salvare in PDF.
//!
//! Il rendiconto è composto da tre parti inscindibili: registro di contabilità (criterio di cassa), riepilogo
//! finanziario / situazione patrimoniale (competenza) e nota sintetica esplicativa; seguono il conto economico
//! con il confronto fra preventivo e consuntivo e il riparto fra i condòmini.

use crate::consuntivo::{QuotaPersona, RigaConsuntivo};
use crate::db::Db;
use crate::stampe::{esc, m, n};
use crate::util::*;
use anyhow::Result;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    Preventivo,
    Consuntivo,
}

/// Una voce di spesa nella quota di un condòmino.
#[derive(Clone, Debug)]
pub struct RigaPers {
    pub codice: String,
    pub voce: String,
    pub tabella: String,
    /// Millesimi del condòmino sulla tabella (solo se la voce usa una sola tabella).
    pub millesimi: Option<i64>,
    pub totale_voce: Cents,
    pub quota: Cents,
}

#[derive(Clone, Debug, Default)]
pub struct Posizione {
    pub persona_id: i64,
    pub persona: String,
    pub unita: Vec<String>,
    pub righe: Vec<RigaPers>,
}

impl Posizione {
    pub fn totale(&self) -> Cents {
        self.righe.iter().map(|r| r.quota).sum()
    }
}

fn titolo_pagina(tipo: &str, nome: &str) -> String {
    match tipo {
        "straordinario" => format!("esercizio straordinario «{}»", nome),
        "ausiliario" => format!("gestione ausiliaria «{}»", nome),
        _ => format!("esercizio {}", nome),
    }
}

fn segno(c: Cents) -> String {
    if c > 0 {
        "+".into()
    } else {
        String::new()
    }
}

impl Db {
    /// Quota di ciascun condòmino, voce per voce, sul preventivo o sul consuntivo dell'esercizio.
    pub fn posizioni_esercizio(&self, esercizio: i64, base: Base) -> Result<Vec<Posizione>> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let nomi: HashMap<i64, String> = {
            let mut st = self.conn.prepare("SELECT id,trim(cognome||' '||nome) FROM persona")?;
            let v = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            v.into_iter().collect()
        };
        let mut pagatori: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
        let mut etichette: HashMap<i64, String> = HashMap::new();
        let mut unita_pers: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for u in self.elenco_unita(cond)? {
            let pag = self.pagatori_unita(u.id)?;
            for (p, _) in &pag {
                unita_pers.entry(*p).or_default().push(u.id);
            }
            pagatori.insert(u.id, pag);
            etichette.insert(u.id, u.etichetta());
        }
        let mut out: BTreeMap<i64, Posizione> = BTreeMap::new();
        for r in self.righe_consuntivo(esercizio)?.iter().filter(|r| r.foglia) {
            let importo = if base == Base::Preventivo { r.preventivo } else { r.consuntivo };
            if importo <= 0 || !self.voce_ripartibile(r.voce_id)? {
                continue;
            }
            let tabelle = self.tabelle_voce(r.voce_id)?;
            let nome_tab = tabelle.iter().map(|t| t.tabella.clone()).collect::<Vec<_>>().join(" + ");
            let mut per_pers: BTreeMap<i64, Cents> = BTreeMap::new();
            for (u, c) in self.riparto_voce(r.voce_id, importo)? {
                let Some(pag) = pagatori.get(&u).filter(|p| !p.is_empty()) else { continue };
                let pesi: Vec<i64> = pag.iter().map(|x| x.1).collect();
                for ((p, _), parte) in pag.iter().zip(ripartisci(c, &pesi)) {
                    *per_pers.entry(*p).or_insert(0) += parte;
                }
            }
            for (p, quota) in per_pers {
                if quota == 0 {
                    continue;
                }
                let millesimi = if tabelle.len() == 1 {
                    let mut tot = 0;
                    for u in unita_pers.get(&p).cloned().unwrap_or_default() {
                        tot += self.millesimo(tabelle[0].tabella_id, u)?;
                    }
                    Some(tot)
                } else {
                    None
                };
                let pos = out.entry(p).or_insert_with(|| Posizione {
                    persona_id: p,
                    persona: nomi.get(&p).cloned().unwrap_or_default(),
                    unita: unita_pers.get(&p).map(|v| v.iter().filter_map(|u| etichette.get(u).cloned()).collect()).unwrap_or_default(),
                    righe: vec![],
                });
                pos.righe.push(RigaPers { codice: r.codice.clone(), voce: r.descrizione.clone(), tabella: nome_tab.clone(), millesimi, totale_voce: importo, quota });
            }
        }
        let mut v: Vec<Posizione> = out.into_values().collect();
        v.sort_by_key(|p| p.persona.to_lowercase());
        Ok(v)
    }

    fn dati_esercizio(&self, esercizio: i64) -> Result<(i64, String, String, String, String)> {
        Ok(self.conn.query_row("SELECT condominio_id,nome,dal,al,tipo FROM esercizio WHERE id=?1", [esercizio], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?)
    }

    fn intestazione_documento(&self, cond: i64) -> Result<(String, String)> {
        let iban: String = self
            .conn
            .query_row("SELECT iban FROM conto_corrente WHERE condominio_id=?1 AND iban<>'' ORDER BY id LIMIT 1", [cond], |r| r.get(0))
            .unwrap_or_default();
        let nome: String = self.conn.query_row("SELECT nome FROM condominio WHERE id=?1", [cond], |r| r.get(0))?;
        Ok((nome, iban))
    }

    // =====================================================================================================
    // RENDICONTO CONSUNTIVO
    // =====================================================================================================

    /// Rendiconto consuntivo completo: registro di contabilità, riepilogo finanziario, nota sintetica, conto
    /// economico e riparto fra i condòmini.
    pub fn html_rendiconto(&self, esercizio: i64) -> Result<String> {
        let (cond, nome_es, dal, al, tipo) = self.dati_esercizio(esercizio)?;
        let righe = self.righe_consuntivo(esercizio)?;
        let tot_prev: Cents = righe.iter().filter(|r| r.foglia).map(|r| r.preventivo).sum();
        let tot_cons: Cents = righe.iter().filter(|r| r.foglia).map(|r| r.consuntivo).sum();
        let sit = self.situazione_gestione(cond)?;
        let (entrate, uscite) = self.riepilogo_cassa(cond, Some(&dal), Some(&al))?;
        let quote = self.quote_consuntivo(esercizio);

        let mut b = String::new();
        b.push_str(&format!(
            "<p>Rendiconto della gestione relativa all'<b>{}</b>, dal <b>{}</b> al <b>{}</b>, redatto ai sensi dell'art. 1130-bis del codice civile.</p>",
            esc(&titolo_pagina(&tipo, &nome_es)),
            data_it(&dal),
            data_it(&al)
        ));
        b.push_str(&format!(
            "<div class=\"kpi\"><div><small>Spese di competenza</small><b>{}</b></div><div><small>Preventivo approvato</small><b>{}</b></div><div><small>Scostamento</small><b>{}{}</b></div>\
             <div><small>Entrate di cassa</small><b>{}</b></div><div><small>Uscite di cassa</small><b>{}</b></div><div><small>Liquidità attuale</small><b>{}</b></div></div>",
            m(tot_cons),
            m(tot_prev),
            segno(tot_cons - tot_prev),
            m(tot_cons - tot_prev),
            m(entrate),
            m(uscite),
            m(sit.liquidita)
        ));
        b.push_str(
            "<div class=\"box\"><b>Contenuto del rendiconto</b><ol class=\"indice\"><li>Registro di contabilità</li><li>Riepilogo finanziario e situazione patrimoniale</li>\
             <li>Nota sintetica esplicativa della gestione</li><li>Conto economico: preventivo e consuntivo</li><li>Spese per tabella millesimale</li><li>Riparto fra i condòmini</li></ol></div>",
        );

        b.push_str(&self.sezione_registro(cond, &dal, &al)?);
        b.push_str(&self.sezione_riepilogo(cond, &sit)?);
        b.push_str(&self.sezione_nota(cond, esercizio, &righe, tot_prev, tot_cons, (entrate, uscite), &sit)?);
        b.push_str(&sezione_conto_economico(&righe, tot_prev, tot_cons, self.fatture_non_imputate(esercizio)?));
        b.push_str(&self.sezione_per_tabella(&righe)?);
        match quote {
            Ok(q) => b.push_str(&self.sezione_riparto(esercizio, &q)),
            Err(e) => b.push_str(&format!("<h2><span class=\"num\">6</span>Riparto fra i condòmini</h2><p class=\"neg\">Riparto non disponibile: {}</p>", esc(&e.to_string()))),
        }
        b.push_str("<div class=\"firme\"><div>L'amministratore</div><div>Per presa visione / approvazione</div></div>");
        b.push_str("<p class=\"nota\">Salvo errori e omissioni. I documenti giustificativi sono a disposizione dei condòmini presso lo studio dell'amministratore.</p>");
        self.pagina_html(cond, &format!("Rendiconto consuntivo – {}", titolo_pagina(&tipo, &nome_es)), &b)
    }

    fn sezione_registro(&self, cond: i64, dal: &str, al: &str) -> Result<String> {
        let iniziale: Cents = self.conn.query_row(
            "SELECT COALESCE((SELECT SUM(saldo_iniziale_cents) FROM conto_corrente WHERE condominio_id=?1),0)
                  + COALESCE((SELECT SUM(importo_cents) FROM movimento_gestione WHERE condominio_id=?1 AND data<?2),0)",
            rusqlite::params![cond, dal],
            |r| r.get(0),
        )?;
        let mut b = String::from("<h2><span class=\"num\">1</span>Registro di contabilità</h2>");
        b.push_str("<p class=\"muto\">Movimenti di cassa in ordine cronologico (criterio di cassa): ogni incasso e ogni pagamento transitato sui conti del condominio.</p>");
        b.push_str("<table><thead><tr><th>Data</th><th>Descrizione</th><th>Conto</th><th class=\"n\">Entrate</th><th class=\"n\">Uscite</th><th class=\"n\">Saldo</th></tr></thead><tbody>");
        let mut saldo = iniziale;
        let (mut te, mut tu) = (0, 0);
        b.push_str(&format!("<tr class=\"sub\"><td></td><td>Saldo iniziale al {}</td><td></td><td></td><td></td><td class=\"n\">{}</td></tr>", data_it(dal), m(saldo)));
        for mv in self.elenco_movimenti(cond, None, Some(dal), Some(al))? {
            saldo += mv.importo;
            let giro = mv.origine == "giroconto";
            if !giro {
                if mv.importo >= 0 {
                    te += mv.importo;
                } else {
                    tu += -mv.importo;
                }
            }
            let annullato = if mv.stornato { " <i>(stornato)</i>" } else { "" };
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}{}{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                data_it(&mv.data),
                esc(&mv.descrizione),
                if giro { " <i>(giroconto)</i>" } else { "" },
                annullato,
                esc(&mv.conto),
                if mv.importo > 0 { m(mv.importo) } else { String::new() },
                if mv.importo < 0 { m(-mv.importo) } else { String::new() },
                m(saldo)
            ));
        }
        b.push_str(&format!(
            "<tr class=\"tot\"><td></td><td>Totale movimenti (esclusi i giroconti)</td><td></td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr></tbody></table>",
            m(te),
            m(tu),
            m(saldo)
        ));
        b.push_str(&format!("<p class=\"nota\">Saldo finale al {}: {}.</p>", data_it(al), m(saldo)));
        Ok(b)
    }

    fn sezione_riepilogo(&self, cond: i64, sit: &crate::movimenti::Situazione) -> Result<String> {
        let mut b = String::from("<h2><span class=\"num\">2</span>Riepilogo finanziario e situazione patrimoniale</h2>");
        b.push_str("<p class=\"muto\">Attività e passività del condominio, anche relative a gestioni precedenti (criterio di competenza).</p>");
        b.push_str("<table><thead><tr><th>Attività</th><th class=\"n\">Importo</th></tr></thead><tbody>");
        for (id, nome, _) in self.elenco_conti_correnti(cond)? {
            b.push_str(&format!("<tr><td>Disponibilità sul conto «{}»</td><td class=\"n\">{}</td></tr>", esc(&nome), m(self.saldo_conto_corrente(id)?)));
        }
        b.push_str(&format!("<tr><td>Crediti verso i condòmini per rate non ancora versate</td><td class=\"n\">{}</td></tr>", m(sit.crediti_condomini)));
        let attivo = sit.liquidita + sit.crediti_condomini;
        b.push_str(&format!("<tr class=\"tot\"><td>Totale attività</td><td class=\"n\">{}</td></tr></tbody></table>", m(attivo)));
        b.push_str("<table><thead><tr><th>Passività</th><th class=\"n\">Importo</th></tr></thead><tbody>");
        b.push_str(&format!("<tr><td>Debiti verso fornitori (fatture da pagare)</td><td class=\"n\">{}</td></tr>", m(sit.debiti_fornitori)));
        b.push_str(&format!("<tr><td>Ritenute d'acconto da versare all'Erario</td><td class=\"n\">{}</td></tr>", m(sit.ritenute_da_versare)));
        b.push_str(&format!("<tr><td>Crediti dei condòmini (versamenti in eccedenza)</td><td class=\"n\">{}</td></tr>", m(sit.salvadanaio)));
        let passivo = sit.debiti_fornitori + sit.ritenute_da_versare + sit.salvadanaio;
        b.push_str(&format!("<tr class=\"tot\"><td>Totale passività</td><td class=\"n\">{}</td></tr></tbody></table>", m(passivo)));
        b.push_str(&format!(
            "<p><b>Differenza fra attività e passività: {}</b></p>",
            if attivo - passivo >= 0 { format!("<span class=\"pos\">{}</span>", m(attivo - passivo)) } else { n(attivo - passivo) }
        ));
        let fondi = self.elenco_fondi(cond)?;
        if !fondi.is_empty() {
            b.push_str("<h3>Fondi e riserve disponibili</h3><table><thead><tr><th>Fondo</th><th class=\"n\">Disponibilità</th></tr></thead><tbody>");
            for (f, d) in fondi {
                b.push_str(&format!("<tr><td>{}</td><td class=\"n\">{}</td></tr>", esc(&f.nome), m(d)));
            }
            b.push_str("</tbody></table>");
        }
        Ok(b)
    }

    #[allow(clippy::too_many_arguments)]
    fn sezione_nota(&self, cond: i64, esercizio: i64, righe: &[RigaConsuntivo], tot_prev: Cents, tot_cons: Cents, cassa: (Cents, Cents), sit: &crate::movimenti::Situazione) -> Result<String> {
        let _ = esercizio;
        let mut b = String::from("<h2><span class=\"num\">3</span>Nota sintetica esplicativa della gestione</h2>");
        let scost = tot_cons - tot_prev;
        let perc = if tot_prev > 0 { format!(" ({}{:.1}%)", if scost >= 0 { "+" } else { "" }, scost as f64 * 100.0 / tot_prev as f64).replace('.', ",") } else { String::new() };
        b.push_str(&format!(
            "<p><b>Andamento della gestione.</b> Le spese di competenza ammontano a {} a fronte di un preventivo di {}: {} {}{}. Nel periodo sono state incassate somme per {} e pagate spese per {}.</p>",
            m(tot_cons),
            m(tot_prev),
            if scost > 0 { "maggiori spese per" } else if scost < 0 { "minori spese per" } else { "nessuno scostamento," },
            if scost == 0 { String::new() } else { m(scost.abs()) },
            perc,
            m(cassa.0),
            m(cassa.1)
        ));
        let mut scostamenti: Vec<&RigaConsuntivo> = righe.iter().filter(|r| r.foglia && r.scostamento() != 0).collect();
        scostamenti.sort_by_key(|r| -r.scostamento().abs());
        if !scostamenti.is_empty() {
            b.push_str("<p><b>Principali scostamenti rispetto al preventivo:</b></p><ul class=\"nota-lista\">");
            for r in scostamenti.iter().take(4) {
                b.push_str(&format!(
                    "<li>{} {}: {} ({} il preventivo di {})</li>",
                    esc(&r.codice),
                    esc(&r.descrizione),
                    m(r.consuntivo),
                    if r.scostamento() > 0 { "oltre" } else { "sotto" },
                    m(r.preventivo)
                ));
            }
            b.push_str("</ul>");
        }
        // morosità
        let scadute = self.rate_scadute(cond, oggi(), None)?;
        let mut per_persona: BTreeMap<i64, Cents> = BTreeMap::new();
        for r in &scadute {
            *per_persona.entry(r.persona_id).or_insert(0) += r.residuo;
        }
        if per_persona.is_empty() {
            b.push_str("<p><b>Morosità.</b> Non risultano rate scadute e non versate alla data di stampa.</p>");
        } else {
            let tot: Cents = per_persona.values().sum();
            b.push_str(&format!(
                "<p><b>Morosità.</b> Alla data di stampa risultano rate scadute e non versate per complessivi {}, a carico di {} condòmin{}. Il dettaglio per posizione è riportato nel riparto (sezione 6). Le somme non incassate sono esposte fra i crediti della situazione patrimoniale.</p>",
                m(tot),
                per_persona.len(),
                if per_persona.len() == 1 { "o" } else { "i" }
            ));
        }
        b.push_str(&format!(
            "<p><b>Debiti e fondi.</b> Restano da pagare fatture per {} e ritenute d'acconto per {}.{}</p>",
            m(sit.debiti_fornitori),
            m(sit.ritenute_da_versare),
            if sit.crediti_condomini > 0 { format!(" I crediti verso i condòmini ammontano a {}.", m(sit.crediti_condomini)) } else { String::new() }
        ));
        let pratiche = self.elenco_pratiche(cond, None, true)?;
        b.push_str("<p><b>Rapporti in corso e questioni pendenti.</b> ");
        if pratiche.is_empty() {
            b.push_str("Non risultano pratiche aperte registrate.</p>");
        } else {
            b.push_str("Alla data di stampa sono aperte le seguenti pratiche:</p><ul class=\"nota-lista\">");
            for p in pratiche {
                b.push_str(&format!(
                    "<li>{} – {} <span class=\"muto\">({}{})</span></li>",
                    esc(&p.tipo),
                    esc(&p.titolo),
                    esc(&p.stato),
                    if p.importo != 0 { format!(", importo {}", m(p.importo)) } else { String::new() }
                ));
            }
            b.push_str("</ul>");
        }
        Ok(b)
    }

    /// Spese raggruppate per tabella millesimale (le voci su più tabelle sono divise secondo le quote).
    fn sezione_per_tabella(&self, righe: &[RigaConsuntivo]) -> Result<String> {
        struct Gruppo {
            millesimi: Option<i64>,
            voci: Vec<(String, String, Cents, Cents)>,
        }
        let mut gruppi: BTreeMap<String, Gruppo> = BTreeMap::new();
        for r in righe.iter().filter(|r| r.foglia && (r.preventivo != 0 || r.consuntivo != 0)) {
            let tabelle = self.tabelle_voce(r.voce_id)?;
            if tabelle.is_empty() {
                gruppi.entry("Senza tabella millesimale".into()).or_insert(Gruppo { millesimi: None, voci: vec![] }).voci.push((r.codice.clone(), esc(&r.descrizione), r.preventivo, r.consuntivo));
                continue;
            }
            let pesi: Vec<i64> = tabelle.iter().map(|t| t.quota_ppm).collect();
            let (prev, cons) = (ripartisci(r.preventivo, &pesi), ripartisci(r.consuntivo, &pesi));
            for (i, t) in tabelle.iter().enumerate() {
                let g = gruppi.entry(t.tabella.clone()).or_insert(Gruppo { millesimi: Some(self.somma_millesimi(t.tabella_id)?), voci: vec![] });
                let parziale = if tabelle.len() > 1 { format!(" <i>({}%)</i>", format_fixed_pct(t.quota_ppm)) } else { String::new() };
                g.voci.push((r.codice.clone(), format!("{}{}", esc(&r.descrizione), parziale), prev[i], cons[i]));
            }
        }
        let mut b = String::from("<h2><span class=\"num\">5</span>Spese per tabella millesimale</h2>");
        b.push_str("<p class=\"muto\">Le spese sono raggruppate secondo la tabella con cui vengono ripartite fra i condòmini.</p>");
        b.push_str("<table><thead><tr><th>Cod.</th><th>Voce</th><th class=\"n\">Preventivo</th><th class=\"n\">Consuntivo</th><th class=\"n\">Scostamento</th></tr></thead><tbody>");
        let (mut tp, mut tc) = (0, 0);
        for (nome, g) in &gruppi {
            let (sp, sc): (Cents, Cents) = g.voci.iter().fold((0, 0), |a, v| (a.0 + v.2, a.1 + v.3));
            b.push_str(&format!(
                "<tr class=\"cap\"><td colspan=\"5\">{}{}</td></tr>",
                esc(nome),
                g.millesimi.map(|x| format!(" <span class=\"muto\">– totale {} millesimi</span>", format_millesimi(x))).unwrap_or_default()
            ));
            for (cod, descr, p, c) in &g.voci {
                b.push_str(&format!("<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>", esc(cod), descr_html(descr), m(*p), m(*c), n(c - p)));
            }
            b.push_str(&format!("<tr class=\"sub\"><td></td><td>Totale tabella</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>", m(sp), m(sc), n(sc - sp)));
            tp += sp;
            tc += sc;
        }
        b.push_str(&format!("<tr class=\"tot\"><td></td><td>Totale generale</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr></tbody></table>", m(tp), m(tc), n(tc - tp)));
        Ok(b)
    }

    fn sezione_riparto(&self, esercizio: i64, quote: &[QuotaPersona]) -> String {
        let mut b = String::from("<h2><span class=\"num\">6</span>Riparto fra i condòmini</h2>");
        b.push_str("<table><thead><tr><th>Condòmino</th><th>Unità</th><th class=\"n\">Saldo precedente</th><th class=\"n\">Spesa esercizio</th><th class=\"n\">Rate versate</th><th class=\"n\">Saldo finale</th></tr></thead><tbody>");
        let (mut ts, mut tc, mut tv, mut tf) = (0, 0, 0, 0);
        for q in quote {
            let prec = -self.saldo_iniziale_persona(esercizio, q.persona_id);
            let fin = prec + q.consuntivo - q.versato;
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\"><b>{}</b></td></tr>",
                esc(&q.persona),
                esc(&q.unita),
                m(prec),
                m(q.consuntivo),
                m(q.versato),
                esito(fin)
            ));
            ts += prec;
            tc += q.consuntivo;
            tv += q.versato;
            tf += fin;
        }
        b.push_str(&format!("<tr class=\"tot\"><td colspan=\"2\">Totale</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr></tbody></table>", m(ts), m(tc), m(tv), m(tf)));
        b.push_str("<p class=\"nota\">Saldo finale = saldo precedente + spesa dell'esercizio − rate versate. Un importo positivo è <b>da versare</b>; un importo con segno meno è <b>a credito</b> del condòmino.</p>");
        b
    }

    // =====================================================================================================
    // PREVENTIVO
    // =====================================================================================================

    /// Preventivo: voci di spesa con confronto sull'anno precedente, riparto per condòmino e piano rate.
    pub fn html_preventivo(&self, esercizio: i64) -> Result<String> {
        let (cond, nome_es, dal, al, tipo) = self.dati_esercizio(esercizio)?;
        let righe = self.righe_consuntivo(esercizio)?;
        let tot: Cents = righe.iter().filter(|r| r.foglia).map(|r| r.preventivo).sum();
        // esercizio precedente dello stesso tipo, per il confronto sulle singole voci
        let prec: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id,nome FROM esercizio WHERE condominio_id=?1 AND tipo=?2 AND dal<?3 ORDER BY dal DESC LIMIT 1",
                rusqlite::params![cond, tipo, dal],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        let prec_cons: HashMap<String, Cents> = match &prec {
            Some((id, _)) => self.righe_consuntivo(*id)?.into_iter().map(|r| (r.codice, r.consuntivo)).collect(),
            None => HashMap::new(),
        };
        let tot_prec: Cents = if prec.is_some() { righe.iter().filter(|r| r.foglia).map(|r| prec_cons.get(&r.codice).copied().unwrap_or(0)).sum() } else { 0 };

        let mut b = format!(
            "<p>Preventivo di spesa per l'<b>{}</b>, dal <b>{}</b> al <b>{}</b>, da sottoporre all'approvazione dell'assemblea.</p>",
            esc(&titolo_pagina(&tipo, &nome_es)),
            data_it(&dal),
            data_it(&al)
        );
        b.push_str(&format!(
            "<div class=\"kpi\"><div><small>Spesa prevista</small><b>{}</b></div>{}{}</div>",
            m(tot),
            match &prec {
                Some((_, nome)) => format!("<div><small>Consuntivo {}</small><b>{}</b></div>", esc(nome), m(tot_prec)),
                None => String::new(),
            },
            if prec.is_some() { format!("<div><small>Variazione</small><b>{}{}</b></div>", segno(tot - tot_prec), m(tot - tot_prec)) } else { String::new() }
        ));

        b.push_str("<h2><span class=\"num\">1</span>Spese previste</h2>");
        b.push_str(&format!(
            "<table><thead><tr><th>Cod.</th><th>Voce di spesa</th><th>Ripartita secondo</th><th class=\"n\">Preventivo</th>{}</tr></thead><tbody>",
            if prec.is_some() { "<th class=\"n\">Consuntivo prec.</th>" } else { "" }
        ));
        for r in &righe {
            let tab = if r.foglia { self.tabelle_voce(r.voce_id).map(|t| t.iter().map(|x| x.tabella.clone()).collect::<Vec<_>>().join(" + ")).unwrap_or_default() } else { String::new() };
            b.push_str(&format!(
                "<tr{}><td>{}</td><td>{}</td><td class=\"muto\">{}</td><td class=\"n\">{}</td>{}</tr>",
                if r.foglia { "" } else { " class=\"cap\"" },
                esc(&r.codice),
                esc(&r.descrizione),
                esc(&tab),
                m(r.preventivo),
                if prec.is_some() { format!("<td class=\"n\">{}</td>", m(prec_cons.get(&r.codice).copied().unwrap_or(0))) } else { String::new() }
            ));
        }
        b.push_str(&format!(
            "<tr class=\"tot\"><td></td><td colspan=\"2\">Totale spesa prevista</td><td class=\"n\">{}</td>{}</tr></tbody></table>",
            m(tot),
            if prec.is_some() { format!("<td class=\"n\">{}</td>", m(tot_prec)) } else { String::new() }
        ));

        // riparto e piano rate
        let posizioni = self.posizioni_esercizio(esercizio, Base::Preventivo)?;
        let piani: Vec<_> = self.elenco_piani(esercizio)?.into_iter().filter(|p| p.stato == "attivo" || p.stato == "bozza").collect();
        let piano = piani.iter().find(|p| p.tipo == "ordinario").or_else(|| piani.first());
        let rate: Vec<crate::preventivo::RataRiga> = match piano {
            Some(p) => self.rate_piano(p.id)?,
            None => vec![],
        };
        let n_rate = piano.map(|p| p.n_rate).unwrap_or(0);
        let mostra_rate = piano.is_some() && (1..=6).contains(&n_rate);
        b.push_str("<h2><span class=\"num\">2</span>Riparto del preventivo fra i condòmini</h2>");
        let mut intest = String::from("<tr><th>Condòmino</th><th>Unità</th><th class=\"n\">Quota preventivo</th>");
        if mostra_rate {
            for i in 1..=n_rate {
                intest.push_str(&format!("<th class=\"n\">Rata {}</th>", i));
            }
        }
        intest.push_str("</tr>");
        b.push_str(&format!("<table><thead>{}</thead><tbody>", intest));
        let mut tot_rate: BTreeMap<i64, Cents> = BTreeMap::new();
        let mut tot_q = 0;
        for p in &posizioni {
            let q = p.totale();
            tot_q += q;
            let mut riga = format!("<tr><td>{}</td><td>{}</td><td class=\"n\"><b>{}</b></td>", esc(&p.persona), esc(&p.unita.join("; ")), m(q));
            if mostra_rate {
                for i in 1..=n_rate {
                    let imp: Cents = rate.iter().filter(|r| r.persona_id == p.persona_id && r.numero == i).map(|r| r.importo).sum();
                    *tot_rate.entry(i).or_insert(0) += imp;
                    riga.push_str(&format!("<td class=\"n\">{}</td>", if imp != 0 { m(imp) } else { "–".into() }));
                }
            }
            riga.push_str("</tr>");
            b.push_str(&riga);
        }
        let mut riga_tot = format!("<tr class=\"tot\"><td colspan=\"2\">Totale</td><td class=\"n\">{}</td>", m(tot_q));
        if mostra_rate {
            for i in 1..=n_rate {
                riga_tot.push_str(&format!("<td class=\"n\">{}</td>", m(tot_rate.get(&i).copied().unwrap_or(0))));
            }
        }
        riga_tot.push_str("</tr>");
        b.push_str(&riga_tot);
        b.push_str("</tbody></table>");

        if let Some(p) = piano {
            let mut scad: Vec<(i64, String)> = rate.iter().map(|r| (r.numero, r.scadenza.clone())).collect();
            scad.sort();
            scad.dedup();
            b.push_str(&format!("<h2><span class=\"num\">3</span>Piano rate «{}»</h2>", esc(&p.nome)));
            if scad.is_empty() {
                b.push_str("<p class=\"muto\">Il piano rate non è ancora stato generato.</p>");
            } else {
                b.push_str(&format!("<p>{} rate con le seguenti scadenze:</p><table><thead><tr><th>Rata</th><th>Scadenza</th><th class=\"n\">Totale condominio</th></tr></thead><tbody>", scad.len()));
                for (num, data) in &scad {
                    let t: Cents = rate.iter().filter(|r| r.numero == *num).map(|r| r.importo).sum();
                    b.push_str(&format!("<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>", num, data_it(data), m(t)));
                }
                b.push_str("</tbody></table>");
            }
        }
        let (_, iban) = self.intestazione_documento(cond)?;
        if !iban.is_empty() {
            b.push_str(&format!("<div class=\"box\"><b>Coordinate per il versamento delle rate</b><br>IBAN <b>{}</b></div>", esc(&iban)));
        }
        b.push_str("<p class=\"nota\">Le quote sono calcolate sui millesimi delle tabelle indicate. Il preventivo è una previsione: a fine esercizio il consuntivo determina il conguaglio a debito o a credito di ciascun condòmino.</p>");
        b.push_str("<div class=\"firme\"><div>L'amministratore</div><div>Approvato dall'assemblea del</div></div>");
        self.pagina_html(cond, &format!("Preventivo di spesa – {}", titolo_pagina(&tipo, &nome_es)), &b)
    }

    // =====================================================================================================
    // BILANCIO INDIVIDUALE
    // =====================================================================================================

    fn scheda_individuale(&self, esercizio: i64, pos: &Posizione, quota: Option<&QuotaPersona>, intestazione: Option<&str>) -> Result<String> {
        let (cond, nome_es, dal, al, tipo) = self.dati_esercizio(esercizio)?;
        let consuntivo = quota.map(|q| q.consuntivo).unwrap_or_else(|| pos.totale());
        let versato = quota.map(|q| q.versato).unwrap_or(0);
        let prec = -self.saldo_iniziale_persona(esercizio, pos.persona_id);
        let fin = prec + consuntivo - versato;
        let (nome_cond, iban) = self.intestazione_documento(cond)?;

        let mut b = String::new();
        if let Some(i) = intestazione {
            b.push_str(&format!("<div class=\"fascia\"><div class=\"cond\">{}{}</div><h1>{}</h1></div>", if nome_cond.trim().to_lowercase().starts_with("condominio") { "" } else { "Condominio " }, esc(&nome_cond), esc(i)));
        }
        b.push_str(&format!(
            "<div class=\"box\"><b style=\"font-size:12pt\">{}</b><br><span class=\"muto\">{}</span><br><span class=\"muto\">Gestione dal {} al {}</span></div>",
            esc(&pos.persona),
            if pos.unita.is_empty() { "—".to_string() } else { esc(&pos.unita.join(" · ")) },
            data_it(&dal),
            data_it(&al)
        ));

        // 1. spese
        b.push_str("<h2><span class=\"num\">1</span>Le sue spese di competenza</h2>");
        b.push_str("<table><thead><tr><th>Cod.</th><th>Voce</th><th>Tabella</th><th class=\"n\">Millesimi</th><th class=\"n\">Spesa totale</th><th class=\"n\">Sua quota</th></tr></thead><tbody>");
        let mut somma = 0;
        for r in &pos.righe {
            somma += r.quota;
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td class=\"muto\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                esc(&r.codice),
                esc(&r.voce),
                esc(&r.tabella),
                r.millesimi.map(format_millesimi).unwrap_or_else(|| "–".into()),
                m(r.totale_voce),
                m(r.quota)
            ));
        }
        if consuntivo != somma {
            b.push_str(&format!("<tr class=\"sub\"><td></td><td colspan=\"4\">Altre attribuzioni (subentri, spese personali, coefficienti)</td><td class=\"n\">{}</td></tr>", m(consuntivo - somma)));
        }
        b.push_str(&format!("<tr class=\"tot\"><td></td><td colspan=\"4\">Totale spese di competenza</td><td class=\"n\">{}</td></tr></tbody></table>", m(consuntivo)));

        // 2. situazione
        b.push_str("<h2><span class=\"num\">2</span>La sua situazione contabile</h2><table><tbody>");
        b.push_str(&format!("<tr><td>Saldo dell'esercizio precedente ({})</td><td class=\"n\">{}</td></tr>", if prec > 0 { "a debito" } else if prec < 0 { "a credito" } else { "in pari" }, m(prec)));
        b.push_str(&format!("<tr><td>+ Spese di competenza dell'esercizio</td><td class=\"n\">{}</td></tr>", m(consuntivo)));
        b.push_str(&format!("<tr><td>− Rate versate nell'esercizio</td><td class=\"n\">{}</td></tr>", m(versato)));
        b.push_str(&format!("<tr class=\"tot\"><td>Saldo finale</td><td class=\"n\">{}</td></tr></tbody></table>", m(fin)));
        let (classe, etichetta) = if fin > 0 { ("", "SALDO DA VERSARE") } else if fin < 0 { (" credito", "SALDO A CREDITO") } else { (" pari", "POSIZIONE IN PARI") };
        b.push_str(&format!("<div class=\"saldo{}\"><span>{}</span><b>{}</b></div>", classe, etichetta, m(fin.abs())));

        // 3. rate
        let mut rate_p: Vec<(String, crate::preventivo::RataRiga)> = vec![];
        for p in self.elenco_piani(esercizio)?.into_iter().filter(|p| p.stato == "attivo") {
            for r in self.rate_piano(p.id)?.into_iter().filter(|r| r.persona_id == pos.persona_id) {
                rate_p.push((p.nome.clone(), r));
            }
        }
        if !rate_p.is_empty() {
            b.push_str("<h2><span class=\"num\">3</span>Le sue rate</h2><table><thead><tr><th>Piano</th><th>Rata</th><th>Scadenza</th><th class=\"n\">Importo</th><th class=\"n\">Versato</th><th class=\"n\">Residuo</th></tr></thead><tbody>");
            for (piano, r) in &rate_p {
                b.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                    esc(piano),
                    r.numero,
                    data_it(&r.scadenza),
                    m(r.importo),
                    m(r.pagato),
                    m(r.importo - r.pagato)
                ));
            }
            b.push_str("</tbody></table>");
        }
        if fin > 0 && !iban.is_empty() {
            b.push_str(&format!("<div class=\"box\"><b>Per versare il saldo</b> – bonifico a favore di Condominio {}, IBAN <b>{}</b>, causale «Saldo {} – {}».</div>", esc(&nome_cond), esc(&iban), esc(&nome_es), esc(&pos.persona)));
        }
        b.push_str(&format!(
            "<p class=\"nota\">La quota di ogni voce si ottiene moltiplicando la spesa per i millesimi dell'unità e dividendo per il totale della tabella. Il saldo finale è dato dal saldo precedente più le spese dell'esercizio meno le rate versate. Il documento riguarda l'{}; salvo errori e omissioni.</p>",
            esc(&titolo_pagina(&tipo, &nome_es))
        ));
        Ok(b)
    }

    fn quote_per_persona(&self, esercizio: i64) -> HashMap<i64, QuotaPersona> {
        self.quote_consuntivo(esercizio).map(|v| v.into_iter().map(|q| (q.persona_id, q)).collect()).unwrap_or_default()
    }

    /// Bilancio individuale di un condòmino.
    pub fn html_individuale(&self, esercizio: i64, persona: i64) -> Result<String> {
        let (cond, nome_es, _, _, tipo) = self.dati_esercizio(esercizio)?;
        let quote = self.quote_per_persona(esercizio);
        let pos = match self.posizioni_esercizio(esercizio, Base::Consuntivo)?.into_iter().find(|p| p.persona_id == persona) {
            Some(p) => p,
            None => Posizione {
                persona_id: persona,
                persona: self.conn.query_row("SELECT trim(cognome||' '||nome) FROM persona WHERE id=?1", [persona], |r| r.get(0))?,
                ..Default::default()
            },
        };
        let corpo = self.scheda_individuale(esercizio, &pos, quote.get(&persona), None)?;
        self.pagina_html(cond, &format!("Bilancio individuale – {}", titolo_pagina(&tipo, &nome_es)), &corpo)
    }

    /// Bilanci individuali di tutti i condòmini, uno per pagina, pronti da stampare e consegnare.
    pub fn html_individuali(&self, esercizio: i64) -> Result<String> {
        let (cond, nome_es, _, _, tipo) = self.dati_esercizio(esercizio)?;
        let quote = self.quote_per_persona(esercizio);
        let titolo = format!("Bilancio individuale – {}", titolo_pagina(&tipo, &nome_es));
        let mut corpo = String::new();
        for (i, pos) in self.posizioni_esercizio(esercizio, Base::Consuntivo)?.into_iter().enumerate() {
            // la prima pagina ha già la fascia del documento
            let scheda = self.scheda_individuale(esercizio, &pos, quote.get(&pos.persona_id), if i == 0 { None } else { Some(titolo.as_str()) })?;
            corpo.push_str(&format!("<section class=\"pag\">{}</section>", scheda));
        }
        self.pagina_html(cond, &titolo, &corpo)
    }
}

fn descr_html(d: &str) -> &str {
    d
}

fn esito(fin: Cents) -> String {
    if fin > 0 {
        format!("<span class=\"neg\">{}</span>", m(fin))
    } else if fin < 0 {
        format!("<span class=\"pos\">{}</span>", m(fin))
    } else {
        m(0)
    }
}

fn sezione_conto_economico(righe: &[RigaConsuntivo], tot_prev: Cents, tot_cons: Cents, non_imp: Cents) -> String {
    let mut b = String::from("<h2><span class=\"num\">4</span>Conto economico: preventivo e consuntivo</h2>");
    b.push_str("<table><thead><tr><th>Cod.</th><th>Voce</th><th class=\"n\">Preventivo</th><th class=\"n\">Consuntivo</th><th class=\"n\">Scostamento</th><th class=\"n\">%</th></tr></thead><tbody>");
    for r in righe {
        let perc = if r.preventivo > 0 { format!("{:+.0}%", r.scostamento() as f64 * 100.0 / r.preventivo as f64) } else { String::new() };
        b.push_str(&format!(
            "<tr{}><td>{}</td><td>{}{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n muto\">{}</td></tr>",
            if r.foglia { "" } else { " class=\"cap\"" },
            esc(&r.codice),
            esc(&r.descrizione),
            if r.sopravvenienza { " <i>(sopravvenienza)</i>" } else { "" },
            m(r.preventivo),
            m(r.consuntivo),
            n(r.scostamento()),
            perc
        ));
    }
    b.push_str(&format!(
        "<tr class=\"tot\"><td></td><td>Totale</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td></td></tr></tbody></table>",
        m(tot_prev),
        m(tot_cons),
        n(tot_cons - tot_prev)
    ));
    if non_imp > 0 {
        b.push_str(&format!("<p class=\"nota neg\">Attenzione: fatture per {} non imputate ad alcuna voce di spesa (escluse dal riparto).</p>", m(non_imp)));
    }
    b
}

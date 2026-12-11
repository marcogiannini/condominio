//! Verbale dell'assemblea (art. 1136 u.c. c.c.): contenuto che consente di verificare convocazione, costituzione,
//! presenze (di persona e per delega, con i millesimi), votazioni nominative e maggioranze; più il registro dei verbali.

use crate::assemblee::{Assemblea, MAGGIORANZE};
use crate::convocazione::nome_modo;
use crate::db::Db;
use crate::stampe::esc;
use crate::util::*;
use anyhow::{bail, Result};
use std::collections::HashMap;

fn mill(micro: i64) -> String {
    format!("{}‰", format_millesimi(micro))
}

fn par(t: &str) -> String {
    esc(t.trim()).replace('\n', "<br>")
}

impl Db {
    /// Verbale completo, pronto per la firma di presidente e segretario.
    pub fn html_verbale(&self, id: i64) -> Result<String> {
        let a = self.assemblea(id)?;
        if a.stato != "tenuta" && a.stato != "verbalizzata" {
            bail!("Il verbale si genera dopo lo svolgimento dell'assemblea");
        }
        let d = self.dati_assemblea(id)?;
        let conv = a.convocazione_tenuta.unwrap_or(1);
        let q = self.quorum_costitutivo(id, conv)?;
        let data = if conv == 2 { a.data_seconda.clone().unwrap_or_else(|| a.data_prima.clone()) } else { a.data_prima.clone() };
        let ora = if !d.ora_apertura.trim().is_empty() { d.ora_apertura.clone() } else if conv == 2 { a.ora_seconda.clone() } else { a.ora_prima.clone() };
        let (nome, indirizzo): (String, String) = self.conn.query_row("SELECT nome,indirizzo||' '||citta FROM condominio WHERE id=?1", [a.condominio_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let nome_c = if nome.trim().to_lowercase().starts_with("condominio") { nome.trim().to_string() } else { format!("Condominio {}", nome.trim()) };
        let tab_nome: String = match a.tabella_id {
            Some(t) => self.conn.query_row("SELECT nome FROM tabella_millesimale WHERE id=?1", [t], |r| r.get(0)).unwrap_or_default(),
            None => String::new(),
        };
        let presenti = self.elenco_presenze(id)?;
        let dest = self.destinatari_assemblea(id)?;
        let invii = self.invii_assemblea(id)?;
        let mut b = String::new();

        // ---- prima convocazione deserta
        if conv == 2 {
            b.push_str(&format!(
                "<section class=\"pag\"><h2>Verbale di prima convocazione deserta</h2><p>Il giorno <b>{}</b> alle ore <b>{}</b> presso {}, nel giorno e nell'ora fissati per la <b>prima convocazione</b> dell'assemblea {} del {}, \
                 constatato che non era raggiunto il quorum costitutivo (almeno due terzi del valore dell'edificio e la maggioranza dei partecipanti al condominio, art. 1136 c. 1 c.c.), l'assemblea è dichiarata <b>deserta</b> e rinviata alla seconda convocazione del <b>{}</b> alle ore <b>{}</b>.</p>{}<div class=\"firme\"><div>L'amministratore</div></div></section>",
                data_it(&a.data_prima),
                esc(&a.ora_prima),
                if a.luogo.trim().is_empty() { "la sede indicata nell'avviso".to_string() } else { esc(a.luogo.trim()) },
                a.tipo,
                esc(&nome_c),
                data_it(&data),
                esc(&a.ora_seconda),
                if d.prima_deserta.trim().is_empty() { String::new() } else { format!("<p>{}</p>", par(&d.prima_deserta)) }
            ));
        }

        // ---- apertura
        b.push_str(&format!(
            "<section><h2>Verbale di assemblea {} – {}ª convocazione</h2><p>Il giorno <b>{}</b> alle ore <b>{}</b>{}, si è riunita l'assemblea {} dei condòmini del <b>{}</b> ({}), {}convocata per discutere e deliberare sul seguente ordine del giorno:</p><ol class=\"odg\">",
            a.tipo,
            conv,
            data_it(&data),
            esc(&ora),
            match a.modalita.as_str() {
                "online" => " in videoconferenza".to_string(),
                "mista" => format!(" presso {} e in videoconferenza", esc(a.luogo.trim())),
                _ => format!(" presso {}", esc(a.luogo.trim())),
            },
            a.tipo,
            esc(&nome_c),
            esc(indirizzo.trim()),
            if d.convocata_da == "condomino" { "dai condòmini ai sensi dell'art. 66 disp. att. c.c., " } else { "dall'amministratore, " }
        ));
        let punti = self.elenco_punti(id)?;
        for p in &punti {
            b.push_str(&format!("<li>{}</li>", esc(&p.titolo)));
        }
        b.push_str("</ol>");
        if a.modalita != "presenza" && !d.link.trim().is_empty() {
            b.push_str(&format!("<p>Collegamento in videoconferenza: {}.</p>", esc(d.link.trim())));
        }

        // ---- regolarità della convocazione
        let tutti_invitati = !dest.is_empty() && dest.iter().all(|x| invii.contains_key(&x.persona_id));
        b.push_str("<h3>Regolarità della convocazione</h3>");
        if tutti_invitati {
            let mut modi: Vec<&str> = invii.values().map(|v| nome_modo(&v.0)).collect();
            modi.sort();
            modi.dedup();
            let date: Vec<String> = invii.values().map(|v| v.1.clone()).collect();
            let (primo, ultimo) = (date.iter().min().cloned().unwrap_or_default(), date.iter().max().cloned().unwrap_or_default());
            b.push_str(&format!(
                "<p>Il presidente dà atto che l'avviso di convocazione, contenente l'ordine del giorno, il luogo e l'ora della riunione, è stato comunicato a tutti i {} aventi diritto a mezzo {} {}, ed è quindi stato inviato nel termine di almeno cinque giorni prima della prima convocazione (art. 66 disp. att. c.c.).</p>",
                dest.len(),
                modi.join(", ").to_lowercase(),
                if primo == ultimo { format!("il {}", data_it(&primo)) } else { format!("dal {} al {}", data_it(&primo), data_it(&ultimo)) }
            ));
            // il «nei termini» viene affermato solo se vero
            if let Some(t) = Self::termine_avviso(&a) {
                if invii.values().any(|v| parse_data(&v.1).map(|x| x > t).unwrap_or(false)) {
                    b.push_str("<p class=\"nota\"><b>Attenzione:</b> alcuni avvisi risultano inviati oltre il termine di legge.</p>");
                }
            }
        } else {
            b.push_str("<p>Il presidente verifica la regolarità della convocazione e il rispetto dei termini dell'art. 66 disp. att. c.c.</p>");
        }

        // ---- presenze
        let nome_pres = |u: i64| presenti.iter().find(|p| p.unita_id == u).map(|p| p.titolare.clone()).unwrap_or_default();
        b.push_str(&format!(
            "<h3>Condòmini presenti</h3><p class=\"muto\">Millesimi riferiti alla tabella «{}».</p><table><thead><tr><th>Unità</th><th>Condòmino</th><th>Intervento</th><th class=\"n\">Millesimi</th></tr></thead><tbody>",
            esc(&tab_nome)
        ));
        for p in &presenti {
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>",
                esc(&p.unita),
                esc(&p.titolare),
                if p.rappresentante.trim().is_empty() { "di persona".to_string() } else { format!("per delega, rappresentato da {}", esc(p.rappresentante.trim())) },
                mill(p.millesimi_micro)
            ));
        }
        b.push_str(&format!(
            "<tr class=\"tot\"><td colspan=\"3\">Totale presenti: {} condòmini su {}</td><td class=\"n\">{} su {}</td></tr></tbody></table>",
            q.teste_presenti,
            q.teste_totali,
            mill(q.millesimi_presenti),
            mill(q.millesimi_totali)
        ));
        let in_sala: std::collections::HashSet<i64> = presenti.iter().map(|p| p.unita_id).collect();
        let mut assenti: Vec<(String, String, i64)> = vec![];
        for u in self.elenco_unita(a.condominio_id)? {
            if in_sala.contains(&u.id) {
                continue;
            }
            let micro = a.tabella_id.map(|t| self.millesimo(t, u.id).unwrap_or(0)).unwrap_or(0);
            if micro == 0 {
                continue;
            }
            let tit = self.elenco_titolari(u.id)?.into_iter().filter(|t| t.ruolo == "proprietario").map(|t| t.persona).collect::<Vec<_>>().join(", ");
            assenti.push((u.etichetta(), tit, micro));
        }
        if !assenti.is_empty() {
            b.push_str("<p><b>Assenti:</b> ");
            b.push_str(&assenti.iter().map(|(u, t, m)| format!("{} ({}, {})", esc(t), esc(u), mill(*m))).collect::<Vec<_>>().join("; "));
            b.push_str(".</p>");
        }
        // deleghe
        let mut deleghe: HashMap<String, (usize, i64)> = HashMap::new();
        for p in presenti.iter().filter(|p| !p.rappresentante.trim().is_empty()) {
            let e = deleghe.entry(p.rappresentante.trim().to_string()).or_default();
            e.0 += 1;
            e.1 += p.millesimi_micro;
        }
        if q.teste_totali > 20 {
            for (r, (n, m)) in &deleghe {
                if *n * 5 > q.teste_totali && *m * 5 > q.millesimi_totali {
                    b.push_str(&format!("<p class=\"nota\"><b>Attenzione:</b> {} rappresenta {} condòmini ({}), oltre il limite di un quinto previsto dall'art. 67 disp. att. c.c.</p>", esc(r), n, mill(*m)));
                }
            }
        }

        // ---- presidente, segretario, costituzione
        b.push_str(&format!(
            "<h3>Costituzione dell'assemblea</h3><p>Assume la presidenza <b>{}</b>, che chiama a fungere da segretario <b>{}</b>. Il presidente verifica le deleghe scritte, che vengono acquisite agli atti, e constata che sono presenti {} condòmini su {}, rappresentanti {} su {} (<b>{}</b> del valore dell'edificio).</p>",
            esc(&a.presidente),
            esc(&a.segretario),
            q.teste_presenti,
            q.teste_totali,
            mill(q.millesimi_presenti),
            mill(q.millesimi_totali),
            if q.millesimi_totali > 0 { format!("{:.2}%", q.millesimi_presenti as f64 * 100.0 / q.millesimi_totali as f64).replace('.', ",") } else { "—".into() }
        ));
        b.push_str(&format!(
            "<p>{} Il presidente dichiara l'assemblea <b>regolarmente costituita</b> e atta a deliberare sugli argomenti all'ordine del giorno.</p>",
            if conv == 1 {
                "Quorum costitutivo richiesto in prima convocazione (art. 1136 c. 1 c.c.): almeno 2/3 del valore dell'edificio e la maggioranza dei partecipanti, raggiunto."
            } else {
                "Quorum costitutivo richiesto in seconda convocazione (art. 1136 c. 3 c.c.): almeno 1/3 del valore dell'edificio e 1/3 dei partecipanti, raggiunto."
            }
        ));

        // ---- punti
        b.push_str("<h3>Discussione e deliberazioni</h3>");
        for p in &punti {
            let pd = self.dati_punto(p.id)?;
            let e = self.esito_punto(p.id)?;
            let voti = self.voti_punto(p.id)?;
            b.push_str(&format!("<div class=\"punto\"><h4>Punto {} – {}</h4>", p.numero, esc(&p.titolo)));
            if !p.descrizione.trim().is_empty() {
                b.push_str(&format!("<p class=\"muto\">{}</p>", par(&p.descrizione)));
            }
            if !pd.discussione.trim().is_empty() {
                b.push_str(&format!("<p><b>Discussione.</b> {}</p>", par(&pd.discussione)));
            }
            if !pd.dichiarazioni.trim().is_empty() {
                b.push_str(&format!("<p><b>Dichiarazioni a verbale.</b> {}</p>", par(&pd.dichiarazioni)));
            }
            if voti.is_empty() {
                b.push_str("<p><i>Il punto è stato discusso senza che si sia proceduto a votazione.</i></p></div>");
                continue;
            }
            let proposta = if pd.delibera_testo.trim().is_empty() { p.titolo.clone() } else { pd.delibera_testo.clone() };
            b.push_str(&format!("<p><b>Proposta posta in votazione:</b> {}</p>", par(&proposta)));
            let elenco = |scelta: &str| -> String {
                let v: Vec<String> = voti
                    .iter()
                    .filter(|x| x.1 == scelta)
                    .map(|x| {
                        let m = a.tabella_id.map(|t| self.millesimo(t, x.0).unwrap_or(0)).unwrap_or(0);
                        format!("{} ({})", esc(&nome_pres(x.0)), mill(m))
                    })
                    .collect();
                if v.is_empty() {
                    "nessuno".to_string()
                } else {
                    v.join("; ")
                }
            };
            b.push_str(&format!(
                "<table><thead><tr><th>Voto</th><th class=\"n\">Condòmini</th><th class=\"n\">Millesimi</th><th>Nominativi</th></tr></thead><tbody>\
                 <tr><td>Favorevoli</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td></tr>\
                 <tr><td>Contrari</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td></tr>\
                 <tr><td>Astenuti</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td></tr></tbody></table>",
                e.fav_teste,
                mill(e.fav_mill),
                elenco("favorevole"),
                e.con_teste,
                mill(e.con_mill),
                elenco("contrario"),
                e.ast_teste,
                mill(e.ast_mill),
                elenco("astenuto")
            ));
            let magg = MAGGIORANZE.iter().find(|m| m.0 == p.maggioranza).map(|m| m.1.split(" – ").next().unwrap_or(m.0)).unwrap_or("");
            b.push_str(&format!(
                "<p class=\"muto\">Maggioranza richiesta: {} – {}.</p><p><b>Esito: {}</b></p></div>",
                esc(magg),
                esc(&e.regola),
                if e.approvato { "DELIBERA APPROVATA" } else { "DELIBERA NON APPROVATA" }
            ));
        }
        if !d.dichiarazioni.trim().is_empty() {
            b.push_str(&format!("<h3>Dichiarazioni a verbale</h3><p>{}</p>", par(&d.dichiarazioni)));
        }
        b.push_str(&format!(
            "<p>Esauriti gli argomenti all'ordine del giorno, il presidente dichiara chiusa l'assemblea{}.</p><p>Letto, approvato e sottoscritto.</p>\
             <div class=\"firme\"><div>Il segretario<br>{}</div><div>Il presidente<br>{}</div></div>\
             <p class=\"nota\">Il verbale è trascritto nel registro dei verbali tenuto dall'amministratore ed è trasmesso a tutti i condòmini con le stesse formalità previste per la convocazione (art. 66 c. 6 disp. att. c.c.).</p></section>",
            if d.ora_chiusura.trim().is_empty() { String::new() } else { format!(" alle ore {}", esc(d.ora_chiusura.trim())) },
            esc(&a.segretario),
            esc(&a.presidente)
        ));
        let titolo = format!("Verbale di assemblea {} del {}", a.tipo, data_it(&data));
        self.pagina_html(a.condominio_id, &titolo, &b)
    }

    /// Registro dei verbali (art. 1130 n. 7 c.c.): elenco cronologico delle assemblee verbalizzate con le delibere.
    pub fn html_registro_verbali(&self, cond: i64) -> Result<String> {
        let mut ass: Vec<Assemblea> = self.elenco_assemblee(cond)?.into_iter().filter(|a| a.stato == "tenuta" || a.stato == "verbalizzata").collect();
        ass.sort_by(|x, y| x.data_prima.cmp(&y.data_prima).then(x.id.cmp(&y.id)));
        let mut b = String::from("<table><thead><tr><th>N.</th><th>Data</th><th>Tipo</th><th>Conv.</th><th>Presidente / segretario</th><th>Deliberazioni</th><th>Stato</th></tr></thead><tbody>");
        for (i, a) in ass.iter().enumerate() {
            let conv = a.convocazione_tenuta.unwrap_or(1);
            let data = if conv == 2 { a.data_seconda.clone().unwrap_or_default() } else { a.data_prima.clone() };
            let mut delibere = vec![];
            for p in self.elenco_punti(a.id)? {
                if self.voti_punto(p.id)?.is_empty() {
                    continue;
                }
                let e = self.esito_punto(p.id)?;
                delibere.push(format!("{}. {} – {}", p.numero, esc(&p.titolo), if e.approvato { "approvata" } else { "non approvata" }));
            }
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}ª</td><td>{} / {}</td><td>{}</td><td>{}</td></tr>",
                i + 1,
                data_it(&data),
                a.tipo,
                conv,
                esc(&a.presidente),
                esc(&a.segretario),
                delibere.join("<br>"),
                if a.stato == "verbalizzata" { "chiuso" } else { "in corso" }
            ));
        }
        b.push_str("</tbody></table><p class=\"nota\">Il registro è tenuto dall'amministratore; i verbali firmati sono conservati in ordine cronologico.</p>");
        self.pagina_html(cond, "Registro dei verbali di assemblea", &b)
    }
}

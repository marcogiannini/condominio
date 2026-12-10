//! Attribuzione delle spese tra i soggetti dell'unità (manuale Domustudio: «Coefficienti di attribuzione degli importi»,
//! «Eccezioni nelle ripartizioni», «Subentri»).
//!
//! La quota di un'unità su una voce di spesa si divide tra i ruoli Pr (proprietario), Co (conduttore), Us (usufruttuario)
//! e As (altro soggetto) secondo i coefficienti del conto — o dell'eccezione per quell'unità. Un ruolo assente
//! nell'unità passa automaticamente al proprietario. Dentro lo stesso ruolo la quota si divide tra i soggetti in
//! proporzione alla quota di titolarità e ai giorni di permanenza nel periodo (subentri).
//!
//! Senza coefficienti definiti si mantiene il comportamento storico: paga chi ha il flag «paga le spese»
//! (tipicamente l'inquilino), altrimenti i proprietari.

use crate::anagrafica::Titolarita;
use crate::db::Db;
use crate::util::*;
use anyhow::{bail, Result};
use chrono::{Duration, NaiveDate};
use rusqlite::{params, OptionalExtension};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, PartialOrd, Ord)]
pub struct Coefficienti {
    pub pr: i64,
    pub co: i64,
    pub us: i64,
    pub altro: i64,
}

impl Coefficienti {
    pub fn solo_proprietario() -> Self {
        Coefficienti { pr: 100, co: 0, us: 0, altro: 0 }
    }
    pub fn somma(&self) -> i64 {
        self.pr + self.co + self.us + self.altro
    }
    /// Descrizione breve, es. «Pr 70 · Co 30».
    pub fn descrizione(&self) -> String {
        let mut v = vec![];
        for (n, x) in [("Pr", self.pr), ("Co", self.co), ("Us", self.us), ("As", self.altro)] {
            if x > 0 {
                v.push(format!("{} {}", n, x));
            }
        }
        v.join(" · ")
    }
}

#[derive(Clone, Debug)]
pub struct Eccezione {
    pub unita_id: i64,
    pub unita: String,
    pub coeff: Coefficienti,
}

#[derive(Clone, Debug)]
pub struct RigaSubentro {
    pub unita_id: i64,
    pub unita: String,
    pub titolarita_id: i64,
    pub ruolo: String,
    pub persona: String,
    pub dal: Option<String>,
    pub al: Option<String>,
    pub giorni: i64,
    /// Percentuale di permanenza nell'esercizio, in ppm (1_000_000 = 100%).
    pub quota_ppm: i64,
}

pub const CRITERI_SUBENTRI: [(&str, &str); 2] = [
    ("giorni", "Proporzionale ai giorni di godimento"),
    ("inizio", "A chi era titolare all'inizio dell'esercizio"),
];

fn giorni_sovrapposti(t: &Titolarita, dal: NaiveDate, al: NaiveDate) -> i64 {
    let inizio = t.dal.as_deref().and_then(parse_data).map(|d| d.max(dal)).unwrap_or(dal);
    let fine = t.al.as_deref().and_then(parse_data).map(|d| d.min(al)).unwrap_or(al);
    ((fine - inizio).num_days() + 1).max(0)
}

impl Db {
    // ------------------------------------------------------ coefficienti del conto
    pub fn attribuzione_voce(&self, voce: i64) -> Result<Option<Coefficienti>> {
        Ok(self
            .conn
            .query_row("SELECT pr,co,us,altro FROM voce_attribuzione WHERE voce_id=?1", [voce], |r| {
                Ok(Coefficienti { pr: r.get(0)?, co: r.get(1)?, us: r.get(2)?, altro: r.get(3)? })
            })
            .optional()?)
    }

    /// `None` ripristina il comportamento storico (paga il proprietario / chi ha il flag «paga le spese»).
    pub fn imposta_attribuzione_voce(&self, voce: i64, c: Option<Coefficienti>) -> Result<()> {
        self.controlla_voce_modificabile(voce)?;
        match c {
            None => {
                self.conn.execute("DELETE FROM voce_attribuzione WHERE voce_id=?1", [voce])?;
            }
            Some(c) => {
                if c.pr < 0 || c.co < 0 || c.us < 0 || c.altro < 0 || c.somma() <= 0 {
                    bail!("I coefficienti devono essere positivi e la loro somma maggiore di zero");
                }
                self.conn.execute(
                    "INSERT INTO voce_attribuzione(voce_id,pr,co,us,altro) VALUES(?1,?2,?3,?4,?5)
                     ON CONFLICT(voce_id) DO UPDATE SET pr=?2,co=?3,us=?4,altro=?5",
                    params![voce, c.pr, c.co, c.us, c.altro],
                )?;
            }
        }
        Ok(())
    }

    pub fn eccezioni_voce(&self, voce: i64) -> Result<Vec<Eccezione>> {
        let mut st = self.conn.prepare(
            "SELECT e.unita_id,e.pr,e.co,e.us,e.altro FROM voce_eccezione e JOIN unita u ON u.id=e.unita_id
             WHERE e.voce_id=?1 ORDER BY u.scala,u.interno,u.id",
        )?;
        let righe: Vec<(i64, Coefficienti)> = st
            .query_map([voce], |r| Ok((r.get(0)?, Coefficienti { pr: r.get(1)?, co: r.get(2)?, us: r.get(3)?, altro: r.get(4)? })))?
            .collect::<Result<_, _>>()?;
        let mut out = vec![];
        for (u, coeff) in righe {
            let nome: String = self
                .conn
                .query_row("SELECT scala,piano,interno,tipo FROM unita WHERE id=?1", [u], |r| {
                    Ok(crate::anagrafica::Unita { scala: r.get(0)?, piano: r.get(1)?, interno: r.get(2)?, tipo: r.get(3)?, ..Default::default() }.etichetta())
                })
                .unwrap_or_default();
            out.push(Eccezione { unita_id: u, unita: nome, coeff });
        }
        Ok(out)
    }

    /// Imposta l'eccezione per un'unità. Con `propaga` la applica a tutte le voci dell'esercizio con lo stesso conto
    /// padre (i «sottoconti») oppure, con `a_tutte`, a tutte le voci dell'esercizio.
    pub fn imposta_eccezione(&self, voce: i64, unita: i64, c: Coefficienti, propaga: Option<bool>) -> Result<usize> {
        if c.pr < 0 || c.co < 0 || c.us < 0 || c.altro < 0 || c.somma() <= 0 {
            bail!("I coefficienti devono essere positivi e la loro somma maggiore di zero");
        }
        self.controlla_voce_modificabile(voce)?;
        let mut bersagli = vec![voce];
        if let Some(a_tutte) = propaga {
            let (es, parent): (i64, Option<i64>) =
                self.conn.query_row("SELECT esercizio_id,parent_id FROM voce_spesa WHERE id=?1", [voce], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let mut st = self.conn.prepare("SELECT id,parent_id FROM voce_spesa WHERE esercizio_id=?1")?;
            let tutte: Vec<(i64, Option<i64>)> = st.query_map([es], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            for (id, p) in tutte {
                let stesso_conto = parent.is_some() && p == parent || Some(id) == parent || (parent.is_none() && p == Some(voce));
                if id != voce && (a_tutte || stesso_conto) {
                    bersagli.push(id);
                }
            }
        }
        for b in &bersagli {
            self.conn.execute(
                "INSERT INTO voce_eccezione(voce_id,unita_id,pr,co,us,altro) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(voce_id,unita_id) DO UPDATE SET pr=?3,co=?4,us=?5,altro=?6",
                params![b, unita, c.pr, c.co, c.us, c.altro],
            )?;
        }
        Ok(bersagli.len())
    }

    pub fn rimuovi_eccezione(&self, voce: i64, unita: i64) -> Result<()> {
        self.controlla_voce_modificabile(voce)?;
        self.conn.execute("DELETE FROM voce_eccezione WHERE voce_id=?1 AND unita_id=?2", params![voce, unita])?;
        Ok(())
    }

    pub fn criterio_subentri_voce(&self, voce: i64) -> String {
        self.conn
            .query_row("SELECT criterio_subentri FROM voce_spesa WHERE id=?1", [voce], |r| r.get(0))
            .unwrap_or_else(|_| "giorni".into())
    }

    pub fn imposta_criterio_subentri(&self, voce: i64, criterio: &str) -> Result<()> {
        if !CRITERI_SUBENTRI.iter().any(|c| c.0 == criterio) {
            bail!("Criterio non valido");
        }
        self.conn.execute("UPDATE voce_spesa SET criterio_subentri=?2 WHERE id=?1", params![voce, criterio])?;
        Ok(())
    }

    /// Una voce ancorata a un piano rate attivo non può cambiare i criteri di attribuzione: i riparti sarebbero incoerenti.
    fn controlla_voce_modificabile(&self, voce: i64) -> Result<()> {
        if self.voce_ancorata_pub(voce)? {
            bail!("La voce è ancorata a un piano rate attivo: annulla prima il piano per cambiare l'attribuzione");
        }
        Ok(())
    }

    // ------------------------------------------------------------ calcolo
    /// Coefficienti applicabili a (voce, unità): eccezione > coefficienti del conto > None (comportamento storico).
    pub fn coefficienti_applicabili(&self, voce: Option<i64>, unita: i64) -> Result<Option<Coefficienti>> {
        let Some(voce) = voce else {
            return Ok(None);
        };
        let ecc = self
            .conn
            .query_row("SELECT pr,co,us,altro FROM voce_eccezione WHERE voce_id=?1 AND unita_id=?2", params![voce, unita], |r| {
                Ok(Coefficienti { pr: r.get(0)?, co: r.get(1)?, us: r.get(2)?, altro: r.get(3)? })
            })
            .optional()?;
        if ecc.is_some() {
            return Ok(ecc);
        }
        self.attribuzione_voce(voce)
    }

    /// Ripartisce `importo` (quota dell'unità) tra i soggetti nel periodo `[dal, al]`.
    /// `per_giorni = false` considera solo i titolari presenti alla data `dal` (preventivo: «soggetti presenti all'apertura»).
    pub fn soggetti_quota(&self, coeff: Option<Coefficienti>, unita: i64, importo: Cents, dal: NaiveDate, al: NaiveDate, per_giorni: bool) -> Result<Vec<(i64, Cents)>> {
        let titolari = self.elenco_titolari(unita)?;
        let pesi_titolare = |t: &Titolarita| -> i64 {
            let giorni = if per_giorni {
                giorni_sovrapposti(t, dal, al)
            } else {
                let dentro = t.dal.as_deref().and_then(parse_data).map(|d| d <= dal).unwrap_or(true)
                    && t.al.as_deref().and_then(parse_data).map(|d| d >= dal).unwrap_or(true);
                dentro as i64
            };
            t.quota_ppm * giorni
        };
        let del_ruolo = |ruolo: &str| -> Vec<(i64, i64)> {
            titolari.iter().filter(|t| t.ruolo == ruolo).map(|t| (t.persona_id, pesi_titolare(t))).filter(|x| x.1 > 0).collect()
        };
        let mut ruoli: Vec<(&str, i64)>;
        match coeff {
            Some(c) => {
                ruoli = vec![("proprietario", c.pr), ("inquilino", c.co), ("usufruttuario", c.us), ("altro", c.altro)];
                // un ruolo assente passa al proprietario
                let mut verso_pr = 0;
                for r in ruoli.iter_mut().skip(1) {
                    if r.1 > 0 && del_ruolo(r.0).is_empty() {
                        verso_pr += r.1;
                        r.1 = 0;
                    }
                }
                ruoli[0].1 += verso_pr;
                if ruoli.iter().all(|r| r.1 == 0) {
                    ruoli[0].1 = 1;
                }
            }
            None => {
                // storico: chi ha il flag «paga le spese», altrimenti i proprietari
                let paganti: Vec<&Titolarita> = titolari.iter().filter(|t| t.paga_spese && pesi_titolare(t) > 0).collect();
                if !paganti.is_empty() {
                    let pesi: Vec<i64> = paganti.iter().map(|t| pesi_titolare(t)).collect();
                    return Ok(paganti.iter().zip(ripartisci(importo, &pesi)).map(|(t, c)| (t.persona_id, c)).collect());
                }
                ruoli = vec![("proprietario", 100)];
            }
        }
        let pesi_ruoli: Vec<i64> = ruoli.iter().map(|r| r.1).collect();
        let per_ruolo = ripartisci(importo, &pesi_ruoli);
        let mut out: Vec<(i64, Cents)> = vec![];
        for ((ruolo, _), quota) in ruoli.iter().zip(per_ruolo) {
            if quota == 0 && importo != 0 {
                continue;
            }
            let mut s = del_ruolo(ruolo);
            if s.is_empty() {
                // nessun titolare presente nel periodo: ripiego sui proprietari, poi su chiunque abbia il ruolo
                s = titolari.iter().filter(|t| t.ruolo == *ruolo).map(|t| (t.persona_id, t.quota_ppm.max(1))).collect();
                if s.is_empty() {
                    s = titolari.iter().filter(|t| t.ruolo == "proprietario").map(|t| (t.persona_id, t.quota_ppm.max(1))).collect();
                }
            }
            if s.is_empty() {
                bail!("L'unità {} non ha un proprietario/pagante: impossibile ripartire", unita);
            }
            let pesi: Vec<i64> = s.iter().map(|x| x.1).collect();
            for ((p, _), c) in s.iter().zip(ripartisci(quota, &pesi)) {
                out.push((*p, c));
            }
        }
        Ok(out)
    }

    // ------------------------------------------------------------- subentri
    /// «Effettua subentro»: chiude i titolari attuali del ruolo il giorno prima di `data` e, se indicato,
    /// inserisce il nuovo soggetto dal giorno `data`. Con `nuovo = None` l'unità risulta sfitta (non per il proprietario).
    pub fn effettua_subentro(&self, unita: i64, ruolo: &str, data: &str, nuovo: Option<i64>) -> Result<()> {
        if !RUOLI_SUBENTRO.contains(&ruolo) {
            bail!("Ruolo non valido");
        }
        let Some(giorno) = parse_data(data) else {
            bail!("Data di subentro non valida (usa GG/MM/AAAA)");
        };
        if ruolo == "proprietario" && nuovo.is_none() {
            bail!("Ogni unità ha sempre un proprietario: indica il nuovo soggetto");
        }
        self.atomico(|db| {
            let attuali: Vec<Titolarita> = db
                .elenco_titolari(unita)?
                .into_iter()
                .filter(|t| t.ruolo == ruolo && t.al.as_deref().and_then(parse_data).map(|a| a >= giorno).unwrap_or(true))
                .collect();
            for t in &attuali {
                if let Some(d) = t.dal.as_deref().and_then(parse_data) {
                    if d >= giorno {
                        bail!("Il subentro deve essere successivo all'ingresso di {} ({})", t.persona, data_it(t.dal.as_deref().unwrap_or("")));
                    }
                }
            }
            let ieri = (giorno - Duration::days(1)).format("%Y-%m-%d").to_string();
            let paga: bool = attuali.iter().any(|t| t.paga_spese);
            for t in &attuali {
                db.conn.execute("UPDATE titolarita SET al=?2 WHERE id=?1", params![t.id, ieri])?;
            }
            if let Some(p) = nuovo {
                db.conn.execute(
                    "INSERT INTO titolarita(unita_id,persona_id,ruolo,quota_ppm,paga_spese,dal) VALUES(?1,?2,?3,1000000,?4,?5)",
                    params![unita, p, ruolo, paga as i64, giorno.format("%Y-%m-%d").to_string()],
                )?;
            }
            Ok(())
        })
    }

    /// Imposta le date di ingresso/uscita di una titolarità (modifica di un subentro).
    pub fn modifica_periodo_titolarita(&self, id: i64, dal: Option<&str>, al: Option<&str>) -> Result<()> {
        let d = match dal.filter(|x| !x.trim().is_empty()) {
            Some(x) => Some(data_iso(x).ok_or_else(|| anyhow::anyhow!("Data di ingresso non valida"))?),
            None => None,
        };
        let a = match al.filter(|x| !x.trim().is_empty()) {
            Some(x) => Some(data_iso(x).ok_or_else(|| anyhow::anyhow!("Data di uscita non valida"))?),
            None => None,
        };
        if let (Some(x), Some(y)) = (&d, &a) {
            if y < x {
                bail!("La data di uscita precede quella di ingresso");
            }
        }
        self.conn.execute("UPDATE titolarita SET dal=?2,al=?3 WHERE id=?1", params![id, d, a])?;
        Ok(())
    }

    /// Stampa «Situazione subentri»: per ogni unità i soggetti con giorni di permanenza e relativa percentuale nell'esercizio.
    pub fn situazione_subentri(&self, esercizio: i64) -> Result<Vec<RigaSubentro>> {
        let (cond, dal, al): (i64, String, String) =
            self.conn.query_row("SELECT condominio_id,dal,al FROM esercizio WHERE id=?1", [esercizio], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let (d, a) = (parse_data(&dal).unwrap_or_else(oggi), parse_data(&al).unwrap_or_else(oggi));
        let totale = ((a - d).num_days() + 1).max(1);
        let mut out = vec![];
        for u in self.elenco_unita(cond)? {
            let titolari = self.elenco_titolari(u.id)?;
            for t in titolari {
                let giorni = giorni_sovrapposti(&t, d, a);
                if giorni == 0 && (t.dal.is_some() || t.al.is_some()) {
                    continue;
                }
                out.push(RigaSubentro {
                    unita_id: u.id,
                    unita: u.etichetta(),
                    titolarita_id: t.id,
                    ruolo: t.ruolo.clone(),
                    persona: t.persona.clone(),
                    dal: t.dal.clone(),
                    al: t.al.clone(),
                    giorni,
                    quota_ppm: (giorni as i128 * 1_000_000 / totale as i128) as i64,
                });
            }
        }
        Ok(out)
    }

    pub fn html_situazione_subentri(&self, esercizio: i64) -> Result<String> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let mut h = String::from("<table><tr><th>Unità</th><th>Ruolo</th><th>Soggetto</th><th>Dal</th><th>Al</th><th>Giorni</th><th>%</th></tr>");
        for r in self.situazione_subentri(esercizio)? {
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                crate::stampe::esc(&r.unita),
                crate::stampe::esc(&r.ruolo),
                if r.al.is_some() { " (ex)" } else { "" },
                crate::stampe::esc(&r.persona),
                r.dal.as_deref().map(data_it).unwrap_or_default(),
                r.al.as_deref().map(data_it).unwrap_or_default(),
                r.giorni,
                crate::util::format_fixed_pct(r.quota_ppm)
            ));
        }
        h.push_str("</table>");
        self.pagina_html(cond, "Situazione subentri", &h)
    }

    /// Stampa «Criteri di ripartizione»: coefficienti di attribuzione ed eccezioni per ogni voce di spesa.
    pub fn html_criteri_ripartizione(&self, esercizio: i64) -> Result<String> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [esercizio], |r| r.get(0))?;
        let mut h = String::from("<table><tr><th>Voce</th><th>Tabelle</th><th>Attribuzione</th><th>Subentri</th><th>Eccezioni</th></tr>");
        for v in self.elenco_voci(esercizio)? {
            let tab = self.tabelle_voce(v.id)?.iter().map(|t| format!("{} ({}%)", t.tabella, crate::util::format_fixed_pct(t.quota_ppm))).collect::<Vec<_>>().join("; ");
            let attr = self.attribuzione_voce(v.id)?.map(|c| c.descrizione()).unwrap_or_else(|| "proprietario".into());
            let ecc = self.eccezioni_voce(v.id)?.iter().map(|e| format!("{}: {}", e.unita, e.coeff.descrizione())).collect::<Vec<_>>().join("; ");
            let crit = CRITERI_SUBENTRI.iter().find(|c| c.0 == self.criterio_subentri_voce(v.id)).map(|c| c.1).unwrap_or("");
            h.push_str(&format!(
                "<tr><td>{} {}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                crate::stampe::esc(&v.codice),
                crate::stampe::esc(&v.descrizione),
                crate::stampe::esc(&tab),
                crate::stampe::esc(&attr),
                crate::stampe::esc(crit),
                crate::stampe::esc(&ecc)
            ));
        }
        h.push_str("</table>");
        self.pagina_html(cond, "Criteri di ripartizione", &h)
    }
}

pub const RUOLI_SUBENTRO: [&str; 4] = ["proprietario", "inquilino", "usufruttuario", "altro"];

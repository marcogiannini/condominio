//! Esercizi (manuale: «Esercizi», «Chiudere l'esercizio», «Creare l'esercizio successivo», «Saldi precedenti»,
//! «Pianificare in anticipo il preventivo del prossimo esercizio», «Copiare il piano dei conti da un altro condominio»).
//!
//! Ogni condominio ha un esercizio ordinario (annuale) e, se serve, esercizi straordinari (durata libera) e ausiliari
//! (spese ricorrenti separate, es. riscaldamento). Gli esercizi sono indipendenti: i saldi passano dall'uno all'altro
//! solo quando si crea l'esercizio successivo.

use crate::db::Db;
use crate::preventivo::{Esercizio, VoceSpesa};
use crate::util::*;
use anyhow::{bail, Result};
use chrono::Duration;
use rusqlite::params;
use std::collections::HashMap;

pub const TIPI_ESERCIZIO: [(&str, &str); 3] = [("ordinario", "Ordinario"), ("straordinario", "Straordinario"), ("ausiliario", "Ausiliario")];
pub const BASI_SUCCESSIVO: [(&str, &str); 3] = [("", "Come l'esercizio corrente"), ("preventivo", "% del preventivo"), ("consuntivo", "% del consuntivo")];

#[derive(Clone, Debug)]
pub struct SaldoRiga {
    pub persona_id: i64,
    pub persona: String,
    pub unita_id: i64,
    pub importo: Cents,
}

/// Preventivo della gestione successiva di una voce: base × percentuale ± importo fisso.
#[derive(Clone, Debug, Default)]
pub struct RegolaSuccessivo {
    pub base: String,
    pub ppm: i64,
    pub fisso: Cents,
}

fn arrotonda_a(importo: Cents, multiplo: Cents) -> Cents {
    if multiplo <= 1 {
        return importo;
    }
    let m = multiplo as i128;
    (((importo as i128) + m / 2) / m * m) as i64
}

impl Db {
    pub fn esercizio(&self, id: i64) -> Result<Esercizio> {
        Ok(self.conn.query_row("SELECT id,condominio_id,nome,dal,al,stato,tipo FROM esercizio WHERE id=?1", [id], |r| {
            Ok(Esercizio { id: r.get(0)?, condominio_id: r.get(1)?, nome: r.get(2)?, dal: r.get(3)?, al: r.get(4)?, stato: r.get(5)?, tipo: r.get(6)? })
        })?)
    }

    /// Un esercizio chiuso (lucchetto) non accetta nuove spese, voci o piani: protegge i bilanci approvati.
    pub fn esercizio_modificabile(&self, id: i64) -> Result<()> {
        let stato: Option<String> = self.conn.query_row("SELECT stato FROM esercizio WHERE id=?1", [id], |r| r.get(0)).ok();
        if stato.as_deref() == Some("chiuso") {
            bail!("L'esercizio è chiuso (lucchetto): riaprilo da Condomìni per modificarlo");
        }
        Ok(())
    }

    pub fn chiudi_esercizio(&self, id: i64) -> Result<()> {
        self.imposta_stato_esercizio(id, "chiuso")
    }

    pub fn riapri_esercizio(&self, id: i64) -> Result<()> {
        self.imposta_stato_esercizio(id, "aperto")
    }

    // ----------------------------------------------------------------- saldi
    pub fn imposta_saldo_iniziale(&self, esercizio: i64, persona: i64, unita: i64, importo: Cents) -> Result<()> {
        self.esercizio_modificabile(esercizio)?;
        if importo == 0 {
            self.conn.execute("DELETE FROM saldo_iniziale WHERE esercizio_id=?1 AND persona_id=?2 AND unita_id=?3", params![esercizio, persona, unita])?;
        } else {
            self.conn.execute(
                "INSERT INTO saldo_iniziale(esercizio_id,persona_id,unita_id,importo_cents) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(esercizio_id,persona_id,unita_id) DO UPDATE SET importo_cents=?4",
                params![esercizio, persona, unita, importo],
            )?;
        }
        Ok(())
    }

    pub fn saldi_iniziali(&self, esercizio: i64) -> Result<Vec<SaldoRiga>> {
        let mut st = self.conn.prepare(
            "SELECT s.persona_id,trim(p.cognome||' '||p.nome),s.unita_id,s.importo_cents FROM saldo_iniziale s
             JOIN persona p ON p.id=s.persona_id WHERE s.esercizio_id=?1 ORDER BY p.cognome,p.nome",
        )?;
        let v = st
            .query_map([esercizio], |r| Ok(SaldoRiga { persona_id: r.get(0)?, persona: r.get(1)?, unita_id: r.get(2)?, importo: r.get(3)? }))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn saldo_iniziale_persona(&self, esercizio: i64, persona: i64) -> Cents {
        self.conn
            .query_row("SELECT COALESCE(SUM(importo_cents),0) FROM saldo_iniziale WHERE esercizio_id=?1 AND persona_id=?2", params![esercizio, persona], |r| r.get(0))
            .unwrap_or(0)
    }

    /// Saldo a fine esercizio per ogni condòmino: saldo precedente + versato − spesa effettiva (consuntivo).
    /// Negativo = debito, positivo = credito. Un soggetto con più unità è già compensato (un solo saldo per persona).
    pub fn saldi_finali(&self, esercizio: i64) -> Result<Vec<SaldoRiga>> {
        let mut per_persona: HashMap<i64, SaldoRiga> = HashMap::new();
        for s in self.saldi_iniziali(esercizio)? {
            let e = per_persona.entry(s.persona_id).or_insert(SaldoRiga { persona_id: s.persona_id, persona: s.persona.clone(), unita_id: s.unita_id, importo: 0 });
            e.importo += s.importo;
        }
        for q in self.quote_consuntivo(esercizio)? {
            let e = per_persona.entry(q.persona_id).or_insert(SaldoRiga { persona_id: q.persona_id, persona: q.persona.clone(), unita_id: 0, importo: 0 });
            e.importo += q.versato - q.consuntivo;
        }
        let mut v: Vec<SaldoRiga> = per_persona.into_values().filter(|s| s.importo != 0).collect();
        v.sort_by(|a, b| a.persona.to_lowercase().cmp(&b.persona.to_lowercase()));
        Ok(v)
    }

    // ----------------------------------------------- preventivo successivo
    pub fn regola_successivo(&self, voce: i64) -> Result<RegolaSuccessivo> {
        Ok(self.conn.query_row("SELECT succ_base,succ_ppm,succ_fisso_cents FROM voce_spesa WHERE id=?1", [voce], |r| {
            Ok(RegolaSuccessivo { base: r.get(0)?, ppm: r.get(1)?, fisso: r.get(2)? })
        })?)
    }

    pub fn imposta_regola_successivo(&self, voce: i64, r: &RegolaSuccessivo) -> Result<()> {
        if !BASI_SUCCESSIVO.iter().any(|b| b.0 == r.base) {
            bail!("Base di calcolo non valida");
        }
        if r.ppm < 0 {
            bail!("La percentuale non può essere negativa");
        }
        self.conn.execute("UPDATE voce_spesa SET succ_base=?2,succ_ppm=?3,succ_fisso_cents=?4 WHERE id=?1", params![voce, r.base, r.ppm, r.fisso])?;
        Ok(())
    }

    /// Importo che la voce avrà nell'esercizio successivo.
    pub fn preventivo_successivo(&self, voce: i64) -> Result<Cents> {
        let r = self.regola_successivo(voce)?;
        let prev: Cents = self.conn.query_row("SELECT importo_cents FROM voce_spesa WHERE id=?1", [voce], |x| x.get(0))?;
        let base = match r.base.as_str() {
            "consuntivo" => self.consuntivo_voce(voce)?,
            "preventivo" => prev,
            _ => return Ok(prev),
        };
        let v = (base as i128 * r.ppm as i128 + 500_000) / 1_000_000;
        Ok((v as i64 + r.fisso).max(0))
    }

    /// «Imposta preventivo»: applica a tutte le voci la stessa percentuale rispetto al consuntivo o al preventivo
    /// dell'esercizio precedente (abbinando le voci per codice), con arrotondamento a un taglio.
    pub fn applica_rapporto_preventivo(&self, esercizio: i64, su_consuntivo: bool, ppm: i64, arrotondamento: Cents) -> Result<usize> {
        self.esercizio_modificabile(esercizio)?;
        let es = self.esercizio(esercizio)?;
        let prec: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM esercizio WHERE condominio_id=?1 AND dal<?2 ORDER BY dal DESC LIMIT 1",
                params![es.condominio_id, data_iso(&es.dal).unwrap_or(es.dal.clone())],
                |r| r.get(0),
            )
            .ok();
        let Some(prec) = prec else {
            bail!("Non c'è un esercizio precedente da cui partire");
        };
        let vecchie: HashMap<String, VoceSpesa> = self.elenco_voci(prec)?.into_iter().map(|v| (v.codice.clone(), v)).collect();
        let tutte = self.elenco_voci(esercizio)?;
        let con_figli: std::collections::HashSet<i64> = tutte.iter().filter_map(|v| v.parent_id).collect();
        let mut n = 0;
        for v in tutte.iter().filter(|v| !con_figli.contains(&v.id)) {
            let Some(old) = vecchie.get(&v.codice) else { continue };
            if self.voce_ancorata_pub(v.id)? {
                continue;
            }
            let base = if su_consuntivo { self.consuntivo_voce(old.id)? } else { old.importo_cents };
            let nuovo = arrotonda_a(((base as i128 * ppm as i128 + 500_000) / 1_000_000) as i64, arrotondamento);
            self.conn.execute("UPDATE voce_spesa SET importo_cents=?2 WHERE id=?1", params![v.id, nuovo])?;
            n += 1;
        }
        Ok(n)
    }

    // ------------------------------------------------ esercizio successivo
    /// «Crea es. successivo»: copia conti (con tabelle, attribuzioni, eccezioni e riduzioni), applica il preventivo della
    /// gestione successiva e porta i saldi finali come saldi iniziali. Non copia fatture, rate e movimenti.
    pub fn crea_esercizio_successivo(&self, esercizio: i64, nome: Option<&str>) -> Result<i64> {
        let e = self.esercizio(esercizio)?;
        if e.tipo == "straordinario" {
            bail!("Gli esercizi straordinari non hanno un esercizio successivo: chiudili per riportare i saldi nell'ordinario");
        }
        let fine = parse_data(&e.al).ok_or_else(|| anyhow::anyhow!("Data di fine esercizio non valida"))?;
        let dal = fine + Duration::days(1);
        let al = aggiungi_anni(dal, 1) - Duration::days(1);
        let dal_s = dal.format("%Y-%m-%d").to_string();
        let esiste: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM esercizio WHERE condominio_id=?1 AND tipo=?2 AND dal=?3",
            params![e.condominio_id, e.tipo, dal_s],
            |r| r.get(0),
        )?;
        if esiste > 0 {
            bail!("L'esercizio successivo esiste già");
        }
        let saldi = self.saldi_finali(esercizio)?;
        self.atomico(|db| {
            let nome_nuovo = nome.map(|s| s.to_string()).unwrap_or_else(|| {
                let suffisso = if e.tipo == "ausiliario" { format!(" – {}", e.nome.split(" – ").next().unwrap_or("")) } else { String::new() };
                format!("{}{}", dal.format("%Y"), if e.tipo == "ausiliario" { suffisso } else { String::new() })
            });
            db.conn.execute(
                "INSERT INTO esercizio(condominio_id,nome,dal,al,tipo) VALUES(?1,?2,?3,?4,?5)",
                params![e.condominio_id, nome_nuovo, dal_s, al.format("%Y-%m-%d").to_string(), e.tipo],
            )?;
            let nuovo = db.conn.last_insert_rowid();
            db.copia_piano_conti(esercizio, nuovo, None, true)?;
            for s in saldi {
                db.conn.execute(
                    "INSERT INTO saldo_iniziale(esercizio_id,persona_id,unita_id,importo_cents) VALUES(?1,?2,?3,?4)",
                    params![nuovo, s.persona_id, s.unita_id, s.importo],
                )?;
            }
            Ok(nuovo)
        })
    }

    /// Copia le voci di `da` in `a`. Con `usa_successivo` l'importo segue la regola «gestione successiva».
    /// `solo` limita ai codici indicati (con i relativi capitoli). Le tabelle si abbinano per codice.
    fn copia_piano_conti(&self, da: i64, a: i64, solo: Option<&[i64]>, usa_successivo: bool) -> Result<usize> {
        let cond_a: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [a], |r| r.get(0))?;
        let cond_da: i64 = self.conn.query_row("SELECT condominio_id FROM esercizio WHERE id=?1", [da], |r| r.get(0))?;
        let stesso = cond_a == cond_da;
        let voci = self.elenco_voci(da)?;
        let mut incluse: std::collections::HashSet<i64> = match solo {
            Some(s) => s.iter().copied().collect(),
            None => voci.iter().map(|v| v.id).collect(),
        };
        // includi i capitoli delle voci scelte
        let per_id: HashMap<i64, &VoceSpesa> = voci.iter().map(|v| (v.id, v)).collect();
        let scelte: Vec<i64> = incluse.iter().copied().collect();
        for id in scelte {
            let mut cur = per_id.get(&id).and_then(|v| v.parent_id);
            while let Some(p) = cur {
                incluse.insert(p);
                cur = per_id.get(&p).and_then(|v| v.parent_id);
            }
        }
        let esistenti: HashMap<String, i64> = self.elenco_voci(a)?.into_iter().map(|v| (v.codice, v.id)).collect();
        let mut mappa: HashMap<i64, i64> = HashMap::new();
        let mut copiate = 0;
        // i padri prima dei figli
        let mut da_fare: Vec<&VoceSpesa> = voci.iter().filter(|v| incluse.contains(&v.id)).collect();
        let mut guardia = 0;
        while !da_fare.is_empty() && guardia < 20 {
            guardia += 1;
            let mut resto = vec![];
            for v in da_fare {
                if let Some(p) = v.parent_id {
                    if !mappa.contains_key(&p) {
                        resto.push(v);
                        continue;
                    }
                }
                if let Some(&gia) = esistenti.get(&v.codice) {
                    mappa.insert(v.id, gia);
                    continue;
                }
                let importo = if usa_successivo { self.preventivo_successivo(v.id)? } else { v.importo_cents };
                let tabella: Option<i64> = if stesso {
                    v.tabella_id
                } else {
                    v.tabella_id.and_then(|t| {
                        self.conn
                            .query_row(
                                "SELECT n.id FROM tabella_millesimale o JOIN tabella_millesimale n ON n.codice=o.codice AND n.condominio_id=?2 WHERE o.id=?1",
                                params![t, cond_a],
                                |r| r.get(0),
                            )
                            .ok()
                    })
                };
                let (sb, sp, sf, crit, agev): (String, i64, i64, String, String) = self.conn.query_row(
                    "SELECT succ_base,succ_ppm,succ_fisso_cents,criterio_subentri,agevolazione FROM voce_spesa WHERE id=?1",
                    [v.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )?;
                self.conn.execute(
                    "INSERT INTO voce_spesa(esercizio_id,parent_id,codice,descrizione,importo_cents,tabella_id,sopravvenienza,succ_base,succ_ppm,succ_fisso_cents,criterio_subentri,agevolazione)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                    params![a, v.parent_id.and_then(|p| mappa.get(&p).copied()), v.codice, v.descrizione, importo, tabella, v.sopravvenienza as i64, sb, sp, sf, crit, agev],
                )?;
                let nuova = self.conn.last_insert_rowid();
                mappa.insert(v.id, nuova);
                copiate += 1;
                // riparti, attribuzioni, eccezioni e riduzioni: solo nello stesso condominio (le unità sono le stesse)
                self.conn.execute(
                    "INSERT INTO voce_attribuzione(voce_id,pr,co,us,altro) SELECT ?2,pr,co,us,altro FROM voce_attribuzione WHERE voce_id=?1",
                    params![v.id, nuova],
                )?;
                if stesso {
                    self.conn.execute(
                        "INSERT INTO voce_tabella(voce_id,tabella_id,quota_ppm) SELECT ?2,tabella_id,quota_ppm FROM voce_tabella WHERE voce_id=?1",
                        params![v.id, nuova],
                    )?;
                    self.conn.execute(
                        "INSERT INTO voce_riduzione(voce_id,unita_id,riduzione_ppm,motivo) SELECT ?2,unita_id,riduzione_ppm,motivo FROM voce_riduzione WHERE voce_id=?1",
                        params![v.id, nuova],
                    )?;
                    self.conn.execute(
                        "INSERT INTO voce_eccezione(voce_id,unita_id,pr,co,us,altro) SELECT ?2,unita_id,pr,co,us,altro FROM voce_eccezione WHERE voce_id=?1",
                        params![v.id, nuova],
                    )?;
                } else {
                    // altro condominio: le tabelle abbinate per codice
                    self.conn.execute(
                        "INSERT INTO voce_tabella(voce_id,tabella_id,quota_ppm)
                         SELECT ?2,n.id,vt.quota_ppm FROM voce_tabella vt JOIN tabella_millesimale o ON o.id=vt.tabella_id
                         JOIN tabella_millesimale n ON n.codice=o.codice AND n.condominio_id=?3 WHERE vt.voce_id=?1",
                        params![v.id, nuova, cond_a],
                    )?;
                }
            }
            da_fare = resto;
        }
        Ok(copiate)
    }

    /// «Copia da»: porta nell'esercizio `a` le voci scelte di un altro condominio/esercizio (conti, attribuzioni, tabelle
    /// abbinate per codice). Restituisce il numero di voci create; quelle con lo stesso codice non si duplicano.
    pub fn copia_conti_da(&self, da: i64, a: i64, voci: &[i64]) -> Result<usize> {
        self.esercizio_modificabile(a)?;
        if da == a {
            bail!("Scegli un esercizio diverso da quello di destinazione");
        }
        self.atomico(|db| db.copia_piano_conti(da, a, Some(voci), false))
    }
}

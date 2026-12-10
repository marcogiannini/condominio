//! Risorse e fondi (manuale: «Risorse», «Cosa sono i fondi», «Accantonare degli importi su un fondo»).
//!
//! Le **risorse** sono i contenitori di denaro del condominio (conti correnti, cassa). I **fondi** sono sottoinsiemi di una
//! risorsa: ogni risorsa ha implicitamente un «fondo ordinario» (il resto) e, se serve, fondi aggiuntivi per accantonare
//! somme per spese future. Accantonamento = ordinario → fondo (è una spesa dell'esercizio se collegato a una voce);
//! utilizzo = spesa pagata col fondo; smobilizzo = il fondo torna all'ordinario.

use crate::db::Db;
use crate::util::*;
use anyhow::{bail, Result};
use rusqlite::params;

#[derive(Clone, Debug, Default)]
pub struct Risorsa {
    pub id: i64,
    pub condominio_id: i64,
    pub nome: String,
    pub iban: String,
    /// «banca» o «cassa»
    pub tipo: String,
    pub saldo_iniziale: Cents,
    pub limite: Cents,
    pub predefinita: bool,
    pub codice_sia: String,
    /// Risorsa su cui si depositano gli incassi rateali raccolti in questa (di solito la cassa → la banca).
    pub deposito_id: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Fondo {
    pub id: i64,
    pub condominio_id: i64,
    pub conto_corrente_id: Option<i64>,
    pub nome: String,
    pub saldo_iniziale: Cents,
}

#[derive(Clone, Debug)]
pub struct OperazioneFondo {
    pub id: i64,
    pub fondo_id: i64,
    pub fondo: String,
    pub esercizio_id: Option<i64>,
    pub data: String,
    pub tipo: String,
    pub importo: Cents,
    pub descrizione: String,
    pub voce_id: Option<i64>,
}

pub const TIPI_OPERAZIONE_FONDO: [(&str, &str); 3] =
    [("accantonamento", "Accantonamento"), ("utilizzo", "Utilizzo (spesa dal fondo)"), ("smobilizzo", "Smobilizzo (torna all'ordinario)")];

#[derive(Clone, Debug)]
pub struct RigaEstratto {
    pub data: String,
    pub descrizione: String,
    pub importo: Cents,
    pub saldo: Cents,
}

impl Db {
    // -------------------------------------------------------------- risorse
    pub fn elenco_risorse(&self, cond: i64) -> Result<Vec<Risorsa>> {
        let mut st = self.conn.prepare(
            "SELECT id,condominio_id,nome,iban,tipo_risorsa,saldo_iniziale_cents,limite_cents,predefinita,codice_sia,deposito_id
             FROM conto_corrente WHERE condominio_id=?1 ORDER BY id",
        )?;
        let v = st
            .query_map([cond], |r| {
                Ok(Risorsa {
                    id: r.get(0)?,
                    condominio_id: r.get(1)?,
                    nome: r.get(2)?,
                    iban: r.get(3)?,
                    tipo: r.get(4)?,
                    saldo_iniziale: r.get(5)?,
                    limite: r.get(6)?,
                    predefinita: r.get::<_, i64>(7)? != 0,
                    codice_sia: r.get(8)?,
                    deposito_id: r.get(9)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn salva_risorsa(&self, r: &Risorsa) -> Result<i64> {
        if r.nome.trim().is_empty() {
            bail!("Il nome della risorsa è obbligatorio");
        }
        if !["banca", "cassa"].contains(&r.tipo.as_str()) {
            bail!("Tipo di risorsa non valido");
        }
        if r.deposito_id == Some(r.id) && r.id != 0 {
            bail!("Il deposito finale deve essere una risorsa diversa");
        }
        self.atomico(|db| {
            let id = if r.id == 0 {
                db.conn.execute(
                    "INSERT INTO conto_corrente(condominio_id,nome,iban,tipo_risorsa,saldo_iniziale_cents,limite_cents,predefinita,codice_sia,deposito_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![r.condominio_id, r.nome.trim(), r.iban.trim(), r.tipo, r.saldo_iniziale, r.limite, r.predefinita as i64, r.codice_sia, r.deposito_id],
                )?;
                db.conn.last_insert_rowid()
            } else {
                db.conn.execute(
                    "UPDATE conto_corrente SET nome=?2,iban=?3,tipo_risorsa=?4,saldo_iniziale_cents=?5,limite_cents=?6,predefinita=?7,codice_sia=?8,deposito_id=?9 WHERE id=?1",
                    params![r.id, r.nome.trim(), r.iban.trim(), r.tipo, r.saldo_iniziale, r.limite, r.predefinita as i64, r.codice_sia, r.deposito_id],
                )?;
                r.id
            };
            if r.predefinita {
                db.conn.execute("UPDATE conto_corrente SET predefinita=0 WHERE condominio_id=?1 AND id<>?2", params![r.condominio_id, id])?;
            }
            Ok(id)
        })
    }

    /// Saldo della risorsa alla data indicata (ISO), saldo di partenza compreso.
    pub fn saldo_risorsa_al(&self, risorsa: i64, data: &str) -> Result<Cents> {
        let (ini, mov): (Cents, Cents) = self.conn.query_row(
            "SELECT c.saldo_iniziale_cents,COALESCE((SELECT SUM(importo_cents) FROM movimento_gestione WHERE conto_corrente_id=c.id AND data<=?2),0)
             FROM conto_corrente c WHERE c.id=?1",
            params![risorsa, data],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(ini + mov)
    }

    /// «Riallinea saldo»: dato il saldo noto a una data, ricalcola il saldo di partenza della risorsa.
    pub fn riallinea_saldo(&self, risorsa: i64, data: &str, saldo_noto: Cents) -> Result<Cents> {
        let Some(d) = data_iso(data) else {
            bail!("Data non valida (usa GG/MM/AAAA)");
        };
        let attuale = self.saldo_risorsa_al(risorsa, &d)?;
        let differenza = saldo_noto - attuale;
        self.conn.execute("UPDATE conto_corrente SET saldo_iniziale_cents=saldo_iniziale_cents+?2 WHERE id=?1", params![risorsa, differenza])?;
        Ok(differenza)
    }

    /// Avviso di sconfinamento: la risorsa è scesa sotto il limite consentito (saldo < −limite).
    pub fn sconfinamenti(&self, cond: i64) -> Result<Vec<(String, Cents)>> {
        let mut out = vec![];
        for r in self.elenco_risorse(cond)? {
            let saldo = self.saldo_conto_corrente(r.id)?;
            if saldo < -r.limite {
                out.push((r.nome, saldo));
            }
        }
        Ok(out)
    }

    /// Estratto conto della risorsa con saldo progressivo.
    pub fn estratto_conto_risorsa(&self, risorsa: i64, dal: Option<&str>, al: Option<&str>) -> Result<Vec<RigaEstratto>> {
        let ini: Cents = self.conn.query_row("SELECT saldo_iniziale_cents FROM conto_corrente WHERE id=?1", [risorsa], |r| r.get(0))?;
        let mut st = self.conn.prepare(
            "SELECT data,descrizione,importo_cents FROM movimento_gestione WHERE conto_corrente_id=?1 ORDER BY data,id",
        )?;
        let tutti: Vec<(String, String, Cents)> = st.query_map([risorsa], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        let mut saldo = ini;
        let mut out = vec![];
        for (d, desc, imp) in tutti {
            if dal.map(|x| d.as_str() < x).unwrap_or(false) {
                saldo += imp;
                continue;
            }
            if al.map(|x| d.as_str() > x).unwrap_or(false) {
                continue;
            }
            if out.is_empty() && dal.is_some() {
                out.push(RigaEstratto { data: d.clone(), descrizione: "Saldo iniziale".into(), importo: 0, saldo });
            }
            saldo += imp;
            out.push(RigaEstratto { data: d, descrizione: desc, importo: imp, saldo });
        }
        if out.is_empty() {
            out.push(RigaEstratto { data: dal.unwrap_or("").to_string(), descrizione: "Saldo iniziale".into(), importo: 0, saldo });
        }
        Ok(out)
    }

    pub fn html_estratto_conto_risorsa(&self, risorsa: i64, dal: Option<&str>, al: Option<&str>) -> Result<String> {
        let (cond, nome): (i64, String) = self.conn.query_row("SELECT condominio_id,nome FROM conto_corrente WHERE id=?1", [risorsa], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut h = String::from("<table><tr><th>Data</th><th>Descrizione</th><th class=\"n\">Importo</th><th class=\"n\">Saldo</th></tr>");
        for r in self.estratto_conto_risorsa(risorsa, dal, al)? {
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                data_it(&r.data),
                crate::stampe::esc(&r.descrizione),
                if r.importo == 0 { String::new() } else { crate::stampe::esc(&format_eur(r.importo)) },
                crate::stampe::esc(&format_eur(r.saldo))
            ));
        }
        h.push_str("</table>");
        self.pagina_html(cond, &format!("Estratto conto risorsa – {}", nome), &h)
    }

    // ---------------------------------------------------------------- fondi
    pub fn salva_fondo(&self, f: &Fondo) -> Result<i64> {
        if f.nome.trim().is_empty() {
            bail!("Il nome del fondo è obbligatorio");
        }
        if f.id == 0 {
            self.conn
                .execute(
                    "INSERT INTO fondo(condominio_id,conto_corrente_id,nome,saldo_iniziale_cents) VALUES(?1,?2,?3,?4)",
                    params![f.condominio_id, f.conto_corrente_id, f.nome.trim(), f.saldo_iniziale],
                )
                .map_err(|_| anyhow::anyhow!("Esiste già un fondo con questo nome"))?;
            Ok(self.conn.last_insert_rowid())
        } else {
            self.conn.execute(
                "UPDATE fondo SET conto_corrente_id=?2,nome=?3,saldo_iniziale_cents=?4 WHERE id=?1",
                params![f.id, f.conto_corrente_id, f.nome.trim(), f.saldo_iniziale],
            )?;
            Ok(f.id)
        }
    }

    pub fn elimina_fondo(&self, id: i64) -> Result<()> {
        let n: i64 = self.conn.query_row("SELECT COUNT(*) FROM operazione_fondo WHERE fondo_id=?1", [id], |r| r.get(0))?;
        if n > 0 {
            bail!("Il fondo ha delle operazioni registrate: eliminale prima");
        }
        self.conn.execute("DELETE FROM fondo WHERE id=?1", [id])?;
        Ok(())
    }

    /// Fondi del condominio con la relativa disponibilità (saldo iniziale + accantonamenti − utilizzi − smobilizzi).
    pub fn elenco_fondi(&self, cond: i64) -> Result<Vec<(Fondo, Cents)>> {
        let mut st = self.conn.prepare("SELECT id,condominio_id,conto_corrente_id,nome,saldo_iniziale_cents FROM fondo WHERE condominio_id=?1 ORDER BY nome")?;
        let fondi: Vec<Fondo> = st
            .query_map([cond], |r| Ok(Fondo { id: r.get(0)?, condominio_id: r.get(1)?, conto_corrente_id: r.get(2)?, nome: r.get(3)?, saldo_iniziale: r.get(4)? }))?
            .collect::<Result<_, _>>()?;
        let mut out = vec![];
        for f in fondi {
            let d = self.disponibilita_fondo(f.id)?;
            out.push((f, d));
        }
        Ok(out)
    }

    pub fn disponibilita_fondo(&self, fondo: i64) -> Result<Cents> {
        Ok(self.conn.query_row(
            "SELECT f.saldo_iniziale_cents + COALESCE((SELECT SUM(CASE o.tipo WHEN 'accantonamento' THEN o.importo_cents ELSE -o.importo_cents END)
                                                        FROM operazione_fondo o WHERE o.fondo_id=f.id),0)
             FROM fondo f WHERE f.id=?1",
            [fondo],
            |r| r.get(0),
        )?)
    }

    /// Disponibilità del «fondo ordinario» di una risorsa: saldo della risorsa meno i fondi aggiuntivi.
    pub fn disponibilita_ordinaria(&self, risorsa: i64) -> Result<Cents> {
        let tot = self.saldo_conto_corrente(risorsa)?;
        let fondi: Cents = self
            .elenco_fondi(self.conn.query_row("SELECT condominio_id FROM conto_corrente WHERE id=?1", [risorsa], |r| r.get(0))?)?
            .iter()
            .filter(|(f, _)| f.conto_corrente_id == Some(risorsa))
            .map(|x| x.1)
            .sum();
        Ok(tot - fondi)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn registra_operazione_fondo(&self, cond: i64, esercizio: Option<i64>, fondo: i64, data: &str, tipo: &str, importo: Cents, descrizione: &str, voce: Option<i64>) -> Result<i64> {
        if !TIPI_OPERAZIONE_FONDO.iter().any(|t| t.0 == tipo) {
            bail!("Tipo di operazione non valido");
        }
        let Some(d) = data_iso(data) else {
            bail!("Data non valida (usa GG/MM/AAAA)");
        };
        if importo <= 0 {
            bail!("L'importo deve essere positivo");
        }
        if let Some(es) = esercizio {
            self.esercizio_modificabile(es)?;
        }
        if tipo != "accantonamento" && self.disponibilita_fondo(fondo)? < importo {
            bail!("Il fondo non ha una disponibilità sufficiente ({})", format_eur(self.disponibilita_fondo(fondo)?));
        }
        if voce.is_some() && tipo != "accantonamento" {
            bail!("Solo l'accantonamento si imputa a una voce di spesa");
        }
        self.conn.execute(
            "INSERT INTO operazione_fondo(condominio_id,esercizio_id,fondo_id,data,tipo,importo_cents,descrizione,voce_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![cond, esercizio, fondo, d, tipo, importo, descrizione, voce],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn elenco_operazioni_fondo(&self, cond: i64, esercizio: Option<i64>) -> Result<Vec<OperazioneFondo>> {
        let mut st = self.conn.prepare(
            "SELECT o.id,o.fondo_id,f.nome,o.esercizio_id,o.data,o.tipo,o.importo_cents,o.descrizione,o.voce_id
             FROM operazione_fondo o JOIN fondo f ON f.id=o.fondo_id
             WHERE o.condominio_id=?1 AND (?2 IS NULL OR o.esercizio_id=?2) ORDER BY o.data DESC,o.id DESC",
        )?;
        let v = st
            .query_map(params![cond, esercizio], |r| {
                Ok(OperazioneFondo {
                    id: r.get(0)?,
                    fondo_id: r.get(1)?,
                    fondo: r.get(2)?,
                    esercizio_id: r.get(3)?,
                    data: r.get(4)?,
                    tipo: r.get(5)?,
                    importo: r.get(6)?,
                    descrizione: r.get(7)?,
                    voce_id: r.get(8)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn elimina_operazione_fondo(&self, id: i64) -> Result<()> {
        let (fondo, tipo, imp, es): (i64, String, Cents, Option<i64>) =
            self.conn.query_row("SELECT fondo_id,tipo,importo_cents,esercizio_id FROM operazione_fondo WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        if let Some(es) = es {
            self.esercizio_modificabile(es)?;
        }
        if tipo == "accantonamento" && self.disponibilita_fondo(fondo)? < imp {
            bail!("Il fondo è già stato utilizzato: elimina prima gli utilizzi collegati");
        }
        self.conn.execute("DELETE FROM operazione_fondo WHERE id=?1", [id])?;
        Ok(())
    }
}

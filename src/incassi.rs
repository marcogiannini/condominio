//! Incassi & Smart Wallet (Salvadanaio): allocazione dalla rata più vecchia o manuale,
//! compensazione dei crediti pregressi su decisione dell'amministratore, storno "self-healing".
//!
//! Self-healing: nessun contatore "pagato" è memorizzato. Lo stato di ogni rata è sempre derivato
//! dalle allocazioni degli incassi VALIDI, quindi uno storno non può mai lasciare dati sfalsati.

use crate::db::Db;
use crate::util::*;
use anyhow::{bail, Result};
use rusqlite::params;

#[derive(Clone, Debug)]
pub struct RataAperta {
    pub rata_id: i64,
    pub piano_id: i64,
    pub piano_tipo: String,
    pub piano: String,
    pub unita_id: i64,
    pub numero: i64,
    pub scadenza: String,
    pub importo: Cents,
    pub pagato: Cents,
}

impl RataAperta {
    pub fn residuo(&self) -> Cents {
        self.importo - self.pagato
    }
}

/// Ordine con cui l'incasso viene imputato alle rate quando la distribuzione è automatica.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ordine {
    /// Dalla rata più vecchia, qualunque sia il piano.
    #[default]
    Scadenza,
    /// Prima le rate dei piani ordinari, poi le altre; a parità, dalla più vecchia.
    OrdinarieAnzitutto,
    /// Prima le rate dei piani straordinari e integrativi, poi le ordinarie.
    StraordinarieAnzitutto,
    /// L'importo si divide tra tutte le rate aperte (e quindi tra le unità) in proporzione a quanto resta da pagare.
    Proporzionale,
}

impl Ordine {
    pub const TUTTI: [(Ordine, &'static str); 4] = [
        (Ordine::Scadenza, "Dalla rata più vecchia"),
        (Ordine::OrdinarieAnzitutto, "Prima le ordinarie"),
        (Ordine::StraordinarieAnzitutto, "Prima le straordinarie"),
        (Ordine::Proporzionale, "In proporzione tra rate e unità"),
    ];
}

/// Spese e interessi di mora dovuti da imputare prima del capitale (art. 1194 c.c.).
#[derive(Clone, Debug, Default)]
pub struct Imputazione {
    /// (addebito, descrizione, importo)
    pub spese: Vec<(i64, String, Cents)>,
    /// (rata, descrizione, importo)
    pub interessi: Vec<(i64, String, Cents)>,
    pub capitale: Vec<(RataAperta, Cents)>,
    /// Quanto avanza dopo aver coperto tutto: va nel Salvadanaio.
    pub resto: Cents,
}

impl Imputazione {
    pub fn totale_accessori(&self) -> Cents {
        self.spese.iter().map(|x| x.2).sum::<Cents>() + self.interessi.iter().map(|x| x.2).sum::<Cents>()
    }
}

#[derive(Clone, Debug, Default)]
pub struct NuovoIncasso {
    pub condominio_id: i64,
    pub persona_id: i64,
    pub conto_corrente_id: Option<i64>,
    pub data: String, // ISO
    pub importo: Cents,
    /// Quanto credito del Salvadanaio compensare in questo incasso (decide l'amministratore).
    pub usa_salvadanaio: Cents,
    /// Distribuzione manuale (rata, importo). Se None: dalla rata più vecchia.
    pub distribuzione: Option<Vec<(i64, Cents)>>,
    pub metodo: String,
    pub note: String,
    /// Se indicata, la distribuzione automatica considera solo le rate di quell'unità.
    pub unita_id: Option<i64>,
    /// Se indicato, la distribuzione automatica considera solo le rate di quel piano.
    pub piano_id: Option<i64>,
    pub ordine: Ordine,
    /// Imputa prima le spese e gli interessi di mora dovuti, poi il capitale (art. 1194 c.c.).
    pub imputa_accessori: bool,
    /// Data di competenza della rata pagata (di solito la scadenza); se `None` si usa la scadenza della prima rata imputata.
    pub data_competenza: Option<String>,
    /// Riferimento del pagamento (n. assegno, CRO del bonifico, n. bollettino…).
    pub rif_pagamento: String,
    /// Riferimento del documento rilasciato al condòmino.
    pub rif_documento: String,
    /// Avviso di pagamento numerato a cui si riferisce il versamento.
    pub avviso_id: Option<i64>,
}

/// Avviso di pagamento numerato (bollettino/avviso stampato per una rata).
#[derive(Clone, Debug)]
pub struct Avviso {
    pub id: i64,
    pub numero: i64,
    pub persona_id: i64,
    pub persona: String,
    pub piano_id: i64,
    pub piano: String,
    pub numero_rata: i64,
    pub scadenza: String,
    pub importo: Cents,
    pub causale: String,
    pub emesso_il: String,
    pub stato: String,
    pub incasso_id: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct IncassoRiga {
    pub id: i64,
    pub data: String,
    pub persona: String,
    pub importo: Cents,
    pub da_salvadanaio: Cents,
    pub eccedenza: Cents,
    pub allocato: Cents,
    /// Quota imputata a spese e interessi di mora.
    pub accessori: Cents,
    pub metodo: String,
    pub stato: String,
}

#[derive(Clone, Debug)]
pub struct MovEstratto {
    pub data: String,
    pub descrizione: String,
    pub dare: Cents,
    pub avere: Cents,
    pub saldo: Cents,
}

#[derive(Clone, Debug, Default)]
pub struct SituazionePersona {
    pub dovuto: Cents,
    pub versato: Cents,
    pub residuo: Cents,
    pub salvadanaio: Cents,
}

impl Db {
    pub fn rate_aperte(&self, cond: i64, persona: i64) -> Result<Vec<RataAperta>> {
        self.rate_aperte_con(cond, persona, None, None, Ordine::Scadenza)
    }

    /// Rate aperte di un condòmino, con filtri per unità e piano e nell'ordine di imputazione richiesto.
    pub fn rate_aperte_con(&self, cond: i64, persona: i64, unita: Option<i64>, piano: Option<i64>, ordine: Ordine) -> Result<Vec<RataAperta>> {
        let mut st = self.conn.prepare(
            "SELECT r.id,p.id,p.tipo,p.nome,r.unita_id,r.numero,r.scadenza,r.importo_cents,
                    COALESCE((SELECT SUM(a.importo_cents) FROM allocazione a JOIN incasso i ON i.id=a.incasso_id
                              WHERE a.rata_id=r.id AND i.stato='valido'),0)
             FROM rata r JOIN piano_rate p ON p.id=r.piano_id JOIN esercizio e ON e.id=p.esercizio_id
             WHERE r.persona_id=?1 AND e.condominio_id=?2 AND p.stato='attivo' AND (?3 IS NULL OR r.unita_id=?3) AND (?4 IS NULL OR p.id=?4)
             ORDER BY r.scadenza,r.numero,r.id",
        )?;
        let mut v: Vec<RataAperta> = st
            .query_map(params![persona, cond, unita, piano], |r| {
                Ok(RataAperta {
                    rata_id: r.get(0)?,
                    piano_id: r.get(1)?,
                    piano_tipo: r.get(2)?,
                    piano: r.get(3)?,
                    unita_id: r.get(4)?,
                    numero: r.get(5)?,
                    scadenza: r.get(6)?,
                    importo: r.get(7)?,
                    pagato: r.get(8)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        v.retain(|r| r.residuo() > 0);
        match ordine {
            Ordine::Scadenza | Ordine::Proporzionale => {}
            Ordine::OrdinarieAnzitutto => v.sort_by_key(|r| (r.piano_tipo != "ordinario", r.scadenza.clone(), r.numero, r.rata_id)),
            Ordine::StraordinarieAnzitutto => v.sort_by_key(|r| (r.piano_tipo == "ordinario", r.scadenza.clone(), r.numero, r.rata_id)),
        }
        Ok(v)
    }

    // ----------------------------------------------------------- spese e interessi di mora
    /// Registra una spesa a carico del condòmino (es. spese di sollecito).
    pub fn registra_addebito(&self, cond: i64, persona: i64, data: &str, descrizione: &str, importo: Cents) -> Result<i64> {
        if importo <= 0 {
            bail!("L'importo dell'addebito deve essere positivo");
        }
        if parse_data(data).is_none() {
            bail!("Data non valida");
        }
        if descrizione.trim().is_empty() {
            bail!("Indica la descrizione dell'addebito");
        }
        self.conn.execute(
            "INSERT INTO addebito(condominio_id,persona_id,data,descrizione,importo_cents) VALUES(?1,?2,?3,?4,?5)",
            params![cond, persona, data, descrizione.trim(), importo],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn elimina_addebito(&self, id: i64) -> Result<()> {
        let pagato: Cents = self.conn.query_row(
            "SELECT COALESCE(SUM(x.importo_cents),0) FROM incasso_accessorio x JOIN incasso i ON i.id=x.incasso_id WHERE x.addebito_id=?1 AND i.stato='valido'",
            [id],
            |r| r.get(0),
        )?;
        if pagato > 0 {
            bail!("L'addebito risulta già pagato (in parte): storna prima l'incasso");
        }
        self.conn.execute("DELETE FROM incasso_accessorio WHERE addebito_id=?1", [id])?;
        self.conn.execute("DELETE FROM addebito WHERE id=?1", [id])?;
        Ok(())
    }

    /// Addebiti non ancora pagati per intero: (id, data, descrizione, residuo).
    pub fn spese_dovute(&self, cond: i64, persona: i64) -> Result<Vec<(i64, String, String, Cents)>> {
        let mut st = self.conn.prepare(
            "SELECT a.id,a.data,a.descrizione,a.importo_cents - COALESCE((SELECT SUM(x.importo_cents) FROM incasso_accessorio x JOIN incasso i ON i.id=x.incasso_id
                                                                         WHERE x.addebito_id=a.id AND i.stato='valido'),0)
             FROM addebito a WHERE a.condominio_id=?1 AND a.persona_id=?2 ORDER BY a.data,a.id",
        )?;
        let v: Vec<(i64, String, String, Cents)> = st.query_map(params![cond, persona], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        Ok(v.into_iter().filter(|x| x.3 > 0).collect())
    }

    /// Interessi di mora maturati al giorno `al` e non ancora pagati, rata per rata: (rata, descrizione, importo).
    /// Contano anche le rate già versate in ritardo, se gli interessi non sono stati pagati.
    pub fn interessi_dovuti(&self, cond: i64, persona: i64, al: chrono::NaiveDate) -> Result<Vec<(i64, String, Cents)>> {
        let mut st = self.conn.prepare(
            "SELECT r.id,p.nome,r.numero,r.scadenza FROM rata r JOIN piano_rate p ON p.id=r.piano_id JOIN esercizio e ON e.id=p.esercizio_id
             WHERE r.persona_id=?1 AND e.condominio_id=?2 AND p.stato='attivo' AND r.scadenza<?3 ORDER BY r.scadenza,r.numero,r.id",
        )?;
        let rate: Vec<(i64, String, i64, String)> = st
            .query_map(params![persona, cond, al.format("%Y-%m-%d").to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        drop(st);
        let mut out = vec![];
        for (id, piano, numero, scad) in rate {
            let maturati = self.interessi_rata(id, al)?;
            let pagati = self.interessi_pagati_rata(id)?;
            if maturati - pagati > 0 {
                out.push((id, format!("{} rata {} del {}", piano, numero, data_it(&scad)), maturati - pagati));
            }
        }
        Ok(out)
    }

    /// Interessi di mora già pagati su una rata (incassi validi).
    pub fn interessi_pagati_rata(&self, rata: i64) -> Result<Cents> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(x.importo_cents),0) FROM incasso_accessorio x JOIN incasso i ON i.id=x.incasso_id
             WHERE x.rata_id=?1 AND x.tipo='interessi' AND i.stato='valido'",
            [rata],
            |r| r.get(0),
        )?)
    }

    pub fn saldo_salvadanaio(&self, cond: i64, persona: i64) -> Result<Cents> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(importo_cents),0) FROM wallet_mov WHERE condominio_id=?1 AND persona_id=?2",
            params![cond, persona],
            |r| r.get(0),
        )?)
    }

    pub fn movimenti_salvadanaio(&self, cond: i64, persona: i64) -> Result<Vec<(String, String, Cents)>> {
        let mut st = self.conn.prepare(
            "SELECT data,causale,importo_cents FROM wallet_mov WHERE condominio_id=?1 AND persona_id=?2 ORDER BY data,id",
        )?;
        let v = st.query_map(params![cond, persona], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Anteprima dell'allocazione automatica (dalla rata più vecchia): (rata, importo).
    pub fn anteprima_allocazione(&self, cond: i64, persona: i64, disponibile: Cents) -> Result<(Vec<(RataAperta, Cents)>, Cents)> {
        let mut resto = disponibile;
        let mut out = vec![];
        for r in self.rate_aperte(cond, persona)? {
            if resto <= 0 {
                break;
            }
            let a = resto.min(r.residuo());
            out.push((r, a));
            resto -= a;
        }
        Ok((out, resto))
    }

    /// Come verrebbe imputato `disponibile`: prima le spese, poi gli interessi di mora (se `imputa_accessori`),
    /// poi il capitale con i criteri scelti (unità, piano, ordine).
    pub fn anteprima_imputazione(&self, n: &NuovoIncasso, disponibile: Cents) -> Result<Imputazione> {
        let mut resto = disponibile;
        let mut imp = Imputazione::default();
        if n.imputa_accessori {
            for (id, _data, descr, dovuto) in self.spese_dovute(n.condominio_id, n.persona_id)? {
                if resto <= 0 {
                    break;
                }
                let x = resto.min(dovuto);
                imp.spese.push((id, descr, x));
                resto -= x;
            }
            if let Some(al) = parse_data(&n.data) {
                for (rata, descr, dovuto) in self.interessi_dovuti(n.condominio_id, n.persona_id, al)? {
                    if resto <= 0 {
                        break;
                    }
                    let x = resto.min(dovuto);
                    imp.interessi.push((rata, descr, x));
                    resto -= x;
                }
            }
        }
        let aperte = self.rate_aperte_con(n.condominio_id, n.persona_id, n.unita_id, n.piano_id, n.ordine)?;
        if n.ordine == Ordine::Proporzionale {
            let (parti, avanzo) = ripartisci_proporzionale(resto, &aperte.iter().map(|r| r.residuo()).collect::<Vec<_>>());
            for (r, a) in aperte.into_iter().zip(parti) {
                if a > 0 {
                    imp.capitale.push((r, a));
                }
            }
            imp.resto = avanzo;
            return Ok(imp);
        }
        for r in aperte {
            if resto <= 0 {
                break;
            }
            let a = resto.min(r.residuo());
            imp.capitale.push((r, a));
            resto -= a;
        }
        imp.resto = resto;
        Ok(imp)
    }

    pub fn registra_incasso(&self, n: &NuovoIncasso) -> Result<i64> {
        if n.importo < 0 || n.usa_salvadanaio < 0 {
            bail!("Gli importi non possono essere negativi");
        }
        if n.importo == 0 && n.usa_salvadanaio == 0 {
            bail!("Inserisci un importo da incassare o un credito del Salvadanaio da compensare");
        }
        if parse_data(&n.data).is_none() {
            bail!("Data non valida");
        }
        if n.importo > 0 && n.conto_corrente_id.is_none() {
            bail!("Seleziona il conto corrente su cui è entrato l'incasso");
        }
        let saldo_w = self.saldo_salvadanaio(n.condominio_id, n.persona_id)?;
        if n.usa_salvadanaio > saldo_w {
            bail!("Il Salvadanaio contiene solo {}", format_eur(saldo_w));
        }
        let disponibile = n.importo + n.usa_salvadanaio;

        self.atomico(|db| {
            // 1) spese e interessi di mora, poi distribuzione sul capitale
            let imp = db.anteprima_imputazione(n, disponibile)?;
            let accessori = imp.totale_accessori();
            let alloc: Vec<(i64, Cents)> = match &n.distribuzione {
                Some(man) => {
                    let aperte = db.rate_aperte(n.condominio_id, n.persona_id)?;
                    let mut tot = 0;
                    for (rid, x) in man {
                        if *x <= 0 {
                            continue;
                        }
                        let Some(r) = aperte.iter().find(|r| r.rata_id == *rid) else {
                            bail!("La rata {} non è aperta per questa persona", rid);
                        };
                        if *x > r.residuo() {
                            bail!("Importo eccessivo per la rata del {}: residuo {}", data_it(&r.scadenza), format_eur(r.residuo()));
                        }
                        tot += x;
                    }
                    if tot > disponibile - accessori {
                        bail!("Hai distribuito {} ma restano {} dopo spese e interessi ({})", format_eur(tot), format_eur(disponibile - accessori), format_eur(accessori));
                    }
                    man.iter().filter(|x| x.1 > 0).cloned().collect()
                }
                None => imp.capitale.iter().map(|(r, a)| (r.rata_id, *a)).collect(),
            };
            let allocato: Cents = alloc.iter().map(|x| x.1).sum();
            let eccedenza = disponibile - accessori - allocato;
            if eccedenza > n.importo {
                bail!(
                    "Il credito del Salvadanaio compensato ({}) supera quanto serve a coprire le rate",
                    format_eur(n.usa_salvadanaio)
                );
            }

            // data di competenza: quella indicata, altrimenti la scadenza della prima rata imputata
            let competenza: Option<String> = match n.data_competenza.as_deref().filter(|d| !d.trim().is_empty()) {
                Some(d) => {
                    if parse_data(d).is_none() {
                        bail!("Data di competenza non valida");
                    }
                    Some(d.to_string())
                }
                None => match alloc.first() {
                    Some((rid, _)) => db.conn.query_row("SELECT scadenza FROM rata WHERE id=?1", [rid], |r| r.get(0)).ok(),
                    None => None,
                },
            };
            // 2) registro incasso
            db.conn.execute(
                "INSERT INTO incasso(condominio_id,persona_id,conto_corrente_id,data,importo_cents,da_salvadanaio_cents,eccedenza_cents,metodo,note,unita_id,data_competenza,rif_pagamento,rif_documento,avviso_id)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![n.condominio_id, n.persona_id, n.conto_corrente_id, n.data, n.importo, n.usa_salvadanaio, eccedenza, n.metodo, n.note, n.unita_id, competenza, n.rif_pagamento.trim(), n.rif_documento.trim(), n.avviso_id],
            )?;
            let inc = db.conn.last_insert_rowid();
            if let Some(av) = n.avviso_id {
                db.conn.execute("UPDATE avviso SET stato='incassato', incasso_id=?2 WHERE id=?1", params![av, inc])?;
            }
            for (rid, x) in &alloc {
                db.conn.execute("INSERT INTO allocazione(incasso_id,rata_id,importo_cents) VALUES(?1,?2,?3)", params![inc, rid, x])?;
            }
            for (id, _, x) in &imp.spese {
                db.conn.execute("INSERT INTO incasso_accessorio(incasso_id,tipo,addebito_id,importo_cents) VALUES(?1,'spese',?2,?3)", params![inc, id, x])?;
            }
            for (rata, _, x) in &imp.interessi {
                db.conn.execute("INSERT INTO incasso_accessorio(incasso_id,tipo,rata_id,importo_cents) VALUES(?1,'interessi',?2,?3)", params![inc, rata, x])?;
            }
            // 3) Salvadanaio
            if n.usa_salvadanaio > 0 {
                db.conn.execute(
                    "INSERT INTO wallet_mov(condominio_id,persona_id,data,importo_cents,causale,incasso_id) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![n.condominio_id, n.persona_id, n.data, -n.usa_salvadanaio, "Compensazione su rate", inc],
                )?;
            }
            if eccedenza > 0 {
                db.conn.execute(
                    "INSERT INTO wallet_mov(condominio_id,persona_id,data,importo_cents,causale,incasso_id) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![n.condominio_id, n.persona_id, n.data, eccedenza, "Eccedenza incasso (credito)", inc],
                )?;
            }
            // 4) movimento di cassa (solo il versato: la compensazione col Salvadanaio non muove la banca)
            if n.importo > 0 {
                let pers: String =
                    db.conn.query_row("SELECT cognome||' '||nome FROM persona WHERE id=?1", [n.persona_id], |r| r.get(0))?;
                let mov = db.registra_movimento(
                    n.condominio_id,
                    n.conto_corrente_id.unwrap(),
                    &n.data,
                    &format!("Incasso {} – {}", n.metodo, pers.trim()),
                    n.importo,
                    "incasso",
                    Some(inc),
                )?;
                db.conn.execute("UPDATE incasso SET movimento_id=?2 WHERE id=?1", params![inc, mov])?;
            }
            Ok(inc)
        })
    }

    /// Registra più versamenti in un'unica operazione: o vengono registrati tutti o nessuno.
    /// Un errore indica il numero della riga che l'ha causato.
    pub fn registra_incassi_multipli(&self, incassi: &[NuovoIncasso]) -> Result<Vec<i64>> {
        if incassi.is_empty() {
            bail!("Nessun versamento da registrare");
        }
        self.atomico(|db| {
            let mut ids = vec![];
            for (i, n) in incassi.iter().enumerate() {
                match db.registra_incasso(n) {
                    Ok(id) => ids.push(id),
                    Err(e) => bail!("Riga {}: {}", i + 1, e),
                }
            }
            Ok(ids)
        })
    }

    /// Storna un incasso: rate e Salvadanaio tornano come prima, il conto corrente riceve il movimento inverso.
    pub fn storna_incasso(&self, incasso: i64, data: &str) -> Result<()> {
        self.atomico(|db| {
            let (cond, pers, stato, usa, ecc, reg): (i64, i64, String, Cents, Cents, Option<i64>) = db.conn.query_row(
                "SELECT condominio_id,persona_id,stato,da_salvadanaio_cents,eccedenza_cents,movimento_id FROM incasso WHERE id=?1",
                [incasso],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )?;
            if stato != "valido" {
                bail!("Incasso già stornato");
            }
            let saldo = db.saldo_salvadanaio(cond, pers)?;
            if saldo + usa - ecc < 0 {
                bail!("Il credito generato da questo incasso è già stato utilizzato: storna prima gli incassi successivi");
            }
            if usa > 0 {
                db.conn.execute(
                    "INSERT INTO wallet_mov(condominio_id,persona_id,data,importo_cents,causale,incasso_id) VALUES(?1,?2,?3,?4,'Storno: credito restituito',?5)",
                    params![cond, pers, data, usa, incasso],
                )?;
            }
            if ecc > 0 {
                db.conn.execute(
                    "INSERT INTO wallet_mov(condominio_id,persona_id,data,importo_cents,causale,incasso_id) VALUES(?1,?2,?3,?4,'Storno: eccedenza rimossa',?5)",
                    params![cond, pers, data, -ecc, incasso],
                )?;
            }
            let storno_mov = match reg {
                Some(m) => Some(db.storna_movimento(m, data, "storno incasso")?),
                None => None,
            };
            db.conn.execute(
                "UPDATE incasso SET stato='stornato',data_storno=?2,storno_movimento_id=?3 WHERE id=?1",
                params![incasso, data, storno_mov],
            )?;
            // l'avviso torna da incassare
            db.conn.execute("UPDATE avviso SET stato='emesso', incasso_id=NULL WHERE incasso_id=?1", [incasso])?;
            Ok(())
        })
    }

    pub fn elenco_incassi(&self, cond: i64, persona: Option<i64>) -> Result<Vec<IncassoRiga>> {
        let mut st = self.conn.prepare(
            "SELECT i.id,i.data,p.cognome||' '||p.nome,i.importo_cents,i.da_salvadanaio_cents,i.eccedenza_cents,
                    COALESCE((SELECT SUM(importo_cents) FROM allocazione WHERE incasso_id=i.id),0),i.metodo,i.stato,
                    COALESCE((SELECT SUM(importo_cents) FROM incasso_accessorio WHERE incasso_id=i.id),0)
             FROM incasso i JOIN persona p ON p.id=i.persona_id
             WHERE i.condominio_id=?1 AND (?2 IS NULL OR i.persona_id=?2) ORDER BY i.data DESC,i.id DESC",
        )?;
        let v = st
            .query_map(params![cond, persona], |r| {
                Ok(IncassoRiga {
                    id: r.get(0)?,
                    data: r.get(1)?,
                    persona: r.get::<_, String>(2)?.trim().to_string(),
                    importo: r.get(3)?,
                    da_salvadanaio: r.get(4)?,
                    eccedenza: r.get(5)?,
                    allocato: r.get(6)?,
                    accessori: r.get(9)?,
                    metodo: r.get(7)?,
                    stato: r.get(8)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn estratto_conto(&self, cond: i64, persona: i64) -> Result<Vec<MovEstratto>> {
        let mut righe: Vec<(String, u8, String, Cents, Cents)> = vec![];
        let mut st = self.conn.prepare(
            "SELECT r.scadenza,p.nome,r.numero,p.n_rate,r.importo_cents,u.scala,u.interno
             FROM rata r JOIN piano_rate p ON p.id=r.piano_id JOIN esercizio e ON e.id=p.esercizio_id JOIN unita u ON u.id=r.unita_id
             WHERE r.persona_id=?1 AND e.condominio_id=?2 AND p.stato='attivo'",
        )?;
        let rows = st.query_map(params![persona, cond], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Cents>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        })?;
        for x in rows {
            let (scad, piano, num, tot, imp, scala, interno) = x?;
            righe.push((scad, 0, format!("Rata {}/{} – {} (Sc.{} Int.{})", num, tot, piano, scala, interno), imp, 0));
        }
        drop(st);
        // spese addebitate (es. sollecito) e interessi di mora incassati: compaiono a debito, poi a credito con l'incasso
        let mut st = self.conn.prepare("SELECT data,descrizione,importo_cents FROM addebito WHERE condominio_id=?1 AND persona_id=?2")?;
        let rows = st.query_map(params![cond, persona], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Cents>(2)?)))?;
        for x in rows {
            let (data, descr, imp) = x?;
            righe.push((data, 0, format!("Addebito: {}", descr), imp, 0));
        }
        drop(st);
        let mut st = self.conn.prepare(
            "SELECT i.data,SUM(x.importo_cents) FROM incasso_accessorio x JOIN incasso i ON i.id=x.incasso_id
             WHERE i.persona_id=?1 AND i.condominio_id=?2 AND i.stato='valido' AND x.tipo='interessi' GROUP BY i.id",
        )?;
        let rows = st.query_map(params![persona, cond], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Cents>(1)?)))?;
        for x in rows {
            let (data, imp) = x?;
            righe.push((data, 0, "Interessi di mora".into(), imp, 0));
        }
        drop(st);
        let mut st = self.conn.prepare(
            "SELECT i.data,i.metodo,COALESCE((SELECT SUM(importo_cents) FROM allocazione WHERE incasso_id=i.id),0)
                    + COALESCE((SELECT SUM(importo_cents) FROM incasso_accessorio WHERE incasso_id=i.id),0),i.da_salvadanaio_cents
             FROM incasso i WHERE i.persona_id=?1 AND i.condominio_id=?2 AND i.stato='valido'",
        )?;
        let rows = st.query_map(params![persona, cond], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Cents>(2)?, r.get::<_, Cents>(3)?))
        })?;
        for x in rows {
            let (data, metodo, alloc, usa) = x?;
            if alloc > 0 {
                let extra = if usa > 0 { format!(" (di cui {} da Salvadanaio)", format_eur(usa)) } else { String::new() };
                righe.push((data, 1, format!("Incasso {}{}", metodo, extra), 0, alloc));
            }
        }
        righe.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut saldo = 0;
        Ok(righe
            .into_iter()
            .map(|(data, _, descrizione, dare, avere)| {
                saldo += dare - avere;
                MovEstratto { data, descrizione, dare, avere, saldo }
            })
            .collect())
    }

    /// Dovuto/versato/residuo (sulle rate attive) e saldo Salvadanaio di una persona.
    pub fn situazione_persona(&self, cond: i64, persona: i64) -> Result<SituazionePersona> {
        let (dovuto, versato): (Cents, Cents) = self.conn.query_row(
            "SELECT COALESCE(SUM(r.importo_cents),0),
                    COALESCE(SUM((SELECT COALESCE(SUM(a.importo_cents),0) FROM allocazione a JOIN incasso i ON i.id=a.incasso_id
                                  WHERE a.rata_id=r.id AND i.stato='valido')),0)
             FROM rata r JOIN piano_rate p ON p.id=r.piano_id JOIN esercizio e ON e.id=p.esercizio_id
             WHERE r.persona_id=?1 AND e.condominio_id=?2 AND p.stato='attivo'",
            params![persona, cond],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(SituazionePersona { dovuto, versato, residuo: dovuto - versato, salvadanaio: self.saldo_salvadanaio(cond, persona)? })
    }
}

/// Divide `totale` tra le rate in proporzione ai residui (metodo del resto più grande: nessun centesimo si perde).
/// Restituisce le quote e quanto avanza se `totale` supera la somma dei residui.
pub fn ripartisci_proporzionale(totale: Cents, residui: &[Cents]) -> (Vec<Cents>, Cents) {
    let somma: Cents = residui.iter().sum();
    if totale <= 0 || somma <= 0 {
        return (vec![0; residui.len()], totale.max(0));
    }
    if totale >= somma {
        return (residui.to_vec(), totale - somma);
    }
    let mut quote: Vec<Cents> = residui.iter().map(|r| ((totale as i128 * *r as i128) / somma as i128) as Cents).collect();
    let mut resti: Vec<(i128, usize)> = residui.iter().enumerate().map(|(i, r)| ((totale as i128 * *r as i128) % somma as i128, i)).collect();
    resti.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mancano = totale - quote.iter().sum::<Cents>();
    for (_, i) in resti.into_iter().take(mancano as usize) {
        quote[i] += 1;
    }
    (quote, 0)
}

/// Estrae il numero di un avviso da un testo digitato o letto con il lettore ottico:
/// «67», «Ric 67», «avv. n. 67», «AVV-0067»… vale l'ultimo gruppo di cifre.
pub fn numero_avviso_da_testo(t: &str) -> Option<i64> {
    let mut ultimo: Option<i64> = None;
    let mut cifre = String::new();
    for ch in t.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_digit() {
            cifre.push(ch);
        } else if !cifre.is_empty() {
            ultimo = cifre.parse().ok().or(ultimo);
            cifre.clear();
        }
    }
    ultimo
}

impl Db {
    /// Numero dell'avviso per questo pagatore e questa rata: se ne esiste già uno ancora da incassare lo riusa
    /// (aggiornando l'importo), altrimenti assegna il numero successivo del condominio.
    pub fn numero_avviso(&self, cond: i64, piano: i64, numero_rata: i64, persona: i64, importo: Cents, causale: &str) -> Result<i64> {
        let esistente: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT id,numero FROM avviso WHERE condominio_id=?1 AND piano_id=?2 AND numero_rata=?3 AND persona_id=?4 AND stato='emesso'",
                params![cond, piano, numero_rata, persona],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((id, numero)) = esistente {
            self.conn.execute("UPDATE avviso SET importo_cents=?2, causale=?3 WHERE id=?1", params![id, importo, causale])?;
            return Ok(numero);
        }
        let numero: i64 = self.conn.query_row("SELECT COALESCE(MAX(numero),0)+1 FROM avviso WHERE condominio_id=?1", [cond], |r| r.get(0))?;
        self.conn.execute(
            "INSERT INTO avviso(condominio_id,numero,piano_id,numero_rata,persona_id,importo_cents,causale,emesso_il) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![cond, numero, piano, numero_rata, persona, importo, causale, oggi_iso()],
        )?;
        Ok(numero)
    }

    fn avviso_da_riga(r: &rusqlite::Row) -> rusqlite::Result<Avviso> {
        Ok(Avviso {
            id: r.get(0)?,
            numero: r.get(1)?,
            persona_id: r.get(2)?,
            persona: r.get(3)?,
            piano_id: r.get(4)?,
            piano: r.get(5)?,
            numero_rata: r.get(6)?,
            scadenza: r.get::<_, Option<String>>(7)?.unwrap_or_default(),
            importo: r.get(8)?,
            causale: r.get(9)?,
            emesso_il: r.get(10)?,
            stato: r.get(11)?,
            incasso_id: r.get(12)?,
        })
    }

    const SELECT_AVVISO: &'static str = "SELECT a.id,a.numero,a.persona_id,trim(p.cognome||' '||p.nome),a.piano_id,pi.nome,a.numero_rata,
            (SELECT MIN(scadenza) FROM rata WHERE piano_id=a.piano_id AND numero=a.numero_rata),a.importo_cents,a.causale,a.emesso_il,a.stato,a.incasso_id
         FROM avviso a JOIN persona p ON p.id=a.persona_id JOIN piano_rate pi ON pi.id=a.piano_id";

    /// Cerca un avviso dal numero (anche «Ric 67», «avv. n. 67», testo del lettore ottico).
    pub fn cerca_avviso(&self, cond: i64, testo: &str) -> Result<Avviso> {
        let Some(numero) = numero_avviso_da_testo(testo) else {
            bail!("Non trovo un numero di avviso in «{}»", testo.trim());
        };
        self.conn
            .query_row(&format!("{} WHERE a.condominio_id=?1 AND a.numero=?2", Self::SELECT_AVVISO), params![cond, numero], Self::avviso_da_riga)
            .map_err(|_| anyhow::anyhow!("L'avviso n. {} non esiste in questo condominio", numero))
    }

    /// Avvisi emessi, dal più recente; `stato` = emesso | incassato | annullato.
    pub fn elenco_avvisi(&self, cond: i64, stato: Option<&str>) -> Result<Vec<Avviso>> {
        let mut st = self.conn.prepare(&format!("{} WHERE a.condominio_id=?1 AND (?2 IS NULL OR a.stato=?2) ORDER BY a.numero DESC", Self::SELECT_AVVISO))?;
        let v = st.query_map(params![cond, stato], Self::avviso_da_riga)?.collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn annulla_avviso(&self, id: i64) -> Result<()> {
        let n = self.conn.execute("UPDATE avviso SET stato='annullato' WHERE id=?1 AND stato='emesso'", [id])?;
        if n == 0 {
            bail!("Si possono annullare solo gli avvisi ancora da incassare");
        }
        Ok(())
    }

    /// Rate (con residuo) a cui si riferisce l'avviso e quanto resta da pagare, al massimo l'importo dell'avviso.
    pub fn rate_dell_avviso(&self, av: &Avviso) -> Result<Vec<(RataAperta, Cents)>> {
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM avviso WHERE id=?1", [av.id], |r| r.get(0))?;
        let mut resto = av.importo;
        let mut out = vec![];
        for r in self.rate_aperte_con(cond, av.persona_id, None, Some(av.piano_id), Ordine::Scadenza)? {
            if r.numero != av.numero_rata || resto <= 0 {
                continue;
            }
            let x = r.residuo().min(resto);
            if x > 0 {
                resto -= x;
                out.push((r, x));
            }
        }
        Ok(out)
    }

    /// Registra il pagamento di un avviso: versa esattamente le rate indicate dall'avviso, alla data di effettivo pagamento.
    pub fn registra_avviso(&self, avviso: i64, data_pagamento: &str, conto: Option<i64>, metodo: &str, rif_pagamento: &str) -> Result<i64> {
        let av = self
            .conn
            .query_row(&format!("{} WHERE a.id=?1", Self::SELECT_AVVISO), [avviso], Self::avviso_da_riga)
            .map_err(|_| anyhow::anyhow!("Avviso non trovato"))?;
        match av.stato.as_str() {
            "incassato" => bail!("L'avviso n. {} risulta già incassato", av.numero),
            "annullato" => bail!("L'avviso n. {} è stato annullato", av.numero),
            _ => {}
        }
        let cond: i64 = self.conn.query_row("SELECT condominio_id FROM avviso WHERE id=?1", [avviso], |r| r.get(0))?;
        let rate = self.rate_dell_avviso(&av)?;
        if rate.is_empty() {
            bail!("Le rate dell'avviso n. {} risultano già pagate: annulla l'avviso", av.numero);
        }
        let importo: Cents = rate.iter().map(|x| x.1).sum();
        self.registra_incasso(&NuovoIncasso {
            condominio_id: cond,
            persona_id: av.persona_id,
            conto_corrente_id: conto,
            data: data_pagamento.to_string(),
            importo,
            distribuzione: Some(rate.iter().map(|(r, x)| (r.rata_id, *x)).collect()),
            metodo: metodo.to_string(),
            note: format!("Avviso n. {}", av.numero),
            data_competenza: rate.first().map(|(r, _)| r.scadenza.clone()),
            rif_pagamento: rif_pagamento.to_string(),
            avviso_id: Some(avviso),
            ..Default::default()
        })
    }

    /// Chi ha ancora da versare la rata `numero` del piano: (persona, residuo). Serve a caricare in blocco i versamenti di una rata.
    pub fn residui_rata(&self, piano: i64, numero: i64) -> Result<Vec<(i64, String, Cents)>> {
        let mut st = self.conn.prepare("SELECT r.persona_id,trim(p.cognome||' '||p.nome),r.id,r.importo_cents FROM rata r JOIN persona p ON p.id=r.persona_id WHERE r.piano_id=?1 AND r.numero=?2")?;
        let righe: Vec<(i64, String, i64, Cents)> = st.query_map(params![piano, numero], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        drop(st);
        let mut out: Vec<(i64, String, Cents)> = vec![];
        for (pers, nome, rata, importo) in righe {
            let pagato: Cents = self.conn.query_row("SELECT COALESCE(SUM(a.importo_cents),0) FROM allocazione a JOIN incasso i ON i.id=a.incasso_id WHERE a.rata_id=?1 AND i.stato='valido'", [rata], |r| r.get(0))?;
            let residuo = importo - pagato;
            if residuo <= 0 {
                continue;
            }
            match out.iter_mut().find(|x| x.0 == pers) {
                Some(x) => x.2 += residuo,
                None => out.push((pers, nome, residuo)),
            }
        }
        out.sort_by_key(|x| x.1.to_lowercase());
        Ok(out)
    }
}

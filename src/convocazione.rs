//! Convocazione dell'assemblea (art. 66 disp. att. c.c.): dati integrativi, destinatari, prova degli invii,
//! verifiche di regolarità, avviso generico e individuale con modello di delega (art. 67), registro degli invii.

use crate::assemblee::Assemblea;
use crate::db::Db;
use crate::stampe::esc;
use crate::util::*;
use anyhow::{bail, Result};
use chrono::Duration;
use rusqlite::params;
use std::collections::{BTreeMap, HashMap};

pub const MODI_INVIO: [(&str, &str); 5] = [
    ("pec", "PEC"),
    ("raccomandata", "Raccomandata"),
    ("mano", "Consegna a mano"),
    ("fax", "Fax"),
    ("email", "E-mail ordinaria"),
];

pub fn nome_modo(m: &str) -> &str {
    MODI_INVIO.iter().find(|x| x.0 == m).map(|x| x.1).unwrap_or(m)
}

#[derive(Clone, Debug, Default)]
pub struct DatiAssemblea {
    pub convocata_da: String, // amministratore | condomino
    pub motivo: String,
    pub data_avviso: String, // GG/MM/AAAA in input, ISO in lettura; vuota = non indicata
    pub link: String,
    pub prosecuzione: String,
    pub documentazione: String,
    pub ora_apertura: String,
    pub ora_chiusura: String,
    pub dichiarazioni: String,
    pub prima_deserta: String,
}

#[derive(Clone, Debug, Default)]
pub struct DatiPunto {
    pub discussione: String,
    pub dichiarazioni: String,
    pub delibera_testo: String,
}

#[derive(Clone, Debug)]
pub struct Destinatario {
    pub persona_id: i64,
    pub nome: String,
    pub indirizzo: String,
    pub email: String,
    pub pec: String,
    pub unita: Vec<String>,
    pub millesimi_micro: i64,
}

#[derive(Clone, Debug)]
pub struct Rilievo {
    pub grave: bool,
    pub testo: String,
}

fn cond_nome(nome: &str) -> String {
    if nome.trim().to_lowercase().starts_with("condominio") {
        nome.trim().to_string()
    } else {
        format!("Condominio {}", nome.trim())
    }
}

impl Db {
    pub fn dati_assemblea(&self, id: i64) -> Result<DatiAssemblea> {
        let r = self.conn.query_row(
            "SELECT convocata_da,motivo,COALESCE(data_avviso,''),link,prosecuzione,documentazione,ora_apertura,ora_chiusura,dichiarazioni,prima_deserta FROM assemblea_dati WHERE assemblea_id=?1",
            [id],
            |r| {
                Ok(DatiAssemblea {
                    convocata_da: r.get(0)?,
                    motivo: r.get(1)?,
                    data_avviso: r.get(2)?,
                    link: r.get(3)?,
                    prosecuzione: r.get(4)?,
                    documentazione: r.get(5)?,
                    ora_apertura: r.get(6)?,
                    ora_chiusura: r.get(7)?,
                    dichiarazioni: r.get(8)?,
                    prima_deserta: r.get(9)?,
                })
            },
        );
        match r {
            Ok(d) => Ok(d),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(DatiAssemblea { convocata_da: "amministratore".into(), ..Default::default() }),
            Err(e) => Err(e.into()),
        }
    }

    pub fn salva_dati_assemblea(&self, id: i64, d: &DatiAssemblea) -> Result<()> {
        if self.assemblea(id)?.stato == "verbalizzata" {
            bail!("L'assemblea è già verbalizzata: non modificabile");
        }
        let avviso = match d.data_avviso.trim() {
            "" => None,
            s => Some(data_iso(s).ok_or_else(|| anyhow::anyhow!("Data di spedizione dell'avviso non valida (usa GG/MM/AAAA)"))?),
        };
        let da = if d.convocata_da == "condomino" { "condomino" } else { "amministratore" };
        self.conn.execute(
            "INSERT INTO assemblea_dati(assemblea_id,convocata_da,motivo,data_avviso,link,prosecuzione,documentazione,ora_apertura,ora_chiusura,dichiarazioni,prima_deserta)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(assemblea_id) DO UPDATE SET convocata_da=?2,motivo=?3,data_avviso=?4,link=?5,prosecuzione=?6,documentazione=?7,ora_apertura=?8,ora_chiusura=?9,dichiarazioni=?10,prima_deserta=?11",
            params![id, da, d.motivo, avviso, d.link, d.prosecuzione, d.documentazione, d.ora_apertura, d.ora_chiusura, d.dichiarazioni, d.prima_deserta],
        )?;
        Ok(())
    }

    pub fn dati_punto(&self, punto: i64) -> Result<DatiPunto> {
        Ok(self
            .conn
            .query_row("SELECT discussione,dichiarazioni,delibera_testo FROM punto_dati WHERE punto_id=?1", [punto], |r| {
                Ok(DatiPunto { discussione: r.get(0)?, dichiarazioni: r.get(1)?, delibera_testo: r.get(2)? })
            })
            .unwrap_or_default())
    }

    pub fn salva_dati_punto(&self, punto: i64, d: &DatiPunto) -> Result<()> {
        let ass: i64 = self.conn.query_row("SELECT assemblea_id FROM assemblea_punto WHERE id=?1", [punto], |r| r.get(0))?;
        if self.assemblea(ass)?.stato == "verbalizzata" {
            bail!("L'assemblea è già verbalizzata: non modificabile");
        }
        self.conn.execute(
            "INSERT INTO punto_dati(punto_id,discussione,dichiarazioni,delibera_testo) VALUES(?1,?2,?3,?4)
             ON CONFLICT(punto_id) DO UPDATE SET discussione=?2,dichiarazioni=?3,delibera_testo=?4",
            params![punto, d.discussione, d.dichiarazioni, d.delibera_testo],
        )?;
        Ok(())
    }

    /// Aventi diritto alla convocazione: proprietari e usufruttuari delle unità, una sola volta per persona.
    pub fn destinatari_assemblea(&self, assemblea: i64) -> Result<Vec<Destinatario>> {
        let a = self.assemblea(assemblea)?;
        let mut per: BTreeMap<i64, Destinatario> = BTreeMap::new();
        for u in self.elenco_unita(a.condominio_id)? {
            let micro = match a.tabella_id {
                Some(t) => self.millesimo(t, u.id).unwrap_or(0),
                None => 0,
            };
            for t in self.elenco_titolari(u.id)? {
                if t.ruolo != "proprietario" && t.ruolo != "usufruttuario" {
                    continue;
                }
                let e = per.entry(t.persona_id).or_insert_with(|| Destinatario {
                    persona_id: t.persona_id,
                    nome: t.persona.clone(),
                    indirizzo: String::new(),
                    email: String::new(),
                    pec: String::new(),
                    unita: vec![],
                    millesimi_micro: 0,
                });
                let et = u.etichetta();
                if !e.unita.contains(&et) {
                    e.unita.push(et);
                    e.millesimi_micro += micro * t.quota_ppm.clamp(0, 1_000_000) / 1_000_000;
                }
            }
        }
        for d in per.values_mut() {
            let (ind, em, pec): (String, String, String) = self.conn.query_row("SELECT indirizzo,email,pec FROM persona WHERE id=?1", [d.persona_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            d.indirizzo = ind;
            d.email = em;
            d.pec = pec;
        }
        let mut v: Vec<_> = per.into_values().collect();
        v.sort_by_key(|d| d.nome.to_lowercase());
        Ok(v)
    }

    pub fn registra_invio(&self, assemblea: i64, persona: i64, modo: &str, data: &str) -> Result<()> {
        if !MODI_INVIO.iter().any(|m| m.0 == modo) {
            bail!("Modalità di invio non valida");
        }
        let Some(d) = data_iso(data) else { bail!("Data di invio non valida (usa GG/MM/AAAA)") };
        if self.assemblea(assemblea)?.stato == "verbalizzata" {
            bail!("L'assemblea è già verbalizzata: non modificabile");
        }
        self.conn.execute(
            "INSERT INTO assemblea_invio(assemblea_id,persona_id,modo,data) VALUES(?1,?2,?3,?4)
             ON CONFLICT(assemblea_id,persona_id) DO UPDATE SET modo=?3,data=?4",
            params![assemblea, persona, modo, d],
        )?;
        Ok(())
    }

    /// Registra lo stesso invio per tutti gli aventi diritto che non ne hanno ancora uno; restituisce quanti.
    pub fn registra_invio_a_tutti(&self, assemblea: i64, modo: &str, data: &str) -> Result<usize> {
        let gia = self.invii_assemblea(assemblea)?;
        let mancanti: Vec<_> = self.destinatari_assemblea(assemblea)?.into_iter().filter(|d| !gia.contains_key(&d.persona_id)).collect();
        self.atomico(|db| {
            for d in &mancanti {
                db.registra_invio(assemblea, d.persona_id, modo, data)?;
            }
            Ok(mancanti.len())
        })
    }

    pub fn elimina_invio(&self, assemblea: i64, persona: i64) -> Result<()> {
        self.conn.execute("DELETE FROM assemblea_invio WHERE assemblea_id=?1 AND persona_id=?2", params![assemblea, persona])?;
        Ok(())
    }

    /// persona → (modo, data ISO)
    pub fn invii_assemblea(&self, assemblea: i64) -> Result<HashMap<i64, (String, String)>> {
        let mut st = self.conn.prepare("SELECT persona_id,modo,data FROM assemblea_invio WHERE assemblea_id=?1")?;
        let v = st.query_map([assemblea], |r| Ok((r.get::<_, i64>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?))))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Ultimo giorno utile per comunicare l'avviso: 5 giorni prima della prima convocazione (art. 66 c. 3).
    pub fn termine_avviso(a: &Assemblea) -> Option<chrono::NaiveDate> {
        parse_data(&a.data_prima).map(|d| d - Duration::days(5))
    }

    /// Controlli di regolarità della convocazione. I rilievi «gravi» possono rendere annullabili le delibere.
    pub fn verifica_convocazione(&self, id: i64) -> Result<Vec<Rilievo>> {
        let a = self.assemblea(id)?;
        let d = self.dati_assemblea(id)?;
        let mut r: Vec<Rilievo> = vec![];
        let mut g = |grave: bool, t: &str| r.push(Rilievo { grave, testo: t.to_string() });
        let punti = self.elenco_punti(id)?;
        if punti.is_empty() {
            g(true, "Manca l'ordine del giorno: l'avviso deve contenerne la specifica indicazione.");
        }
        if a.luogo.trim().is_empty() && a.modalita != "online" {
            g(true, "Manca il luogo della riunione.");
        }
        if a.ora_prima.trim().is_empty() {
            g(true, "Manca l'ora della prima convocazione.");
        }
        match &a.data_seconda {
            None => g(true, "Manca la seconda convocazione: l'avviso deve indicare anche data e ora della seconda."),
            Some(_) if a.ora_seconda.trim().is_empty() => g(true, "Manca l'ora della seconda convocazione."),
            _ => {}
        }
        if a.modalita != "presenza" && d.link.trim().is_empty() {
            g(true, "Riunione online o mista: indica piattaforma e collegamento (art. 66 c. 6 disp. att. c.c.).");
        }
        if a.modalita != "presenza" {
            g(false, "La videoconferenza richiede il previo consenso della maggioranza dei condomini (art. 66 c. 6 disp. att. c.c.).");
        }
        if a.tipo == "straordinaria" && d.motivo.trim().is_empty() {
            g(false, "Assemblea straordinaria: indica il motivo della convocazione.");
        }
        if a.tipo == "ordinaria" {
            let tutti = punti.iter().map(|p| format!("{} {}", p.titolo, p.tipo_delibera).to_lowercase()).collect::<Vec<_>>().join(" ");
            let mancano: Vec<&str> = [("rendiconto", "approvazione del rendiconto"), ("preventivo", "approvazione del preventivo"), ("amministratore", "conferma dell'amministratore")]
                .iter()
                .filter(|(k, _)| !tutti.contains(k))
                .map(|x| x.1)
                .collect();
            if !mancano.is_empty() {
                g(false, &format!("L'assemblea ordinaria annuale delibera di norma su: {}. Nell'ordine del giorno non risultano: {}.", "rendiconto, preventivo, conferma dell'amministratore", mancano.join(", ")));
            }
        }
        let termine = Self::termine_avviso(&a);
        match (d.data_avviso.trim(), termine) {
            ("", _) => g(false, "Indica la data di spedizione dell'avviso per verificare il preavviso di 5 giorni."),
            (s, Some(t)) => {
                if let Some(inv) = parse_data(s) {
                    if inv > t {
                        g(true, &format!("Preavviso insufficiente: l'avviso doveva essere comunicato entro il {} (almeno 5 giorni prima della prima convocazione).", data_it(&t.format("%Y-%m-%d").to_string())));
                    }
                }
            }
            _ => {}
        }
        let dest = self.destinatari_assemblea(id)?;
        let invii = self.invii_assemblea(id)?;
        let manca: Vec<String> = dest.iter().filter(|x| !invii.contains_key(&x.persona_id)).map(|x| x.nome.clone()).collect();
        if !manca.is_empty() {
            let elenco = if manca.len() > 4 { format!("{} e altri {}", manca[..4].join(", "), manca.len() - 4) } else { manca.join(", ") };
            g(false, &format!("Invio non registrato per {} avent{} diritto: {}. L'assemblea non può deliberare se non consta che tutti siano stati invitati (art. 1136 c.c.).", manca.len(), if manca.len() == 1 { "e" } else { "i" }, elenco));
        }
        if let Some(t) = termine {
            for x in &dest {
                if let Some((_, dt)) = invii.get(&x.persona_id) {
                    if parse_data(dt).map(|v| v > t).unwrap_or(false) {
                        g(true, &format!("Avviso a {} inviato il {}, oltre il termine del {}.", x.nome, data_it(dt), data_it(&t.format("%Y-%m-%d").to_string())));
                    }
                }
            }
        }
        if invii.values().any(|(m, _)| m == "email") {
            g(false, "Alcuni avvisi risultano inviati con e-mail ordinaria: i mezzi indicati dall'art. 66 sono raccomandata, PEC, fax e consegna a mano.");
        }
        if dest.iter().any(|x| x.indirizzo.trim().is_empty() && x.pec.trim().is_empty() && x.email.trim().is_empty()) {
            g(false, "Per alcuni condòmini non c'è alcun recapito in anagrafica.");
        }
        Ok(r)
    }

    fn corpo_avviso(&self, a: &Assemblea, d: &DatiAssemblea, dest: Option<&Destinatario>, n_cond: usize) -> Result<String> {
        let nome: String = self.conn.query_row("SELECT nome FROM condominio WHERE id=?1", [a.condominio_id], |r| r.get(0))?;
        let nome = cond_nome(&nome);
        let tipo = a.tipo.as_str();
        let da_cond = d.convocata_da == "condomino";
        let mut b = String::new();
        if let Some(x) = dest {
            b.push_str(&format!(
                "<div class=\"box\"><b>Gentile {}</b><br>{}{}<span class=\"muto\">Unità: {}</span></div>",
                esc(&x.nome),
                if x.indirizzo.trim().is_empty() { String::new() } else { format!("{}<br>", esc(x.indirizzo.trim())) },
                if x.pec.trim().is_empty() { String::new() } else { format!("PEC {}<br>", esc(x.pec.trim())) },
                esc(&x.unita.join(", "))
            ));
        } else {
            b.push_str("<div class=\"box\"><b>Ai signori condòmini</b> – a tutti gli aventi diritto (proprietari e usufruttuari)</div>");
        }
        b.push_str(&format!("<p><b>Oggetto: convocazione di assemblea {} del {}</b></p>", tipo, esc(&nome)));
        let modal = match a.modalita.as_str() {
            "online" => "in videoconferenza".to_string(),
            "mista" => format!("presso {} e con collegamento in videoconferenza", esc(a.luogo.trim())),
            _ => format!("presso {}", esc(a.luogo.trim())),
        };
        b.push_str(&format!(
            "<p>{} convoca, ai sensi dell'art. 66 disp. att. c.c., l'assemblea {} dei condòmini {}, nei seguenti giorni e orari:</p>",
            if da_cond { "I condòmini sottoscritti, in assenza o per inerzia dell'amministratore," } else { "Il sottoscritto amministratore" },
            tipo,
            modal
        ));
        b.push_str(&format!(
            "<table class=\"conv\"><tbody><tr><td><b>Prima convocazione</b></td><td>{}</td><td>ore <b>{}</b></td></tr>",
            giorno_esteso(&a.data_prima),
            esc(&a.ora_prima)
        ));
        if let Some(s) = &a.data_seconda {
            b.push_str(&format!("<tr><td><b>Seconda convocazione</b></td><td>{}</td><td>ore <b>{}</b></td></tr>", giorno_esteso(s), esc(&a.ora_seconda)));
        }
        b.push_str("</tbody></table>");
        if !d.prosecuzione.trim().is_empty() {
            b.push_str(&format!("<p>In caso di assemblea validamente costituita ma non conclusa, la riunione proseguirà: {}.</p>", esc(d.prosecuzione.trim())));
        }
        if tipo == "straordinaria" && !d.motivo.trim().is_empty() {
            b.push_str(&format!("<p><b>Motivo della convocazione straordinaria:</b> {}</p>", esc(d.motivo.trim())));
        }
        b.push_str("<h3>Ordine del giorno</h3><ol class=\"odg\">");
        for p in self.elenco_punti(a.id)? {
            b.push_str(&format!("<li><b>{}</b>", esc(&p.titolo)));
            if !p.descrizione.trim().is_empty() {
                b.push_str(&format!("<br><span class=\"muto\">{}</span>", esc(p.descrizione.trim()).replace('\n', "<br>")));
            }
            b.push_str("</li>");
        }
        b.push_str("</ol>");
        if a.modalita != "presenza" {
            b.push_str(&format!(
                "<p><b>Partecipazione in videoconferenza.</b> Piattaforma e collegamento: {}. Chi partecipa da remoto deve potersi identificare e seguire i lavori con audio e video; l'assemblea si considera tenuta nel luogo in cui si trovano presidente e segretario.</p>",
                esc(d.link.trim())
            ));
        }
        if !d.documentazione.trim().is_empty() {
            b.push_str(&format!("<p><b>Documentazione.</b> {}</p>", esc(d.documentazione.trim())));
        }
        b.push_str("<h3>Avvertenze</h3><ul class=\"nota-lista\">");
        b.push_str("<li>L'assemblea in prima convocazione è regolarmente costituita con l'intervento di tanti condòmini che rappresentino almeno i due terzi del valore dell'edificio e la maggioranza dei partecipanti; in seconda convocazione con almeno un terzo del valore dell'edificio e un terzo dei partecipanti (art. 1136 c.c.).</li>");
        b.push_str("<li>Ogni condòmino può intervenire anche tramite un rappresentante munito di <b>delega scritta</b> (art. 67 disp. att. c.c.). Le deleghe non possono essere conferite all'amministratore.");
        if n_cond > 20 {
            b.push_str(&format!(" Essendo i condòmini più di venti ({}), il delegato non può rappresentare più di un quinto dei condòmini e del valore proporzionale.", n_cond));
        }
        b.push_str("</li><li>Se un'unità appartiene a più persone, queste hanno diritto a un solo rappresentante, designato fra i comproprietari.</li>");
        b.push_str("<li>Si prega di presentarsi con un documento di identità; i delegati consegnano la delega al presidente.</li></ul>");
        let studio = self.leggi_imp("studio_nome");
        b.push_str(&format!(
            "<p style=\"margin-top:6mm\">{}, {}</p><div class=\"firme\"><div>{}</div></div>",
            esc(&self.conn.query_row::<String, _, _>("SELECT citta FROM condominio WHERE id=?1", [a.condominio_id], |r| r.get(0)).unwrap_or_default()),
            if d.data_avviso.trim().is_empty() { data_it(&oggi_iso()) } else { data_it(&d.data_avviso) },
            if da_cond { "I condòmini convocanti".to_string() } else if studio.trim().is_empty() { "L'amministratore".to_string() } else { format!("L'amministratore – {}", esc(&studio)) }
        ));
        Ok(b)
    }

    fn titolo_avviso(a: &Assemblea) -> String {
        format!("Avviso di convocazione – assemblea {}", a.tipo)
    }

    /// Avviso di convocazione generico (stesso testo per tutti, da affiggere o inviare).
    pub fn html_convocazione(&self, id: i64) -> Result<String> {
        let a = self.assemblea(id)?;
        let d = self.dati_assemblea(id)?;
        let n = self.destinatari_assemblea(id)?.len();
        let corpo = self.corpo_avviso(&a, &d, None, n)?;
        self.pagina_html(a.condominio_id, &Self::titolo_avviso(&a), &corpo)
    }

    /// Un avviso per ogni avente diritto, con in calce il modello di delega (art. 67).
    pub fn html_convocazioni_individuali(&self, id: i64) -> Result<String> {
        let a = self.assemblea(id)?;
        let d = self.dati_assemblea(id)?;
        let dest = self.destinatari_assemblea(id)?;
        if dest.is_empty() {
            bail!("Nessun proprietario o usufruttuario in anagrafica: assegna le titolarità alle unità");
        }
        let nome: String = self.conn.query_row("SELECT nome FROM condominio WHERE id=?1", [a.condominio_id], |r| r.get(0))?;
        let titolo = Self::titolo_avviso(&a);
        let mut corpo = String::new();
        for (i, x) in dest.iter().enumerate() {
            let mut s = String::new();
            if i > 0 {
                s.push_str(&format!("<div class=\"fascia\"><div class=\"cond\">{}</div><h1>{}</h1></div>", esc(&cond_nome(&nome)), esc(&titolo)));
            }
            s.push_str(&self.corpo_avviso(&a, &d, Some(x), dest.len())?);
            s.push_str(&modello_delega(&a, &cond_nome(&nome), x));
            corpo.push_str(&format!("<section class=\"pag\">{}</section>", s));
        }
        self.pagina_html(a.condominio_id, &titolo, &corpo)
    }

    /// Prova della convocazione: a chi, con quale mezzo e quando è stato inviato l'avviso, rispetto al termine di legge.
    pub fn html_registro_invii(&self, id: i64) -> Result<String> {
        let a = self.assemblea(id)?;
        let dest = self.destinatari_assemblea(id)?;
        let invii = self.invii_assemblea(id)?;
        let termine = Self::termine_avviso(&a);
        let mut b = format!(
            "<p>Assemblea <b>{}</b> – prima convocazione il <b>{}</b> ore {}{}. L'avviso doveva essere comunicato <b>entro il {}</b> (art. 66 c. 3 disp. att. c.c.).</p>",
            a.tipo,
            data_it(&a.data_prima),
            esc(&a.ora_prima),
            match &a.data_seconda {
                Some(s) => format!(", seconda convocazione il {} ore {}", data_it(s), esc(&a.ora_seconda)),
                None => String::new(),
            },
            termine.map(|t| data_it(&t.format("%Y-%m-%d").to_string())).unwrap_or_default()
        );
        b.push_str("<table><thead><tr><th>Destinatario</th><th>Unità</th><th>Recapito</th><th>Mezzo</th><th>Data invio</th><th>Esito</th><th>Firma per ricevuta</th></tr></thead><tbody>");
        let (mut ok, mut ritardo, mut mancanti) = (0, 0, 0);
        for x in &dest {
            let recapito = if !x.pec.trim().is_empty() { x.pec.clone() } else if !x.indirizzo.trim().is_empty() { x.indirizzo.clone() } else { x.email.clone() };
            let (mezzo, data, esito) = match invii.get(&x.persona_id) {
                Some((m, dt)) => {
                    let tardi = termine.and_then(|t| parse_data(dt).map(|v| v > t)).unwrap_or(false);
                    if tardi {
                        ritardo += 1;
                    } else {
                        ok += 1;
                    }
                    (nome_modo(m).to_string(), data_it(dt), if tardi { "<span class=\"neg\">oltre il termine</span>".to_string() } else { "nei termini".to_string() })
                }
                None => {
                    mancanti += 1;
                    (String::new(), String::new(), "<span class=\"neg\">non registrato</span>".to_string())
                }
            };
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td style=\"width:30mm\"></td></tr>",
                esc(&x.nome),
                esc(&x.unita.join(", ")),
                esc(&recapito),
                mezzo,
                data,
                esito
            ));
        }
        b.push_str(&format!(
            "</tbody></table><p><b>Riepilogo:</b> {} avvisi nei termini, {} oltre il termine, {} non registrati su {} aventi diritto.</p><div class=\"firme\"><div>L'amministratore</div></div>",
            ok,
            ritardo,
            mancanti,
            dest.len()
        ));
        self.pagina_html(a.condominio_id, "Registro degli invii della convocazione", &b)
    }
}

fn giorno_esteso(iso: &str) -> String {
    const G: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];
    match parse_data(iso) {
        Some(d) => {
            use chrono::Datelike;
            format!("{} {}", G[d.weekday().num_days_from_monday() as usize], data_it(iso))
        }
        None => esc(iso),
    }
}

fn modello_delega(a: &Assemblea, cond: &str, x: &Destinatario) -> String {
    format!(
        "<div class=\"box\" style=\"margin-top:8mm;border-style:dashed\"><b>MODELLO DI DELEGA</b> <span class=\"muto\">(art. 67 disp. att. c.c. – la delega deve essere scritta e non può essere conferita all'amministratore)</span>\
         <p>Il/La sottoscritto/a <b>{}</b>, proprietario/usufruttuario dell'unità {} del {}, delega il/la Sig./Sig.ra ______________________________ a rappresentarlo/a e a votare in sua vece nell'assemblea {} del {} (prima convocazione) e nella eventuale seconda convocazione del {}, \
         su tutti gli argomenti all'ordine del giorno, approvando fin d'ora il suo operato.</p>\
         <p>Data ______________ &nbsp;&nbsp;&nbsp;&nbsp;&nbsp; Firma ______________________________</p></div>",
        esc(&x.nome),
        esc(&x.unita.join(", ")),
        esc(cond),
        a.tipo,
        data_it(&a.data_prima),
        a.data_seconda.as_deref().map(data_it).unwrap_or_default()
    )
}

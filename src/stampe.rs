//! Stampe: pagine HTML (A4) da aprire nel browser e stampare o salvare in PDF.

use crate::db::Db;
use crate::util::*;
use anyhow::Result;

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const CSS: &str = r#"
@page { size: A4; margin: 15mm 13mm 17mm; @bottom-center { content: "pag. " counter(page) " di " counter(pages); font: 8pt "Segoe UI", Arial, sans-serif; color: #777; } }
* { box-sizing: border-box; }
:root { --acc: #0f766e; --acc-bg: #e6f3f1; --riga: #f5f7f8; --bordo: #d5dbe0; --testo: #1b2733; --muto: #5f6b76; --rosso: #b42318; --verde: #15803d; --ambra: #b45309; }
body { font: 10.5pt/1.4 "Segoe UI", "DejaVu Sans", Arial, sans-serif; color: var(--testo); margin: 0 auto; max-width: 190mm; padding: 6mm; }
.fascia { border-top: 3mm solid var(--acc); padding-top: 3mm; margin-bottom: 4mm; }
.fascia .cond { font-size: 9pt; letter-spacing: .06em; text-transform: uppercase; color: var(--acc); font-weight: 700; }
h1 { font-size: 19pt; margin: 1mm 0 1mm; line-height: 1.15; }
.testata { color: var(--muto); font-size: 9pt; margin-bottom: 4mm; }
h2 { font-size: 12pt; margin: 5mm 0 1.5mm; color: var(--acc); border-bottom: 1.5px solid var(--acc); padding-bottom: 1mm; page-break-after: avoid; }
h2 .num { display: inline-block; background: var(--acc); color: #fff; border-radius: 3px; padding: 0 2mm; margin-right: 2mm; font-size: 10pt; }
h3 { font-size: 10.5pt; margin: 4mm 0 1mm; page-break-after: avoid; }
table { width: 100%; border-collapse: collapse; margin: 2mm 0; font-size: 9.5pt; }
thead { display: table-header-group; }
tr { page-break-inside: avoid; }
th { text-align: left; background: var(--acc); color: #fff; font-weight: 600; font-size: 8.5pt; }
th, td { padding: 0.9mm 2mm; vertical-align: top; }
td { border-bottom: 1px solid var(--bordo); }
tbody tr:nth-child(even) td { background: var(--riga); }
td.n, th.n { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
tr.cap td { font-weight: 700; background: var(--acc-bg) !important; }
tr.tot td { font-weight: 700; border-top: 2px solid var(--testo); background: #fff !important; }
tr.sub td { color: var(--muto); font-style: italic; }
.neg { color: var(--rosso); }
.pos { color: var(--verde); }
.muto { color: var(--muto); }
pre.testo { white-space: pre-wrap; font: inherit; }
.nota { color: var(--muto); font-size: 8.5pt; margin-top: 3mm; }
.kpi { display: grid; grid-template-columns: repeat(3, 1fr); gap: 3mm; margin: 3mm 0 2mm; }
.kpi div { border: 1px solid var(--bordo); border-left: 3px solid var(--acc); border-radius: 3px; padding: 2mm 3mm; background: #fff; }
.kpi small { display: block; color: var(--muto); font-size: 8pt; text-transform: uppercase; letter-spacing: .04em; }
.kpi b { font-size: 13pt; font-variant-numeric: tabular-nums; }
.saldo { margin: 3mm 0; padding: 3mm 5mm; border-radius: 4px; border: 2px solid var(--ambra); background: #fff7ed; display: flex; justify-content: space-between; align-items: baseline; }
.saldo.credito { border-color: var(--verde); background: #f0fdf4; }
.saldo.pari { border-color: var(--bordo); background: var(--riga); }
.saldo span { font-weight: 700; letter-spacing: .04em; }
.saldo b { font-size: 18pt; font-variant-numeric: tabular-nums; }
.box { border: 1px solid var(--bordo); border-radius: 3px; padding: 3mm 4mm; background: #fff; page-break-inside: avoid; }
.indice { columns: 2; font-size: 9.5pt; margin: 1mm 0 0; padding-left: 5mm; }
.conv { width: auto; margin: 2mm 0 3mm; }
.conv td { border: none; padding: 1mm 6mm 1mm 0; font-size: 11pt; }
ol.odg { margin: 1mm 0 3mm 6mm; padding: 0; }
ol.odg li { margin-bottom: 1.5mm; }
.punto { margin-bottom: 4mm; page-break-inside: avoid; }
.punto h4 { margin: 3mm 0 1mm; color: var(--acc); font-size: 11pt; }
.pag { page-break-after: always; break-inside: avoid-page; }
.pag:last-child { page-break-after: auto; }
.firme { display: flex; gap: 12mm; margin-top: 14mm; page-break-inside: avoid; }
.firme div { flex: 1; border-top: 1px solid var(--testo); padding-top: 1mm; font-size: 8.5pt; color: var(--muto); text-align: center; }
p { margin: 1.5mm 0; }
ul.nota-lista { margin: 1mm 0 1mm 5mm; padding: 0; }
button { font-size: 11pt; padding: 2mm 5mm; margin-bottom: 4mm; cursor: pointer; }
.copertina { min-height: 235mm; display: flex; flex-direction: column; justify-content: space-between; page-break-after: always; break-after: page; }
.copertina .alto { border-top: 5mm solid var(--acc); padding-top: 6mm; }
.copertina .cond { font-size: 11pt; letter-spacing: .08em; text-transform: uppercase; color: var(--acc); font-weight: 700; }
.copertina .ind { color: var(--muto); margin-top: 1mm; }
.copertina h1 { font-size: 30pt; margin: 38mm 0 4mm; line-height: 1.12; }
.copertina .cos { font-size: 12pt; color: var(--muto); max-width: 150mm; }
.copertina h2 { margin-top: 12mm; }
.copertina ul { margin: 2mm 0 0 5mm; padding: 0; }
.copertina li { margin-bottom: 1.2mm; }
.copertina .basso { border-top: 1px solid var(--bordo); padding-top: 3mm; font-size: 9pt; color: var(--muto); display: flex; justify-content: space-between; gap: 8mm; }
@media print { button { display: none; } body { padding: 0; } * { -webkit-print-color-adjust: exact; print-color-adjust: exact; } }
"#;

pub(crate) fn n(c: Cents) -> String {
    let t = format_eur(c);
    if c < 0 {
        format!("<span class=\"neg\">{}</span>", esc(&t))
    } else {
        esc(&t)
    }
}

/// Importo senza colorare i negativi (per i prospetti in cui il segno indica un credito, non un errore).
pub(crate) fn m(c: Cents) -> String {
    esc(&format_eur(c))
}

/// Descrizione del documento per la copertina: (che cos'è, cosa contiene). `None` per le lettere e i
/// documenti brevi (convocazioni, verbali, solleciti, ricevute, avvisi), che non hanno copertina.
fn info_copertina(titolo: &str) -> Option<(&'static str, &'static [&'static str])> {
    let t = titolo.to_lowercase();
    let r: (&str, &[&str]) = if t.starts_with("rendiconto consuntivo") {
        ("Il rendiconto consuntivo è il resoconto annuale della gestione: mostra quanto è stato speso e incassato nell'esercizio e come le spese sono ripartite tra i condòmini (art. 1130-bis c.c.). Viene presentato all'assemblea per l'approvazione.", &["Entrate e spese dell'esercizio, voce per voce", "Ripartizione tra le unità secondo le tabelle millesimali", "Situazione di cassa e dei fondi", "Quote versate, saldi e conguagli"])
    } else if t.starts_with("preventivo di spesa") {
        ("Il preventivo è la previsione delle spese dell'esercizio e delle rate che ogni condòmino dovrà versare. Serve all'assemblea per approvare il piano di spesa.", &["Spese previste per voce e per tabella", "Quota preventivata per ciascuna unità", "Piano delle rate e scadenze"])
    } else if t.starts_with("bilancio individuale") {
        ("Il bilancio individuale riporta, per un singolo condòmino, la sua quota di spese, quanto ha già versato e il saldo da pagare o da ricevere.", &["Quote di spesa per tabella millesimale", "Versamenti effettuati", "Saldo finale a debito o a credito"])
    } else if t.starts_with("situazione patrimoniale") {
        ("La situazione patrimoniale fotografa a una certa data la posizione economica del condominio: disponibilità, crediti verso i condòmini e debiti verso i fornitori.", &["Cassa e conti correnti", "Crediti verso i condòmini (rate non versate)", "Debiti verso fornitori e fondi accantonati"])
    } else if t.starts_with("situazione versamenti") {
        ("Prospetto dei versamenti dovuti e ricevuti da ciascun condòmino nell'esercizio, con l'indicazione di quanto resta da pagare.", &["Rate dovute e importi versati per ogni unità", "Saldo per condòmino", "Totali complessivi"])
    } else if t.starts_with("estratto conto condòmino") {
        ("L'estratto conto elenca in ordine di data tutti gli addebiti e i pagamenti di un condòmino, con il saldo progressivo.", &["Addebiti (rate, conguagli, interessi)", "Pagamenti ricevuti", "Saldo progressivo e finale"])
    } else if t.starts_with("estratto conto risorsa") {
        ("Movimenti e saldo di una risorsa del condominio (conto corrente, cassa o fondo), in ordine cronologico.", &["Entrate e uscite con data e causale", "Saldo progressivo e finale"])
    } else if t.starts_with("scadenzario") {
        ("Elenco delle scadenze del condominio in ordine di data, per non dimenticare pagamenti, adempimenti e adunanze.", &["Rate e pagamenti in scadenza", "Adempimenti fiscali e di legge", "Scadenze già superate"])
    } else if t.starts_with("situazione morosità") {
        ("Riepilogo dei condòmini che hanno importi scaduti e non pagati, con l'anzianità del debito. È la base per solleciti e recupero crediti.", &["Importi scaduti per condòmino", "Anzianità dei debiti", "Totale delle morosità"])
    } else if t.starts_with("ritenute d'acconto") {
        ("Riepilogo delle ritenute d'acconto operate sui compensi a professionisti e imprese, utile per la Certificazione Unica e il modello 770.", &["Compensi, ritenute e netti pagati per percipiente", "Versamenti F24 delle ritenute", "Totali per l'anno"])
    } else if t.starts_with("situazione subentri") {
        ("Prospetto dei cambi di proprietà o di occupante avvenuti in corso d'anno e dell'attribuzione delle spese tra cedente e subentrante.", &["Date di subentro per unità", "Spese attribuite a ciascuna parte"])
    } else if t.starts_with("criteri di ripartizione") {
        ("Documento che spiega con quali criteri e tabelle millesimali ogni spesa viene divisa tra i condòmini.", &["Tabelle millesimali in uso", "Criteri di ripartizione per categoria di spesa"])
    } else if t.starts_with("registro dei verbali") {
        ("Registro cronologico dei verbali delle assemblee condominiali (art. 1130, n. 7, c.c.).", &["Data, tipo ed esito di ogni assemblea", "Presenze e delibere"])
    } else if t.starts_with("registro degli invii") {
        ("Registro degli invii della convocazione: prova di chi l'ha ricevuta, come e quando.", &["Destinatario, modalità e data di invio", "Esito dell'invio"])
    } else {
        return None;
    };
    Some(r)
}

impl Db {
    pub fn pagina_html(&self, cond: i64, titolo: &str, corpo: &str) -> Result<String> {
        let (nome, ind, cf): (String, String, String) =
            self.conn.query_row("SELECT nome,indirizzo||' '||citta,codice_fiscale FROM condominio WHERE id=?1", [cond], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let studio = self.leggi_imp("studio_nome");
        let studio_ind = self.leggi_imp("studio_indirizzo");
        let mut dettagli: Vec<String> = vec![];
        if !ind.trim().is_empty() {
            dettagli.push(esc(ind.trim()));
        }
        if !cf.is_empty() {
            dettagli.push(format!("C.F. {}", esc(&cf)));
        }
        let amm = if studio.trim().is_empty() {
            String::new()
        } else {
            format!("Amministratore: {}{}", esc(&studio), if studio_ind.trim().is_empty() { String::new() } else { format!(" ({})", esc(&studio_ind)) })
        };
        let pre = if nome.trim().to_lowercase().starts_with("condominio") { "" } else { "Condominio " };
        let copertina = if self.leggi_imp("stampe_copertina") == "0" {
            String::new()
        } else if let Some((cos, contenuto)) = info_copertina(titolo) {
            format!(
                "<section class=\"copertina\"><div class=\"alto\"><div class=\"cond\">{pre}{c}</div><div class=\"ind\">{d}</div>\
                 <h1>{t}</h1><p class=\"cos\">{cos}</p>\
                 <h2>Cosa contiene</h2><ul>{li}</ul></div>\
                 <div class=\"basso\"><span>{a}</span><span>Stampato il {dt}</span></div></section>",
                c = esc(&nome),
                d = dettagli.join(" – "),
                t = esc(titolo),
                cos = esc(cos),
                li = contenuto.iter().map(|x| format!("<li>{}</li>", esc(x))).collect::<String>(),
                a = amm,
                dt = data_it(&oggi_iso()),
            )
        } else {
            String::new()
        };
        Ok(format!(
            "<!doctype html><html lang=\"it\"><head><meta charset=\"utf-8\"><title>{t} – {c}</title><style>{css}</style></head><body>\
             <button onclick=\"window.print()\">Stampa / Salva in PDF</button>{cop}\
             <div class=\"fascia\"><div class=\"cond\">{pre}{c}</div><h1>{t}</h1>\
             <div class=\"testata\">{d}{sep}{a}{sep2}Stampato il {dt}</div></div>{b}</body></html>",
            t = esc(titolo),
            css = CSS,
            pre = pre,
            cop = copertina,
            c = esc(&nome),
            d = dettagli.join(" – "),
            sep = if dettagli.is_empty() || amm.is_empty() { "" } else { " · " },
            a = amm,
            sep2 = if dettagli.is_empty() && amm.is_empty() { "" } else { " · " },
            dt = data_it(&oggi_iso()),
            b = corpo
        ))
    }

    /// Documento di testo semplice (convocazione, verbale, sollecito…).
    pub fn html_testo(&self, cond: i64, titolo: &str, testo: &str) -> Result<String> {
        self.pagina_html(cond, titolo, &format!("<pre class=\"testo\">{}</pre>", esc(testo)))
    }

    pub fn html_estratto_conto(&self, cond: i64, persona: i64) -> Result<String> {
        let p: String = self.conn.query_row("SELECT trim(cognome||' '||nome) FROM persona WHERE id=?1", [persona], |r| r.get(0))?;
        let mut b = format!("<p>Condòmino: <b>{}</b></p><table><tr><th>Data</th><th>Descrizione</th><th class=\"n\">Dare</th><th class=\"n\">Avere</th><th class=\"n\">Saldo</th></tr>", esc(&p));
        for m in self.estratto_conto(cond, persona)? {
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                data_it(&m.data),
                esc(&m.descrizione),
                if m.dare != 0 { n(m.dare) } else { String::new() },
                if m.avere != 0 { n(m.avere) } else { String::new() },
                n(m.saldo)
            ));
        }
        b.push_str("</table>");
        let sit = self.situazione_persona(cond, persona)?;
        b.push_str(&format!("<p>Salvadanaio (credito disponibile): <b>{}</b></p>", n(sit.salvadanaio)));
        self.pagina_html(cond, "Estratto conto condòmino", &b)
    }

    pub fn html_scadenzario(&self, cond: i64, oggi: chrono::NaiveDate, fino_a: chrono::NaiveDate) -> Result<String> {
        let mut b = format!("<p>Dal {} al {}</p><table><tr><th>Data</th><th>Tipo</th><th>Scadenza</th><th>Dettaglio</th><th class=\"n\">Importo</th></tr>", data_it(&oggi.format("%Y-%m-%d").to_string()), data_it(&fino_a.format("%Y-%m-%d").to_string()));
        for s in self.scadenzario(cond, oggi, fino_a)? {
            b.push_str(&format!(
                "<tr><td>{}{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>",
                data_it(&s.data),
                if s.scaduta { " <b class=\"neg\">(scaduta)</b>" } else { "" },
                s.tipo,
                esc(&s.titolo),
                esc(&s.dettaglio),
                s.importo.map(n).unwrap_or_default()
            ));
        }
        b.push_str("</table>");
        self.pagina_html(cond, "Scadenzario", &b)
    }

    pub fn html_morosita(&self, cond: i64, oggi: chrono::NaiveDate) -> Result<String> {
        let mut b = String::from("<table><tr><th>Condòmino</th><th>Piano</th><th>Scadenza</th><th class=\"n\">Ritardo (gg)</th><th class=\"n\">Residuo</th><th class=\"n\">Interessi</th></tr>");
        let (mut tr, mut ti) = (0, 0);
        for r in self.rate_scadute(cond, oggi, None)? {
            b.push_str(&format!(
                "<tr><td>{}</td><td>{} n.{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                esc(&r.persona), esc(&r.piano), r.numero, data_it(&r.scadenza), r.giorni_ritardo, n(r.residuo), n(r.interessi)
            ));
            tr += r.residuo;
            ti += r.interessi;
        }
        b.push_str(&format!("<tr class=\"tot\"><td colspan=\"4\">Totale</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr></table>", n(tr), n(ti)));
        b.push_str(&format!("<p class=\"nota\">Situazione al {}. Interessi calcolati al tasso legale annuo per anno, sulle date effettive degli incassi.</p>", data_it(&oggi.format("%Y-%m-%d").to_string())));
        self.pagina_html(cond, "Situazione morosità", &b)
    }

    pub fn html_cu(&self, cond: i64, anno: i32) -> Result<String> {
        let mut b = format!("<p>Anno d'imposta <b>{}</b> – criterio di cassa (data di pagamento)</p><table><tr><th>Percipiente</th><th>CF / P.IVA</th><th>Cod. tributo</th><th class=\"n\">Corrisposto</th><th class=\"n\">Ritenuta operata</th><th class=\"n\">Ritenuta versata</th></tr>", anno);
        for r in self.riepilogo_cu(cond, anno)? {
            let ires: i64 = self.conn.query_row("SELECT soggetto_ires FROM fornitore WHERE id=?1", [r.fornitore_id], |x| x.get(0))?;
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                esc(&r.ragione_sociale), esc(&r.cf_piva), crate::fiscale::codice_tributo(&r.regime, ires != 0), n(r.imponibile), n(r.ritenuta_operata), n(r.ritenuta_versata)
            ));
        }
        b.push_str("</table><h2>Prospetto per mese (770 semplificato)</h2><table><tr><th>Mese</th><th>Cod. tributo</th><th class=\"n\">Operate</th><th class=\"n\">Versate</th></tr>");
        for r in self.riepilogo_770(cond, anno)? {
            b.push_str(&format!("<tr><td>{:02}/{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>", r.mese, anno, r.codice_tributo, n(r.operate), n(r.versate)));
        }
        b.push_str("</table><p class=\"nota\">Riepilogo di supporto alla compilazione: la CU e il 770 vanno predisposti e trasmessi con i software e i canali dell'Agenzia delle Entrate.</p>");
        self.pagina_html(cond, &format!("Ritenute d'acconto {} – riepilogo CU / 770", anno), &b)
    }
}

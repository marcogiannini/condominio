//! Allegati contabili: immagini e PDF di ricevute di pagamento, fatture, F24 collegati a una registrazione
//! (fattura, incasso, versamento F24, movimento), acquisiti da file o direttamente dallo scanner.

use crate::db::Db;
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::params;
use std::path::{Path, PathBuf};

pub const TIPI_ALLEGATO: [&str; 4] = ["ricevuta", "fattura", "f24", "altro"];
pub const ESTENSIONI: [&str; 9] = ["pdf", "jpg", "jpeg", "png", "tif", "tiff", "webp", "gif", "bmp"];
const MAX_BYTE: u64 = 40 * 1024 * 1024;

pub const SCHEMA_V7: &str = r#"
CREATE TABLE allegato(
  id INTEGER PRIMARY KEY,
  condominio_id INTEGER NOT NULL REFERENCES condominio(id) ON DELETE CASCADE,
  entita TEXT NOT NULL CHECK(entita IN ('fattura','incasso','f24','movimento')),
  entita_id INTEGER NOT NULL,
  tipo TEXT NOT NULL DEFAULT 'altro',
  nome_file TEXT NOT NULL,
  percorso TEXT NOT NULL,
  dimensione INTEGER NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  origine TEXT NOT NULL DEFAULT 'file',
  creato_il TEXT NOT NULL
);
CREATE INDEX idx_allegato_entita ON allegato(entita, entita_id);
"#;

#[derive(Clone, Debug)]
pub struct Allegato {
    pub id: i64,
    pub condominio_id: i64,
    pub entita: String,
    pub entita_id: i64,
    pub tipo: String,
    pub nome_file: String,
    pub percorso: String,
    pub dimensione: i64,
    pub note: String,
    pub origine: String,
    pub creato_il: String,
}

fn nome_sicuro(n: &str) -> String {
    n.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// Riconosce il formato dai primi byte (non ci si fida solo dell'estensione). Restituisce l'estensione canonica.
pub fn formato(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"%PDF") {
        Some("pdf")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        Some("tif")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else if b.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

pub fn dimensione_leggibile(b: i64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / 1048576.0)
    } else {
        format!("{:.0} KB", (b as f64 / 1024.0).max(1.0))
    }
}

impl Db {
    fn cartella_allegati(&self, cond: i64) -> Result<PathBuf> {
        let c = self.archivio_dir.join(format!("condominio_{cond}")).join("allegati");
        std::fs::create_dir_all(&c)?;
        Ok(c)
    }

    /// Salva i byte come allegato di (entita, entita_id). `nome` è il nome originale (per l'estensione e la visualizzazione).
    pub fn aggiungi_allegato_bytes(&self, cond: i64, entita: &str, entita_id: i64, tipo: &str, nome: &str, dati: &[u8], note: &str, origine: &str) -> Result<i64> {
        if !TIPI_ALLEGATO.contains(&tipo) {
            bail!("Tipo di allegato non valido");
        }
        if dati.is_empty() {
            bail!("Il file è vuoto");
        }
        if dati.len() as u64 > MAX_BYTE {
            bail!("Il file supera i {} MB consentiti", MAX_BYTE / 1024 / 1024);
        }
        let Some(ext) = formato(dati) else {
            bail!("Formato non supportato: sono ammessi PDF e immagini ({})", ESTENSIONI.join(", "));
        };
        let base = Path::new(nome).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "allegato".into());
        let nome_finale = format!("{}.{}", nome_sicuro(&base), ext);
        let cartella = self.cartella_allegati(cond)?;
        let stamp = chrono::Local::now().format("%Y%m%d%H%M%S%3f");
        let dest = cartella.join(format!("{stamp}_{nome_finale}"));
        std::fs::write(&dest, dati).with_context(|| format!("impossibile salvare {}", dest.display()))?;
        let r = self.atomico(|db| {
            db.conn.execute(
                "INSERT INTO allegato(condominio_id,entita,entita_id,tipo,nome_file,percorso,dimensione,note,origine,creato_il)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![cond, entita, entita_id, tipo, nome_finale, dest.to_string_lossy(), dati.len() as i64, note, origine, chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()],
            )?;
            Ok(db.conn.last_insert_rowid())
        });
        if r.is_err() {
            let _ = std::fs::remove_file(&dest);
        }
        r
    }

    pub fn aggiungi_allegato_file(&self, cond: i64, entita: &str, entita_id: i64, tipo: &str, sorgente: &Path, note: &str) -> Result<i64> {
        let meta = std::fs::metadata(sorgente).with_context(|| format!("File non trovato: {}", sorgente.display()))?;
        if meta.len() > MAX_BYTE {
            bail!("Il file supera i {} MB consentiti", MAX_BYTE / 1024 / 1024);
        }
        let dati = std::fs::read(sorgente)?;
        let nome = sorgente.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.aggiungi_allegato_bytes(cond, entita, entita_id, tipo, &nome, &dati, note, "file")
    }

    pub fn elenco_allegati(&self, cond: i64, entita: &str, entita_id: i64) -> Result<Vec<Allegato>> {
        let mut st = self.conn.prepare(&format!("{SEL} WHERE condominio_id=?1 AND entita=?2 AND entita_id=?3 ORDER BY id"))?;
        let v = st.query_map(params![cond, entita, entita_id], riga)?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Tutti gli allegati del condominio, i più recenti per primi (filtro facoltativo per tipo).
    pub fn tutti_allegati(&self, cond: i64, tipo: Option<&str>) -> Result<Vec<Allegato>> {
        let mut st = self.conn.prepare(&format!("{SEL} WHERE condominio_id=?1 AND (?2 IS NULL OR tipo=?2) ORDER BY id DESC"))?;
        let v = st.query_map(params![cond, tipo], riga)?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Numero di allegati per ciascun elemento dell'entità indicata: (entita_id → quanti).
    pub fn conta_allegati(&self, cond: i64, entita: &str) -> Result<std::collections::HashMap<i64, i64>> {
        let mut st = self.conn.prepare("SELECT entita_id, COUNT(*) FROM allegato WHERE condominio_id=?1 AND entita=?2 GROUP BY entita_id")?;
        let v = st.query_map(params![cond, entita], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<std::result::Result<std::collections::HashMap<_, _>, _>>()?;
        Ok(v)
    }

    pub fn allegato(&self, id: i64) -> Result<Allegato> {
        let mut st = self.conn.prepare(&format!("{SEL} WHERE id=?1"))?;
        st.query_row(params![id], riga).map_err(|_| anyhow!("Allegato non trovato"))
    }

    pub fn modifica_allegato(&self, id: i64, tipo: &str, note: &str) -> Result<()> {
        if !TIPI_ALLEGATO.contains(&tipo) {
            bail!("Tipo di allegato non valido");
        }
        self.conn.execute("UPDATE allegato SET tipo=?2, note=?3 WHERE id=?1", params![id, tipo, note])?;
        Ok(())
    }

    pub fn elimina_allegato(&self, id: i64) -> Result<()> {
        let a = self.allegato(id)?;
        self.conn.execute("DELETE FROM allegato WHERE id=?1", params![id])?;
        let _ = std::fs::remove_file(&a.percorso);
        Ok(())
    }

    /// Versamenti F24 delle ritenute registrati: (id, data, codice tributo, importo).
    pub fn elenco_versamenti_f24(&self, cond: i64) -> Result<Vec<(i64, String, String, i64)>> {
        let mut st = self.conn.prepare("SELECT id,data,codice_tributo,importo_cents FROM versamento_ritenute WHERE condominio_id=?1 ORDER BY data DESC, id DESC")?;
        let v = st.query_map(params![cond], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Descrizione leggibile della registrazione a cui è collegato l'allegato.
    pub fn descrivi_collegamento(&self, a: &Allegato) -> String {
        let r: Option<String> = match a.entita.as_str() {
            "fattura" => self.conn.query_row("SELECT f.numero||' del '||f.data||' – '||o.ragione_sociale FROM fattura f JOIN fornitore o ON o.id=f.fornitore_id WHERE f.id=?1", params![a.entita_id], |r| r.get(0)).ok().map(|s: String| format!("Fattura {s}")),
            "f24" => self.conn.query_row("SELECT 'Versamento F24 del '||data||' – cod. '||codice_tributo FROM versamento_ritenute WHERE id=?1", params![a.entita_id], |r| r.get(0)).ok(),
            "incasso" => self.conn.query_row("SELECT 'Incasso del '||data FROM incasso WHERE id=?1", params![a.entita_id], |r| r.get(0)).ok(),
            "movimento" => self.conn.query_row("SELECT 'Movimento del '||data||' – '||descrizione FROM movimento_gestione WHERE id=?1", params![a.entita_id], |r| r.get(0)).ok(),
            _ => None,
        };
        r.unwrap_or_else(|| "(registrazione eliminata)".into())
    }
}

const SEL: &str = "SELECT id,condominio_id,entita,entita_id,tipo,nome_file,percorso,dimensione,note,origine,creato_il FROM allegato";

fn riga(r: &rusqlite::Row) -> rusqlite::Result<Allegato> {
    Ok(Allegato { id: r.get(0)?, condominio_id: r.get(1)?, entita: r.get(2)?, entita_id: r.get(3)?, tipo: r.get(4)?, nome_file: r.get(5)?, percorso: r.get(6)?, dimensione: r.get(7)?, note: r.get(8)?, origine: r.get(9)?, creato_il: r.get(10)? })
}

// ---------------------------------------------------------------- scanner

/// Esito dell'acquisizione da scanner.
pub enum Scansione {
    /// Immagine acquisita: (byte, nome suggerito).
    Immagine(Vec<u8>, String),
    /// L'utente ha annullato.
    Annullata,
}

/// Acquisisce una pagina dallo scanner: WIA su Windows, SANE (`scanimage`) su Linux e macOS.
pub fn scansiona() -> Result<Scansione> {
    let tmp = std::env::temp_dir().join(format!("amministrabile_scan_{}.png", chrono::Local::now().format("%Y%m%d%H%M%S%3f")));
    let _ = std::fs::remove_file(&tmp);
    #[cfg(windows)]
    {
        let script = format!(
            "$ErrorActionPreference='Stop'; $d=New-Object -ComObject WIA.CommonDialog; \
             $i=$d.ShowAcquireImage(1,1,0,'{{B96B3CAF-0728-11D3-9D7B-0000F81EF32E}}',$false,$true,$false); \
             if($i -ne $null){{ $i.SaveFile('{}') }}",
            tmp.display()
        );
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &script]).output().context("impossibile avviare PowerShell")?;
        if !out.status.success() {
            let e = String::from_utf8_lossy(&out.stderr);
            if e.contains("0x80210015") || e.contains("0x80210064") || e.to_lowercase().contains("device") {
                bail!("Nessuno scanner disponibile: collega e accendi lo scanner, poi riprova.");
            }
            bail!("Scansione non riuscita: {}", e.trim());
        }
    }
    #[cfg(not(windows))]
    {
        let elenco = std::process::Command::new("scanimage").arg("-L").output().map_err(|_| {
            if cfg!(target_os = "macos") {
                anyhow!("Su macOS scansiona con «Cattura Immagine» (si apre dal menu Allega › Apri Cattura Immagine), salva il file e usa «Allega file».")
            } else {
                anyhow!("Per scansionare serve SANE: installa «sane-utils» (sudo apt install sane-utils) oppure scansiona con un altro programma e usa «Allega file».")
            }
        })?;
        let testo = String::from_utf8_lossy(&elenco.stdout).to_string();
        let dispositivo = testo.lines().find_map(|l| l.strip_prefix("device `").and_then(|r| r.split('\'').next()).map(|s| s.to_string()));
        let Some(dev) = dispositivo else { bail!("Nessuno scanner trovato: controlla che sia acceso e collegato.") };
        let out = std::process::Command::new("scanimage").args(["-d", &dev, "--format=png", "--mode", "Color", "--resolution", "200"]).output().context("impossibile avviare scanimage")?;
        if !out.status.success() || out.stdout.is_empty() {
            bail!("Scansione non riuscita: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        std::fs::write(&tmp, &out.stdout)?;
    }
    if !tmp.is_file() {
        return Ok(Scansione::Annullata);
    }
    let dati = std::fs::read(&tmp)?;
    let _ = std::fs::remove_file(&tmp);
    if dati.is_empty() {
        return Ok(Scansione::Annullata);
    }
    Ok(Scansione::Immagine(dati, format!("scansione_{}.png", chrono::Local::now().format("%Y%m%d_%H%M%S"))))
}

// ---------------------------------------------------------------- PDF da pagine scansionate

/// Riunisce le pagine scansionate (PNG o JPEG) in un unico PDF A4: ogni pagina è ridimensionata
/// per stare nel foglio, centrata, e compressa in JPEG.
pub fn pdf_da_immagini(pagine: &[Vec<u8>]) -> Result<Vec<u8>> {
    if pagine.is_empty() {
        bail!("Nessuna pagina da inserire nel PDF");
    }
    const A4_L: f64 = 595.0;
    const A4_H: f64 = 842.0;
    const MARGINE: f64 = 10.0;
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offset: Vec<usize> = vec![]; // posizione di ogni oggetto (numerati da 1)
    let mut scrivi = |out: &mut Vec<u8>, contenuto: &[u8]| {
        offset.push(out.len());
        out.extend_from_slice(contenuto);
    };
    let n = pagine.len();
    // oggetti: 1 catalogo, 2 elenco pagine, poi per ogni pagina: pagina, contenuto, immagine
    scrivi(&mut out, b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    let figli: String = (0..n).map(|i| format!("{} 0 R", 3 + i * 3)).collect::<Vec<_>>().join(" ");
    scrivi(&mut out, format!("2 0 obj\n<< /Type /Pages /Kids [{figli}] /Count {n} >>\nendobj\n").as_bytes());
    for (i, dati) in pagine.iter().enumerate() {
        let img = image::load_from_memory(dati).map_err(|e| anyhow!("Pagina {} non leggibile: {e}", i + 1))?.to_rgb8();
        let (w, h) = (img.width(), img.height());
        let mut jpg: Vec<u8> = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82).encode(img.as_raw(), w, h, image::ExtendedColorType::Rgb8).map_err(|e| anyhow!("Compressione non riuscita: {e}"))?;
        let scala = ((A4_L - 2.0 * MARGINE) / w as f64).min((A4_H - 2.0 * MARGINE) / h as f64);
        let (pw, ph) = (w as f64 * scala, h as f64 * scala);
        let (x, y) = ((A4_L - pw) / 2.0, (A4_H - ph) / 2.0);
        let (id_pag, id_cont, id_img) = (3 + i * 3, 4 + i * 3, 5 + i * 3);
        scrivi(&mut out, format!("{id_pag} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {A4_L} {A4_H}] /Resources << /XObject << /Im0 {id_img} 0 R >> >> /Contents {id_cont} 0 R >>\nendobj\n").as_bytes());
        let flusso = format!("q {pw:.2} 0 0 {ph:.2} {x:.2} {y:.2} cm /Im0 Do Q");
        scrivi(&mut out, format!("{id_cont} 0 obj\n<< /Length {} >>\nstream\n{flusso}\nendstream\nendobj\n", flusso.len()).as_bytes());
        let mut oggetto = format!("{id_img} 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpg.len()).into_bytes();
        oggetto.extend_from_slice(&jpg);
        oggetto.extend_from_slice(b"\nendstream\nendobj\n");
        scrivi(&mut out, &oggetto);
    }
    let xref = out.len();
    let totale = offset.len() + 1;
    out.extend_from_slice(format!("xref\n0 {totale}\n0000000000 65535 f \n").as_bytes());
    for o in &offset {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {totale} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
    Ok(out)
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn riconosce_i_formati() {
        assert_eq!(formato(b"%PDF-1.7 ..."), Some("pdf"));
        assert_eq!(formato(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some("jpg"));
        assert_eq!(formato(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A]), Some("png"));
        assert_eq!(formato(b"MZ\x90\x00 eseguibile"), None);
        assert_eq!(formato(b"#!/bin/sh"), None);
    }
}

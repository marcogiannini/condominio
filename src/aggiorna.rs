//! Aggiornamento del programma: controlla le release su GitHub, scarica il pacchetto adatto
//! al sistema e lo applica. Non parte mai da solo: lo avvia l'utente con un pulsante, dopo
//! aver letto le novità.

use anyhow::{anyhow, bail, Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const REPO: &str = "marcogiannini/condominio";

#[derive(Clone, Debug)]
pub struct Pacchetto {
    pub nome: String,
    pub url: String,
    pub byte: u64,
}

#[derive(Clone, Debug)]
pub struct Versione {
    pub numero: u32,
    pub tag: String,
    pub note: String,
    pub pacchetti: Vec<Pacchetto>,
}

#[derive(Clone, Debug)]
pub struct Novita {
    /// Release più recente.
    pub ultima: Versione,
    /// Note di tutte le release successive a quella installata, dalla più recente.
    pub elenco: Vec<Versione>,
}

/// Estrae il numero di release da «1.0.21», «v1.0.21» o «Amministrabile 1.0.21».
pub fn numero_versione(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches(|c: char| !c.is_ascii_digit());
    let t = t.split_whitespace().next()?;
    if t.matches('.').count() < 2 {
        return None;
    }
    t.rsplit('.').next()?.parse().ok()
}

/// Numero della versione in uso; `None` per le compilazioni locali (nessun controllo).
pub fn versione_corrente() -> Option<u32> {
    if let Ok(v) = std::env::var("CASACOMUNE_VERSIONE_SIMULATA") {
        return numero_versione(&v);
    }
    option_env!("CASACOMUNE_VERSIONE").and_then(numero_versione)
}

fn agente() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout_read(std::time::Duration::from_secs(30))
        .user_agent("Amministrabile-aggiornamenti")
        .build()
}

pub fn leggi_release(json: &str) -> Result<Vec<Versione>> {
    let v: serde_json::Value = serde_json::from_str(json)?;
    let mut out = vec![];
    for r in v.as_array().ok_or_else(|| anyhow!("risposta inattesa"))? {
        if r["draft"].as_bool().unwrap_or(false) || r["prerelease"].as_bool().unwrap_or(false) {
            continue;
        }
        let tag = r["tag_name"].as_str().unwrap_or("").to_string();
        let Some(numero) = numero_versione(&tag) else { continue };
        let pacchetti = r["assets"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        Some(Pacchetto { nome: x["name"].as_str()?.to_string(), url: x["browser_download_url"].as_str()?.to_string(), byte: x["size"].as_u64().unwrap_or(0) })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(Versione { numero, tag, note: r["body"].as_str().unwrap_or("").to_string(), pacchetti });
    }
    out.sort_by(|a, b| b.numero.cmp(&a.numero));
    Ok(out)
}

/// Dalle release pubblicate, le novità rispetto alla versione `corrente`.
pub fn novita_dopo(release: Vec<Versione>, corrente: u32) -> Option<Novita> {
    let elenco: Vec<Versione> = release.into_iter().filter(|r| r.numero > corrente).collect();
    let ultima = elenco.first()?.clone();
    Some(Novita { ultima, elenco })
}

/// Interroga GitHub. `Ok(None)` = il programma è già aggiornato (o è una compilazione locale).
pub fn controlla() -> Result<Option<Novita>> {
    let Some(corrente) = versione_corrente() else { return Ok(None) };
    let url = std::env::var("CASACOMUNE_URL_RELEASE").unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases?per_page=30"));
    let corpo = agente().get(&url).set("Accept", "application/vnd.github+json").call().context("GitHub non raggiungibile")?.into_string()?;
    Ok(novita_dopo(leggi_release(&corpo)?, corrente))
}

/// Come è installato il programma: decide quale pacchetto scaricare e come applicarlo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installazione {
    WindowsInstallato,
    WindowsPortatile,
    AppImage,
    MacOs,
    Altro,
}

pub fn installazione() -> Installazione {
    let portatile = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("portable.txt").exists() || d.join("dati").is_dir()))
        .unwrap_or(false);
    if cfg!(windows) {
        if portatile { Installazione::WindowsPortatile } else { Installazione::WindowsInstallato }
    } else if cfg!(target_os = "macos") {
        Installazione::MacOs
    } else if std::env::var_os("APPIMAGE").is_some() {
        Installazione::AppImage
    } else {
        Installazione::Altro
    }
}

pub fn scegli_pacchetto(v: &Versione, inst: Installazione) -> Option<&Pacchetto> {
    let cerca = |fine: &str| v.pacchetti.iter().find(|p| p.nome.ends_with(fine));
    match inst {
        Installazione::WindowsInstallato => cerca("Setup.exe"),
        Installazione::WindowsPortatile => cerca("Portatile.zip"),
        Installazione::AppImage => cerca(".AppImage"),
        Installazione::MacOs => cerca(".dmg"),
        Installazione::Altro => None,
    }
}

pub fn descrizione(inst: Installazione) -> &'static str {
    match inst {
        Installazione::WindowsInstallato => "Verrà scaricato il programma di installazione, che si avvia da solo: i tuoi dati non vengono toccati.",
        Installazione::WindowsPortatile => "Verrà sostituito il programma nella cartella portatile; la cartella «dati» resta com'è.",
        Installazione::AppImage => "Verrà sostituito il file AppImage in uso; i tuoi dati non vengono toccati.",
        Installazione::MacOs => "Verrà scaricata l'immagine disco: aprila e trascina Amministrabile in Applicazioni.",
        Installazione::Altro => "Per questa installazione apri la pagina della release e scarica il pacchetto adatto.",
    }
}

pub fn pagina_release(v: &Versione) -> String {
    format!("https://github.com/{REPO}/releases/tag/{}", v.tag)
}

/// Stato di un aggiornamento in corso, condiviso con il thread che scarica.
#[derive(Clone, Debug, Default)]
pub struct Avanzamento {
    pub scaricati: u64,
    pub totale: u64,
    pub fine: Option<Esito>,
}

#[derive(Clone, Debug)]
pub enum Esito {
    /// Aggiornamento applicato: il programma deve riavviarsi.
    Riavvia,
    /// Pacchetto pronto, ma l'ultimo passo spetta all'utente (messaggio da mostrare).
    Manuale(String),
    Errore(String),
}

fn scarica(url: &str, dest: &Path, stato: &Arc<Mutex<Avanzamento>>) -> Result<()> {
    let r = agente().get(url).call().context("download non riuscito")?;
    if let Some(n) = r.header("Content-Length").and_then(|s| s.parse::<u64>().ok()) {
        stato.lock().unwrap().totale = n;
    }
    let mut lettore = r.into_reader();
    let mut f = std::fs::File::create(dest).with_context(|| format!("impossibile scrivere {}", dest.display()))?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = lettore.read(&mut buf)?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])?;
        stato.lock().unwrap().scaricati += n as u64;
    }
    f.flush()?;
    Ok(())
}

fn cartella_scarico() -> PathBuf {
    directories::UserDirs::new().and_then(|d| d.download_dir().map(|p| p.to_path_buf())).unwrap_or_else(std::env::temp_dir)
}

/// Scarica e applica l'aggiornamento (da eseguire in un thread).
pub fn applica(v: &Versione, inst: Installazione, stato: &Arc<Mutex<Avanzamento>>) -> Result<Esito> {
    let Some(p) = scegli_pacchetto(v, inst) else {
        opener::open(pagina_release(v)).ok();
        return Ok(Esito::Manuale("Ho aperto la pagina della release nel browser: scarica da lì il pacchetto adatto al tuo sistema.".into()));
    };
    {
        let mut s = stato.lock().unwrap();
        s.totale = p.byte;
        s.scaricati = 0;
    }
    match inst {
        Installazione::WindowsInstallato => {
            let dest = std::env::temp_dir().join(&p.nome);
            scarica(&p.url, &dest, stato)?;
            std::process::Command::new(&dest).spawn().context("impossibile avviare l'installer")?;
            Ok(Esito::Riavvia)
        }
        Installazione::WindowsPortatile => {
            let zip_path = std::env::temp_dir().join(&p.nome);
            scarica(&p.url, &zip_path, stato)?;
            let exe = std::env::current_exe()?;
            let nuovo = exe.with_extension("exe.nuovo");
            {
                let mut arc = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
                let mut trovato = false;
                for i in 0..arc.len() {
                    let mut e = arc.by_index(i)?;
                    let nome = e.name().to_lowercase();
                    if nome.ends_with("amministrabile.exe") {
                        let mut out = std::fs::File::create(&nuovo)?;
                        std::io::copy(&mut e, &mut out)?;
                        trovato = true;
                        break;
                    }
                }
                if !trovato {
                    bail!("il pacchetto non contiene amministrabile.exe");
                }
            }
            let vecchio = exe.with_extension("exe.vecchio");
            let _ = std::fs::remove_file(&vecchio);
            std::fs::rename(&exe, &vecchio).context("impossibile spostare il programma in uso")?;
            if let Err(e) = std::fs::rename(&nuovo, &exe) {
                let _ = std::fs::rename(&vecchio, &exe);
                return Err(e.into());
            }
            std::process::Command::new(&exe).spawn().context("impossibile riavviare")?;
            Ok(Esito::Riavvia)
        }
        Installazione::AppImage => {
            let attuale = PathBuf::from(std::env::var_os("APPIMAGE").ok_or_else(|| anyhow!("APPIMAGE non impostata"))?);
            let nuovo = attuale.with_extension("AppImage.nuovo");
            scarica(&p.url, &nuovo, stato)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&nuovo, std::fs::Permissions::from_mode(0o755))?;
            }
            std::fs::rename(&nuovo, &attuale).context("impossibile sostituire l'AppImage (cartella protetta?)")?;
            std::process::Command::new(&attuale).spawn().context("impossibile riavviare")?;
            Ok(Esito::Riavvia)
        }
        Installazione::MacOs => {
            let dest = cartella_scarico().join(&p.nome);
            scarica(&p.url, &dest, stato)?;
            opener::open(&dest).ok();
            Ok(Esito::Manuale(format!("Scaricato in {}. Trascina Amministrabile in Applicazioni (sostituendo la vecchia) e riavvialo.", dest.display())))
        }
        Installazione::Altro => unreachable!(),
    }
}

/// Elimina i resti di un aggiornamento precedente (Windows portatile).
pub fn pulizia() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("exe.vecchio"));
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn numeri_di_versione() {
        assert_eq!(numero_versione("v1.0.21"), Some(21));
        assert_eq!(numero_versione("1.0.5"), Some(5));
        assert_eq!(numero_versione("Amministrabile v1.0.9"), Some(9));
        assert_eq!(numero_versione("0.1"), None);
        assert_eq!(numero_versione("ultima-versione"), None);
    }

    #[test]
    fn novita_e_pacchetti() {
        let json = r#"[
          {"tag_name":"v1.0.20","body":"- vecchia","assets":[]},
          {"tag_name":"v1.0.22","body":"- B","assets":[{"name":"Amministrabile_Setup.exe","browser_download_url":"https://x/s.exe","size":10},{"name":"Amministrabile-x86_64.AppImage","browser_download_url":"https://x/a","size":20}]},
          {"tag_name":"v1.0.21","body":"- A","assets":[]},
          {"tag_name":"v1.0.23","draft":true,"body":"bozza","assets":[]},
          {"tag_name":"ultima-versione","body":"x","assets":[]}
        ]"#;
        let n = novita_dopo(leggi_release(json).unwrap(), 20).unwrap();
        assert_eq!(n.ultima.numero, 22);
        assert_eq!(n.elenco.iter().map(|v| v.numero).collect::<Vec<_>>(), vec![22, 21]);
        assert_eq!(scegli_pacchetto(&n.ultima, Installazione::WindowsInstallato).unwrap().url, "https://x/s.exe");
        assert!(scegli_pacchetto(&n.ultima, Installazione::MacOs).is_none());
        assert!(novita_dopo(leggi_release(json).unwrap(), 22).is_none());
    }
}

use super::*;
use crate::bacheca::ConfigSmtp;

#[derive(Default)]
pub struct Stato {
    smtp: Option<ConfigSmtp>,
    porta: String,
    conferma_elimina: bool,
    studio: Option<String>,
}


pub fn mostra(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    titolo(ui, "Impostazioni e Backup");

    ui.label(RichText::new("Dimensione dei caratteri").strong().family(tema::grassetto_famiglia()));
    ui.horizontal(|ui| {
        let mut z = ui.ctx().zoom_factor();
        let prima = z;
        ui.label("Zoom dell'interfaccia");
        ui.add(egui::Slider::new(&mut z, tema::ZOOM_MIN..=tema::ZOOM_MAX).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(|t| t.trim().trim_end_matches('%').parse::<f64>().ok().map(|v| v / 100.0)));
        if (z - prima).abs() > 0.001 {
            ui.ctx().set_zoom_factor(z);
        }
        for (nome, v) in [("Normale", 1.0), ("Grande", 1.15), ("Molto grande", 1.3)] {
            if ui.selectable_label((ui.ctx().zoom_factor() - v).abs() < 0.01, nome).clicked() {
                ui.ctx().set_zoom_factor(v);
            }
        }
    });
    ui.label(RichText::new("Puoi anche usare Ctrl + e Ctrl − (Cmd su Mac). Il valore viene ricordato.").small());
    ui.separator();

    ui.label(RichText::new("Studio / amministratore").strong().family(tema::grassetto_famiglia()));
    let studio = st.studio.get_or_insert_with(|| c.db.leggi_imp("studio"));
    ui.horizontal(|ui| {
        ui.label("Nome mostrato nell'Agenda");
        ui.add(egui::TextEdit::singleline(studio).desired_width(320.0));
        if elenco::primario(ui, "Salva") {
            let r = c.db.imposta("studio", studio.trim());
            c.esito(r, "Nome dello studio salvato");
        }
    });
    ui.separator();

    ui.label(RichText::new("Dati").strong().family(tema::grassetto_famiglia()));
    if let Some(p) = &c.db.percorso {
        ui.label(format!("Database: {}", p.display()));
    }
    ui.label(format!("Archivio documenti: {}", c.db.archivio_dir.display()));
    ui.horizontal(|ui| {
        if elenco::primario(ui, "Crea backup del database…") {
            let nome = format!("condominio_backup_{}.db", oggi_iso());
            if let Some(dest) = rfd::FileDialog::new().set_file_name(&nome).save_file() {
                let r = c.db.backup(&dest);
                c.esito(r, "Backup creato");
            }
        }
    });
    ui.label(RichText::new("Per un backup completo copia anche la cartella dell'archivio documenti.").small());

    ui.separator();
    ui.label(RichText::new("Server e-mail (SMTP) per le comunicazioni").strong().family(tema::grassetto_famiglia()));
    if st.smtp.is_none() {
        let cfg = c.db.carica_smtp();
        st.porta = cfg.porta.to_string();
        st.smtp = Some(cfg);
    }
    if let Some(cfg) = &mut st.smtp {
        egui::Grid::new("g_smtp").num_columns(2).show(ui, |ui| {
            campo(ui, "Server (host)", &mut cfg.host);
            campo(ui, "Porta", &mut st.porta);
            campo(ui, "Utente", &mut cfg.utente);
            ui.label("Password");
            ui.add(egui::TextEdit::singleline(&mut cfg.password).password(true).desired_width(240.0));
            ui.end_row();
            campo(ui, "Mittente (es. Nome <a@b.it>)", &mut cfg.mittente);
            ui.label("Connessione");
            ui.checkbox(&mut cfg.starttls, "STARTTLS (porta 587); disattiva per TLS diretto (porta 465)");
            ui.end_row();
        });
        if elenco::primario(ui, "Salva impostazioni e-mail") {
            match st.porta.trim().parse::<u16>() {
                Ok(p) => {
                    cfg.porta = p;
                    let r = c.db.salva_smtp(cfg);
                    c.esito(r, "Impostazioni e-mail salvate");
                }
                Err(_) => c.errore("Porta non valida"),
            }
        }
        ui.label(RichText::new("La password è memorizzata nel database locale: proteggi il file e i backup.").small());
    }

    ui.separator();
    ui.label(RichText::new("Zona pericolosa").strong().family(tema::grassetto_famiglia()).color(ROSSO));
    ui.checkbox(&mut st.conferma_elimina, "Voglio eliminare il condominio selezionato con tutti i suoi dati");
    ui.add_enabled_ui(st.conferma_elimina, |ui| {
        if ui.button(RichText::new(format!("Elimina «{}»", c.cond_nome)).color(ROSSO)).clicked() {
            c.chiedi(&format!("Eliminare definitivamente il condominio «{}» e tutti i suoi dati? Fai prima un backup.", c.cond_nome), Azione::EliminaCondominio(c.cond));
            st.conferma_elimina = false;
        }
    });
}

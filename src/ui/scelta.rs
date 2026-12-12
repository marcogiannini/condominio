//! Scelta del condominio: un riquadro per ogni condominio, con i dati principali.

use super::*;
use egui::{vec2, Align2, FontId, Sense, Stroke};

struct Dati {
    id: i64,
    nome: String,
    indirizzo: String,
    unita: usize,
    esercizio: String,
    da_incassare: Cents,
}

#[derive(Default)]
pub struct Stato {
    dati: Cache<Vec<Dati>>,
}

pub fn mostra(c: &mut Ctx, st: &mut Stato, ui: &mut Ui) {
    let p = pal();
    let db = c.db;
    let dati = st.dati.get(*c.rev, "", || {
        db.elenco_condomini()
            .unwrap_or_default()
            .into_iter()
            .map(|k| {
                let esercizio = db
                    .elenco_esercizi(k.id)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|e| e.stato == "aperto")
                    .map(|e| format!("Esercizio {}", e.nome))
                    .unwrap_or_else(|| "nessun esercizio aperto".to_string());
                Dati {
                    id: k.id,
                    indirizzo: [k.indirizzo.as_str(), k.citta.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
                    unita: db.elenco_unita(k.id).map(|u| u.len()).unwrap_or(0),
                    da_incassare: db.situazione_gestione(k.id).map(|s| s.crediti_condomini).unwrap_or(0),
                    esercizio,
                    nome: k.nome,
                }
            })
            .collect()
    });
    ui.add_space(6.0);
    ui.label(RichText::new("Scegli il condominio").strong().family(tema::grassetto_famiglia()).size(22.0));
    ui.label(RichText::new("Seleziona quello su cui lavorare: tutte le altre schermate si riferiranno a lui.").color(p.muto));
    ui.add_space(14.0);

    let colonne = 3.0;
    let gap = 16.0;
    let larg = ((ui.available_width() - gap * (colonne - 1.0) - 8.0) / colonne).max(220.0);
    let mut scelto = None;
    let mut nuovo = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for d in dati.iter() {
            let (r, risp) = ui.allocate_exact_size(vec2(larg, 150.0), Sense::click());
            let attivo = d.id == c.cond;
            let pt = ui.painter();
            let sfondo = if risp.hovered() { p.hover } else { p.pannello };
            pt.rect_filled(r, 16.0, sfondo);
            pt.rect_stroke(r, 16.0, Stroke::new(2.0_f32, if attivo { p.accento } else { p.bordo }));
            let clip = pt.with_clip_rect(r.shrink(4.0));
            clip.text(r.left_top() + vec2(18.0, 26.0), Align2::LEFT_CENTER, &d.nome, FontId::proportional(16.5), p.testo);
            clip.text(r.left_top() + vec2(18.5, 26.0), Align2::LEFT_CENTER, &d.nome, FontId::proportional(16.5), p.testo);
            if attivo {
                clip.text(r.right_top() + vec2(-14.0, 14.0), Align2::RIGHT_CENTER, "● selezionato", FontId::proportional(11.5), p.sel_fg);
            }
            clip.text(r.left_top() + vec2(18.0, 50.0), Align2::LEFT_CENTER, &d.indirizzo, FontId::proportional(13.0), p.muto);
            pt.line_segment([r.left_top() + vec2(18.0, 72.0), r.right_top() + vec2(-18.0, 72.0)], Stroke::new(1.0_f32, p.bordo));
            clip.text(r.left_top() + vec2(18.0, 94.0), Align2::LEFT_CENTER, format!("{} unità · {}", d.unita, d.esercizio), FontId::proportional(13.0), p.muto);
            clip.text(r.left_top() + vec2(18.0, 122.0), Align2::LEFT_CENTER, "Da incassare", FontId::proportional(13.0), p.muto);
            let col = if d.da_incassare > 0 { p.rosso } else { p.verde };
            clip.text(r.right_top() + vec2(-18.0, 122.0), Align2::RIGHT_CENTER, format_eur(d.da_incassare), FontId::proportional(14.5), col);
            if risp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                scelto = Some(d.id);
            }
        }
        let (r, risp) = ui.allocate_exact_size(vec2(larg, 150.0), Sense::click());
        let pt = ui.painter();
        if risp.hovered() {
            pt.rect_filled(r, 16.0, p.hover);
        }
        // contorno tratteggiato
        let tratto = Stroke::new(2.0_f32, p.bordo2);
        pt.add(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], tratto, 8.0, 6.0));
        pt.text(r.center(), Align2::CENTER_CENTER, "+ Nuovo condominio", FontId::proportional(14.5), p.sel_fg);
        if risp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            nuovo = true;
        }
    });
    if let Some(id) = scelto {
        *c.app = Some(AzioneApp::ApriScheda(id));
    } else if nuovo {
        *c.app = Some(AzioneApp::Nuovo);
    }
}

//! Allegati contabili: salvataggio di PDF e immagini, controllo del formato, conteggi ed eliminazione.

use condominio::anagrafica::*;
use condominio::Db;

fn pdf() -> Vec<u8> {
    let mut v = b"%PDF-1.4\n".to_vec();
    v.extend_from_slice(&[0u8; 200]);
    v
}

fn png() -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    v.extend_from_slice(&[1u8; 64]);
    v
}

#[test]
fn allega_elenca_e_elimina() {
    let db = Db::in_memoria().unwrap();
    let cond = db.salva_condominio(&Condominio { nome: "Aurora".into(), ..Default::default() }).unwrap();

    let a = db.aggiungi_allegato_bytes(cond, "fattura", 7, "fattura", "Fattura idraulico.pdf", &pdf(), "originale", "file").unwrap();
    let b = db.aggiungi_allegato_bytes(cond, "fattura", 7, "ricevuta", "bonifico.jpeg", &png(), "", "scanner").unwrap();
    db.aggiungi_allegato_bytes(cond, "f24", 3, "f24", "f24 aprile.pdf", &pdf(), "", "file").unwrap();

    let su_fattura = db.elenco_allegati(cond, "fattura", 7).unwrap();
    assert_eq!(su_fattura.len(), 2);
    // l'estensione si ricava dal contenuto, non dal nome dichiarato
    assert!(su_fattura[1].nome_file.ends_with(".png"));
    assert_eq!(su_fattura[1].origine, "scanner");
    assert!(std::path::Path::new(&su_fattura[0].percorso).is_file());

    assert_eq!(db.conta_allegati(cond, "fattura").unwrap().get(&7), Some(&2));
    assert_eq!(db.tutti_allegati(cond, Some("f24")).unwrap().len(), 1);
    assert_eq!(db.tutti_allegati(cond, None).unwrap().len(), 3);

    let percorso = su_fattura[0].percorso.clone();
    db.elimina_allegato(a).unwrap();
    assert!(!std::path::Path::new(&percorso).exists());
    assert_eq!(db.elenco_allegati(cond, "fattura", 7).unwrap().len(), 1);
    db.modifica_allegato(b, "altro", "nota").unwrap();
    assert_eq!(db.allegato(b).unwrap().tipo, "altro");
}

#[test]
fn rifiuta_file_non_validi() {
    let db = Db::in_memoria().unwrap();
    let cond = db.salva_condominio(&Condominio { nome: "Aurora".into(), ..Default::default() }).unwrap();
    // un eseguibile rinominato in .pdf non passa
    assert!(db.aggiungi_allegato_bytes(cond, "fattura", 1, "fattura", "virus.pdf", b"MZ\x90\x00 programma", "", "file").is_err());
    assert!(db.aggiungi_allegato_bytes(cond, "fattura", 1, "fattura", "vuoto.pdf", b"", "", "file").is_err());
    assert!(db.aggiungi_allegato_bytes(cond, "fattura", 1, "sconosciuto", "a.pdf", &pdf(), "", "file").is_err());
    assert!(db.elenco_allegati(cond, "fattura", 1).unwrap().is_empty());
}

#[test]
fn pagine_scansionate_in_un_solo_pdf() {
    // due pagine PNG vere (generate al volo) -> un PDF a due pagine
    let mut pagine = vec![];
    for colore in [[200u8, 30, 30], [30, 30, 200]] {
        let img = image::RgbImage::from_fn(60, 80, |_, _| image::Rgb(colore));
        let mut v = std::io::Cursor::new(vec![]);
        img.write_to(&mut v, image::ImageFormat::Png).unwrap();
        pagine.push(v.into_inner());
    }
    let pdf = condominio::allegati::pdf_da_immagini(&pagine).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF\n"));
    let testo = String::from_utf8_lossy(&pdf);
    assert_eq!(testo.matches("/Type /Page ").count(), 2);
    assert!(testo.contains("/Count 2"));
    assert_eq!(condominio::allegati::formato(&pdf), Some("pdf"));
    assert!(condominio::allegati::pdf_da_immagini(&[]).is_err());
    assert!(condominio::allegati::pdf_da_immagini(&[b"non un'immagine".to_vec()]).is_err());
    std::fs::write(std::env::temp_dir().join("prova_scansione.pdf"), &pdf).unwrap();
}

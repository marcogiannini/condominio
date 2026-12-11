// Incorpora l'icona nell'eseguibile Windows (Esplora risorse, barra delle applicazioni).
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/condominio.ico");
        res.set("ProductName", "CasaComune");
        res.set("FileDescription", "CasaComune – gestione condominio");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icona Windows non incorporata: {e}");
        }
    }
}

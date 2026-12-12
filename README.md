# Amministrabile

Gestionale condominiale **nativo** scritto in Rust (interfaccia egui, database SQLite incorporato).
Nessun server, nessuna installazione: i dati restano sul computer dell'amministratore.
Per le funzioni di base si è fatto riferimento a [kondomanager-free](https://github.com/vince844/kondomanager-free).

## Modello di lavoro

Si lavora **per esercizio**, senza partita doppia: preventivo → rate → incassi/pagamenti (movimenti di gestione) →
consuntivo → conguaglio.

| Area | Funzioni |
|---|---|
| Anagrafiche | Persone, unità, più titolari per unità con quote pro-quota, tabelle millesimali con verifica del totale, import da CSV (passaggio da altri gestionali) |
| Preventivo e riparti | Piano dei conti gerarchico, badge Art. 1130-bis, voce ripartita su **più tabelle** (es. 70% scala / 30% generale), **esclusioni e riduzioni per unità**, blocco delle voci ancorate a piani attivi |
| Piani rate | Ordinari, straordinari (Art. 1135) e integrativi; delibera obbligatoria; riparto che somma al centesimo |
| Consuntivo e bilanci | Preventivo/consuntivo sintetico, dettagliato o misto, scostamenti, riparto e **bilancio individuale** per condòmino, **conguaglio** (rate integrative a debito, Salvadanaio a credito), rendiconto stampabile |
| Incassi e Salvadanaio | Incasso dalla rata più vecchia o distribuito a mano, compensazione dei crediti solo su tua scelta, storno self-healing |
| Morosità | Rate scadute, **interessi di mora** al tasso legale (calcolo giorno per giorno), **solleciti** (e-mail, lettera, raccomandata/PEC con interruzione della prescrizione) e storico |
| Cassa e banca | Conti correnti, movimenti, giroconti; **import estratto conto CSV** con riconciliazione assistita (incassi, fatture, F24) |
| Fornitori e fatture | Import **fatture elettroniche XML/.p7m**, ritenute 4% e 20%, pagamento, versamento F24 raggruppato per codice tributo |
| Fisco | Riepilogo **Certificazione Unica**, prospetto **770**, esportazione CSV |
| Assemblee e verbali | Convocazione (preavviso Art. 66 disp. att.), ordine del giorno, presenze e deleghe, **quorum** costitutivo e deliberativo (Art. 1136 e 1120 c.c.), voti per millesimi e per teste, generazione automatica delle delibere, verbale |
| Agenda e scadenze | Rate, fatture, F24, prescrizioni, assemblee, adempimenti fiscali e promemoria in un solo scadenzario |
| Pratiche | Interventi dei fornitori (anche da segnalazione guasto), sinistri assicurativi, pratiche legali con cronologia |
| Comunicazioni | Bacheca, circolari, coda e-mail SMTP con registro degli invii, segnalazioni guasto con priorità e notifiche |
| Documenti | Archivio con filtri e ricerca full-text |
| Registrazione versamenti | Come in DomuStudio: per condòmino con selezione delle rate pagate, in blocco per una rata, per **numero di avviso** (digitato o letto con il lettore di codici a barre), con data di competenza, riferimenti del pagamento e del documento, ripartizione proporzionale tra rate e unità. Gli avvisi e i bollettini stampati hanno un numero progressivo che si ritrova nella causale e aiuta la riconciliazione bancaria |
| Allegati | Ricevute di pagamento, fatture e F24 (PDF e immagini) allegati a fatture, incassi, versamenti F24 e movimenti: da file, trascinando o da scanner (WIA su Windows, SANE su Linux), con più pagine riunite in un unico PDF |
| Conformità | Controlli Art. 1130, 1130-bis, 1135 c.c.; prescrizione quinquennale |

Tutte le stampe (rendiconto in tre parti ex art. 1130-bis, preventivo con piano rate, bilanci individuali di tutti i condòmini, estratti conto, scadenzario, morosità, CU, verbali, situazione patrimoniale, avvisi di convocazione con delega, verbali di assemblea e registro dei verbali, solleciti, avvisi e bollettini postali)
si aprono nel browser pronte per «Stampa / Salva come PDF».

Alla prima apertura puoi caricare un **condominio di esempio** per esplorare ogni schermata.
Gli importi sono sempre interi in centesimi (mai `f64`) e ogni operazione è atomica. Un database creato con la
versione a partita doppia viene migrato automaticamente.

## Compilare

```bash
cargo run --release          # avvio
cargo test                   # test del nucleo contabile e legale
```

### Linux (AppImage)
```bash
./packaging/build-appimage.sh   # produce Amministrabile-x86_64.AppImage
```
Richiede le librerie grafiche di sistema (X11 o Wayland, OpenGL), presenti in ogni desktop.

### macOS
```bash
./packaging/build-macos.sh      # produce dist/Amministrabile-macOS.dmg (Apple Silicon + Intel)
```
Il programma non è firmato con un certificato Apple: al primo avvio fai clic destro su Amministrabile → *Apri* (oppure
*Impostazioni di sistema → Privacy e sicurezza → Apri comunque*).

### Windows
```powershell
cargo build --release           # target\release\amministrabile.exe
```
Il workflow `.github/workflows/release.yml` (avvio manuale da *Actions → Build → Run workflow*) produce:

* `Amministrabile_Setup.exe` – installer per l'utente corrente (senza diritti di amministratore);
* `Amministrabile_Portatile.zip` – cartella autonoma: decomprimila ovunque (anche su chiavetta USB).
  La presenza di `portable.txt` accanto all'exe fa salvare i dati nella cartella `dati` vicina al programma;
* l'AppImage Linux e il disco `Amministrabile-macOS.dmg` (macOS 11 o successivo).

## Dove sono i dati

* Linux: `~/.local/share/condominio/`
* macOS: `~/Library/Application Support/it.gestionale.condominio/`
* Windows: `%APPDATA%\gestionale\condominio\data\`

Contengono `condominio.db` e la cartella `archivio/` con i documenti. Backup dal menu *Impostazioni e Backup*
(il backup del database non include i file dell'archivio: copia anche quella cartella).

## Limiti noti

* Applicazione monoutente su un solo computer. Non ci sono servizi cloud (portale/app condòmini
  addebiti SDD, bonifici ai fornitori dal programma, postalizzazione, SMS/VoIP): le segnalazioni le registra
  l'amministratore e le comunicazioni passano da stampa ed e-mail SMTP.
* Il 770 e la CU sono prospetti di supporto: la trasmissione telematica resta a carico del professionista.
* I controlli di conformità sono un ausilio, non un parere professionale. Verifica con un commercialista
  scadenze, codici tributo e aliquote prima dell'uso reale.

## Navigazione

- **Barra dei menu**: File, Preventivo, Consuntivo, Comunicazioni, Fisco, Strumenti, ?
- **Barra laterale**: in alto il **condominio attivo** (riquadro evidenziato: un clic per cambiarlo), poi Agenda, Scheda condominio, Condomìni, Unità, Tabelle, Conti, Rate, Movimenti, Attività, Parti comuni, Assemblee, Persone, Fornitori, Pubblica. Ogni voce apre una riga di viste (es. Movimenti → Gestione, Fatture, Versamento rate, Personali, Giroconti, Operazioni su fondi, Banca). In basso: esercizio di lavoro, calcolatrice, aiuto.
- **Intestazione**: nome del condominio in evidenza, vista corrente e interruttore del **tema scuro** (la scelta viene ricordata).
- **Scegli il condominio** (F2): un riquadro per ogni condominio con indirizzo, unità e importo da incassare; scegliendolo si apre la sua **Scheda condominio** (codice fiscale, conto corrente, esercizi non ancora chiusi).
- **Barra di stato** in basso; F1 = guida rapida.

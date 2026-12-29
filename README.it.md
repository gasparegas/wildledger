# Wildledger

[English](README.md)

Un'app desktop gratuita e open source per chi gioca a MTG Arena. Mostra tutte le
carte che possiedi, cosa manca a un mazzo e a che punto è ogni set, sul tuo
computer.

> **Leggi prima.** Per ottenere la collezione completa, Wildledger legge la
> memoria del gioco aperto. Legge soltanto, ma le
> [Condizioni d'uso di Wizards of the Coast](https://company.wizards.com/en/legal/terms)
> non consentono software non autorizzato che legge il gioco. Il tuo account
> potrebbe essere sospeso o chiuso. Se usi Wildledger, la scelta e il rischio
> sono tuoi.

![Pagina della collezione](docs/screenshots/collection.jpg)

![Pagina del mazzo: curva di mana, legalità e carte mancanti](docs/screenshots/deck.jpg)

*Le immagini mostrano una collezione dimostrativa inventata. Immagini delle carte © Wizards of the Coast, fornite da Scryfall.*

## Cosa puoi fare

- Sfogliare le tue carte con immagini, filtri e una ricerca come
  `t:creature o:draw r:rare c:wu mv<=2 q<4`.
- Controllare i mazzi: curva di mana, fonti di colore, probabilità della mano
  iniziale, una mano di prova, legalità e wildcard mancanti. Puoi incollare una
  lista o confrontarne due.
- Pianificare le wildcard per più mazzi insieme.
- Seguire il completamento dei set e vedere quali buste non aperte contengono più
  carte che ti mancano.
- Vedere cosa hai guadagnato dalla lettura precedente.
- Esportare in Excel, CSV, JSON o testo per mazzi, oppure salvare un'immagine con
  i tuoi totali.
- Usarlo in inglese, italiano, francese, tedesco, spagnolo, portoghese,
  giapponese o coreano.

## Stato

| | |
|---|---|
| macOS, Apple silicon | Versione iniziale, provata su pochissimi computer. |
| macOS, Intel | Non compilata né provata. |
| Windows 11 | Versione iniziale. Compilata e provata su un solo PC: la lettura della collezione ha funzionato. Non c'è ancora un download. |

## Scaricare

**[Scarica l'ultima versione](https://github.com/gasparegas/wildledger/releases/latest)**: un `.dmg` per Mac con Apple
silicon. Aprilo, trascina Wildledger in Applicazioni e al primo avvio vai in
Impostazioni di Sistema > Privacy e sicurezza > **Apri comunque**.
Su Windows [va compilata da sé](#compilare-e-installare-su-windows).

## Compilare e installare su macOS

Servono [Rust](https://rustup.rs) e gli strumenti da riga di comando di Apple
(`xcode-select --install`).

```bash
git clone https://github.com/gasparegas/wildledger.git
cd wildledger
cargo install tauri-cli
desktop/package.sh
```

L'immagine disco finisce in `desktop/target/release/bundle/dmg`. Aprila e
trascina Wildledger in Applicazioni.

### L'avviso di sviluppatore sconosciuto

Wildledger non è firmata con un Developer ID Apple e non è autenticata
(notarizzata): Apple non l'ha controllata. macOS può bloccare una copia scaricata
o ricevuta da altri. Vai avanti solo se ti fidi della provenienza. Apple
[descrive i passaggi](https://support.apple.com/guide/mac-help/mh40616/mac):

1. Apri l'app una volta e chiudi l'avviso.
2. Vai in menu Apple > **Impostazioni di Sistema** > **Privacy e sicurezza** e
   scorri fino a **Sicurezza**.
3. Clicca **Apri comunque**. Il pulsante resta per circa un'ora dopo il passo 1.
4. Inserisci la password di accesso.

Se invece macOS dice che l'app è **danneggiata**, questi passaggi non valgono.
Non forzare l'apertura e segnalalo.

## Compilare e installare su Windows

Servono [Rust](https://rustup.rs), i Build Tools di Visual Studio con
*Sviluppo di applicazioni desktop con C++*,
[Git per Windows](https://git-scm.com/download/win) e
[Python](https://www.python.org/downloads/). In Git Bash:

```bash
git clone https://github.com/gasparegas/wildledger.git
cd wildledger
cargo install tauri-cli
desktop/package.sh
```

L'installer finisce in `desktop/target/release/bundle/nsis`. Non è firmato,
quindi Windows può mostrare un avviso. La lettura della collezione non chiede
password e, sul PC in cui è stata provata, non ha richiesto i diritti di
amministratore.

## Primo utilizzo

1. In Arena attiva *Options → Account → Detailed Logs (Plugin Support)* e riavvia
   il gioco.
2. Serve almeno un mazzo costruito da te, con alcune carte diverse in quattro
   copie: è così che Wildledger riconosce la collezione. Gli account con soli
   mazzi iniziali o Brawl non si possono ancora leggere.
3. Lascia Arena aperto e premi **Aggiorna collezione**. Può richiedere qualche
   minuto.

Premilo di nuovo dopo aver aperto delle buste.

## Perché su macOS chiede la password

La collezione completa esiste solo nella memoria del gioco aperto, e macOS
permette solo a un amministratore di leggere un altro programma. La password si
scrive in una finestra di macOS; Wildledger non la vede e non la conserva. Solo
un piccolo programma separato, `wildledger-scan`, riceve il permesso: legge,
restituisce il numero di copie ed esce. Non apre connessioni di rete.

### "Non chiedermelo più" (facoltativo)

Se spunti la casella viene installata una copia di quel programma che mantiene il
permesso:

| File in `/Library/PrivilegedHelperTools` | Cos'è |
|---|---|
| `io.github.gasparegas.wildledger-scan` | il lettore, di proprietà di root, set-uid |
| `io.github.gasparegas.wildledger-scan.uid` | il numero dell'unico utente che può usarlo |

Cerca solo il processo Arena di quell'utente. Sappi che **qualsiasi programma
avviato da te può usarlo per leggere la tua collezione**, e che resta sul Mac se
cancelli l'app. Dopo un aggiornamento dell'app la password viene chiesta ancora
una volta.

Per rimuoverlo usa **Rimuovi il lettore** nell'app, prima di cancellarla. Se
l'app non c'è più, esegui nel Terminale:

```bash
sudo rm -f /Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan \
  /Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan.uid
```

## Disinstallare

Su macOS rimuovi il lettore come sopra, sposta Wildledger nel Cestino e, se vuoi
eliminare anche i dati, cancella queste cartelle nella Libreria:

- `~/Library/Application Support/Wildledger`
- `~/Library/Caches/io.github.gasparegas.wildledger`
- `~/Library/WebKit/io.github.gasparegas.wildledger`

Su Windows disinstalla Wildledger da *Impostazioni > App*, poi cancella
`%APPDATA%\Wildledger` e `%LOCALAPPDATA%\io.github.gasparegas.wildledger`.

## Privacy

Nessun account, nessun invio della collezione, nessuna statistica d'uso. Le
richieste dell'app verso internet vanno a [Scryfall](https://scryfall.com), per i
nomi dei set e le immagini delle carte (Scryfall vede quindi il tuo indirizzo IP
e quali carte guardi), e una volta all'avvio a GitHub, per sapere se è uscita una
versione nuova. Dettagli in [PRIVACY.md](PRIVACY.md) (in inglese). Il
codice è qui perché tu possa controllarlo.

## La vecchia versione in Python

La prima versione di Wildledger funziona nel browser, richiede Python 3.9 o
successivo e non usa pacchetti di terze parti. Apri Arena, poi nella cartella
`wildledger`:

| | macOS | Windows |
|---|---|---|
| Leggi la collezione | `Update collection.command` | `Update collection.bat` |
| Apri l'app | `Wildledger.command` | `Wildledger.bat` |

`python3 -m wildledger --demo` mostra una collezione inventata senza leggere il
gioco. Da terminale: `sudo python3 -B -m wildledger scan` (Windows:
`py -3 -m wildledger scan`), poi `python3 -m wildledger`. Se Arena non è nelle
cartelle standard, Steam o Epic, imposta `ARENA_DIR` sulla cartella `MTGA` (su
macOS dopo `sudo`). Il lettore Python non è stato provato su una vera
installazione Windows.

## Altro

[Changelog](CHANGELOG.md) · [Contribuire](CONTRIBUTING.md) ·
[Sicurezza](SECURITY.md) · [Roadmap](docs/roadmap.md) (in inglese)

## Crediti e note legali

Codice con [licenza MIT](LICENSE). La tecnica di lettura della memoria su macOS
segue
[MTGA-collection-exporter](https://github.com/NthPhantom10/MTGA-collection-exporter)
(vedi [NOTICE](NOTICE)).

Wildledger is unofficial Fan Content permitted under the Fan Content Policy. Not
approved/endorsed by Wizards. Portions of the materials used are property of
Wizards of the Coast. ©Wizards of the Coast LLC.

In breve: progetto non ufficiale, non approvato né sostenuto da Wizards. La
[Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy)
riguarda l'uso del materiale di Wizards in progetti gratuiti dei fan. Non
autorizza a leggere il gioco.

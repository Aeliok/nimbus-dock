# Nimbus — dock per Windows

Dock personalizzato che sostituisce la barra di Windows: layout Floating o Notch, pannello con Start e ricerca (app, file, calcoli, conversioni, comandi), Home, Musica con testi, Controlli, Sistema, Calendario, Meteo, Sfondi, Appunti ed emoji, Notifiche, Vassoio e altro. Temi Nimbus (nero OLED), Glass scuro e Glass chiaro.

## Installare
Scarica `Nimbus-Setup.exe` dall'ultima [Release](https://github.com/Aeliok/nimbus-dock/releases/latest). Gli aggiornamenti successivi arrivano da soli (Impostazioni → Aggiornamenti).

## Compilare da sé
Clic destro su `build.bat` → Esegui come amministratore. L'installer è in `dist\`.

## Pubblicare una versione
1. Aumenta `version` in `package.json` (es. `0.4.1`).
2. Crea e spingi il tag corrispondente: `git tag v0.4.1 && git push origin v0.4.1`.
3. GitHub Actions compila helper e installer e li pubblica in una Release; le copie installate di Nimbus si aggiornano da sole.

## Struttura
- `main.js`: processo principale (dock per ogni schermo, popup, aggiornamenti)
- `renderer/`: interfaccia (dock e pannello, popup, notifiche)
- `helper/NimbusHelper.cs`: integrazione con Windows (barra, tray, tasti, media, audio, notifiche…)

Autore: aeliok

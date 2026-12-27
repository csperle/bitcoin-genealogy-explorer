# Offene Punkte

- Wie verhält sich der TXID-Cursor von Blockstream, wenn ein [BIP30-Duplikat](DECISIONS.md#adr-002--historische-output-identität-und-bip30) genau auf einer natürlichen Seitengrenze liegt? Bisher lagen beide Vorkommen jeweils auf derselben Seite. Der Cursor mit der doppelten TXID lieferte eine leere Folgeseite.
- Bei grösseren Analysen das [Abrufverhalten unter anhaltender Last](DECISIONS.md#adr-005--anbieterweite-drosselung-und-geordnete-auswertung) prüfen.

## Offene Abnahmen

- **Suchtreffer.** Nach dem [Einblenden eines verborgenen Treffers](SPEC.md#62-interaktionsmöglichkeiten) prüfen, ob zugänglicher Knotenname und geöffnete Details denselben historischen Output bezeichnen.
- **Zeitzone.** Bei gleichem Stichtag und Altersbezugspunkt über den Jahreswechsel zwei [Systemzeitzonen](SPEC.md#131-anzeige-der-systemzeitzone) vergleichen. Alter und [Coinbase-Verteilungen](SPEC.md#82-coinbase-herkunft) müssen übereinstimmen.
- **Netzwerk.** Die [Routenbindung](SPEC.md#141-adressen-und-routenbindung) für Esplora und electrs mit einem echten lokalen Tor-Dienst, einem Tor-Dienst im LAN und einer direkt angebundenen privaten API nachweisen. Verbindungen und DNS-Anfragen bis zum ersten Layer-Schritt und bei Dienstausfall beobachten, auch mit gesetztem Umgebungsproxy und `NO_PROXY`.
- **Browser.** Die tatsächliche [Übergabe an den Systembrowser](SPEC.md#15-datenschutz) prüfen. Bei Freigabe muss die URL genau einmal ankommen, bei Abbruch gar nicht.

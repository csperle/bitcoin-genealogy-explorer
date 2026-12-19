# Offene Punkte

- Wie verhält sich der TXID-Cursor von Blockstream, wenn ein [BIP30-Duplikat](DECISIONS.md#adr-002--historische-output-identität-und-bip30) genau auf einer natürlichen Seitengrenze liegt? Bisher lagen beide Vorkommen jeweils auf derselben Seite. Der Cursor mit der doppelten TXID lieferte eine leere Folgeseite.
- Bei grösseren Analysen das [Abrufverhalten unter anhaltender Last](DECISIONS.md#adr-005--anbieterweite-drosselung-und-geordnete-auswertung) prüfen.

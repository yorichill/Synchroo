# Protocole réseau Synchro (compatible Archipelago)

Le serveur `packages/net-server` parle le protocole WebSocket d'Archipelago (version 0.6).
Les clients Archipelago existants s'y connectent sans modification.

Vérifié le 8 décembre 2026 avec :
- le client texte officiel d'Archipelago 0.6.9 (`CommonClient.py`) : connexion, data package, réception d'items avec leurs noms, chat ;
- la bibliothèque `archipelago.js` 2.1.0 : connexion, `LocationChecks`, réception d'items, `LocationScouts`.

## Lancer un serveur seul

```bash
cargo run -p net-server --bin synchro-server -- packages/net-server/examples/demo-multidata.json --port 38281 --save room.json
```

`--save` garde la progression (locations cochées, items reçus, indices, data storage) et la recharge au redémarrage.

Tester avec le client officiel (depuis un clone d'Archipelago) :

```bash
python CommonClient.py --nogui --name Bob --connect ws://localhost:38281
```

## Fichier de multiworld

Le serveur héberge un fichier JSON propre à Synchro (`MultiData`, voir `packages/net-server/src/multidata.rs`), produit par le générateur :

| Champ | Contenu |
|---|---|
| `seed_name` | Nom unique de la génération |
| `options` | `password`, `hint_cost`, `location_check_points`, permissions `release` / `collect` / `remaining` |
| `slots[]` | `slot` (à partir de 1), `name`, `game` (nom exact envoyé par le client), `slot_data`, `start_inventory` |
| `locations` | `slot → id de location → { item, player (receveur), flags }` |
| `datapackage` | Par jeu : `item_name_to_id`, `location_name_to_id` (checksum calculé si absent) |

## Paquets pris en charge

| Client → Serveur | Réponse |
|---|---|
| `Connect` | `Connected` + `ReceivedItems` (index 0), ou `ConnectionRefused` (`InvalidSlot`, `InvalidGame`, `InvalidPassword`, `InvalidItemsHandling`) |
| `ConnectUpdate` | Met à jour `tags` et `items_handling` |
| `Sync` | `ReceivedItems` complet depuis l'index 0 |
| `LocationChecks` | `ReceivedItems` au receveur, `RoomUpdate` au trouveur, `PrintJSON` `ItemSend` à tous |
| `LocationScouts` | `LocationInfo` ; indices créés si `create_as_hint` vaut 1 ou 2 |
| `CreateHints` | Indices + `PrintJSON` `Hint` |
| `StatusUpdate` | Objectif atteint : `PrintJSON` `Goal`, puis release et collect automatiques selon les permissions |
| `Say` | `PrintJSON` `Chat` |
| `GetDataPackage` | `DataPackage` (filtré par jeux si demandé) |
| `Bounce` | `Bounced` aux clients ciblés (opérateurs `legacy`, `and`, `or`) ; c'est ce qu'utilise DeathLink |
| `Get` / `Set` / `SetNotify` | `Retrieved` / `SetReply`, toutes les opérations du data storage, clés spéciales `_read_*` |
| Paquet inconnu ou mal formé | `InvalidPacket` |

Tags gérés : `DeathLink` (via `Bounce`), `NoText` (pas de messages), `TextOnly` / `Tracker` / `HintGame` (connexion sans jeu).

## Pas encore géré

- Commandes de chat `!hint`, `!release`, `!collect`, `!remaining` (le texte est relayé comme du chat).
- `UpdateHint`, équipes multiples, groupes d'items (item links).
- La compression WebSocket per-message deflate : Archipelago la recommande, mais les connexions non compressées restent acceptées par ses clients.

## Flags

`items_handling` : `0b001` items venant d'autres mondes, `0b010` items de son propre monde, `0b100` inventaire de départ.

`NetworkItem.flags` : `0b001` progression, `0b010` utile, `0b100` piège.

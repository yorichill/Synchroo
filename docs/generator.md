# Générateur de seeds

Le crate `packages/engine-generator` lit les configs de `packages/game-configs`, place les items de tous les joueurs et produit le fichier `multidata.json` que le serveur héberge.

## Lancer une génération

```bash
cat > players.yaml <<'YAML'
- { name: Alice, game: hollow-knight }
- { name: Bob, game: hollow-knight, options: { ProficientCombat: 1 } }
YAML
cargo run --release -p engine-generator --bin synchro-generate -- players.yaml --seed 42 --out out/
cargo run --release -p net-server --bin synchro-server -- out/00000000000000000042.multidata.json
```

`out/` contient aussi un spoiler log (`*.spoiler.txt`) : la progression sphère par sphère, puis le contenu de chaque location.

## Algorithme

1. Le pool d'items de chaque joueur est ajusté à son nombre de locations (on retire du filler, ou on en ajoute).
2. **Remplissage supposé** (« assumed fill », comme Archipelago) : chaque item de progression est placé sur une location atteignable *sans lui*, en supposant que tous les autres items de progression non placés sont déjà possédés. Une seed produite est donc toujours finissable.
3. Les items utiles, pièges et filler remplissent le reste au hasard, tous mondes confondus.
4. Une simulation depuis un inventaire vide vérifie que chaque joueur atteint son objectif.

Même seed et mêmes joueurs donnent toujours le même résultat.

## Format des règles

| Écriture | Sens |
|---|---|
| `Mothwing Cloak` | posséder l'item (ou l'évènement) |
| `GRUBS:10` | en posséder au moins 10 |
| `A && B`, `A \|\| B`, parenthèses | et, ou (`&&` est prioritaire) |
| `option:ProficientCombat` / `!option:X` | option du joueur activée / désactivée |
| `true`, `false` | toujours / jamais |

Une config peut aussi déclarer des `events` (étapes logiques qui donnent un jeton quand leurs règles sont remplies), des `effects` sur les items (un item qui compte pour plusieurs jetons), un `goal`, un `start_inventory` et un `slot_data` envoyé au client du jeu.

## Hollow Knight, importé d'Archipelago

`packages/game-configs/hollow-knight/config.yml` est généré par `scripts/import_ap_hk.py` à partir du monde Hollow Knight d'Archipelago (options par défaut) : mêmes noms et identifiants d'items et de locations, mêmes règles (traduites de `GeneratedRules.py`), même `slot_data`. Le mod Hollow Knight d'Archipelago doit donc pouvoir se connecter tel quel.

`scripts/verify_ap_hk.py` replace les items d'une seed Synchro dans le monde Archipelago et demande à la logique d'Archipelago si tout est atteignable. Résultat au 8 décembre 2026 : 25 seeds sur 25 valides ; une seed mélangée au hasard est bien rejetée.

Limites actuelles : options par défaut seulement (les options de pool comme `RandomizeGrubs` changent le jeu de locations et demandent un nouvel import), objectif logique « battre le Hollow Knight ».

Les autres configs (Silksong, ALTTP, OoT, Elden Ring, Dragon Age) sont encore des exemples : elles se chargent mais ont plus d'items que de locations, donc la génération les refuse.

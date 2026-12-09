# Horizon Zero Dawn dans Synchro

Version : **PC sur Steam**, Complete Edition ou Remastered.

Aucun randomizer d'objets n'existait pour ce jeu. Synchro fournit donc son propre monde
et son propre client.

## Les checks (224, DLC inclus)

Chaque joueur choisit à la création de la session quels types de checks il joue.
Les types désactivés sont retirés de sa seed.

| Type | Jeu de base | + The Frozen Wilds | Contenu |
|---|---|---|---|
| Machines | 38 | +6 | Première destruction de chacune des 26 machines, plus 12 paliers (10 Veilleurs, 3 Rôdeurs…). DLC : Brûleur, Griffe-de-givre, Griffe-de-feu, Tour de contrôle, machine démoniaque, palier démoniaque. |
| Objets à trouver | 103 | +16 | 30 fleurs de métal, 6 figurines Banuk, 12 vases anciens, 12 points de vue, 23 mannequins de Brouteur, 5 Grands-Cous, 4 cœurs de Chaudron, 5 Power Cells, 6 camps de bandits. DLC : 6 figurines animales, 9 pigments, Chaudron EPSILON. |
| Quêtes | 42 | +19 | 21 quêtes principales, 21 secondaires. DLC : 5 principales, 7 secondaires, 7 courses. |

Ce qu'Aloy reçoit : Brave Nora, Laissez-passer Carja, Totem Banuk, Ropecaster, Tripcaster,
Blast Sling, Tearblaster, Sharpshot Bow, les flèches de feu, de glace et de choc, chaque
Override de Chaudron, le Master Override, 5 Power Cells, la monture Strider, des objets
utiles (armure Shield-Weaver, compétences, modifications) et du remplissage (éclats de métal,
potions). L'objectif est de vaincre HADES.

## Le client

`synchro-hzd-client.exe` (dans `Synchro-HZD-client.zip`, joint à chaque release) :

1. attend que le jeu soit lancé, puis s'y attache ;
2. se connecte au serveur Synchro ;
3. surveille la mémoire du jeu et envoie chaque check fait ;
4. écrit dans la mémoire du jeu les objets reçus ;
5. avec `--deathlink`, envoie la mort d'Aloy et la tue quand un autre joueur meurt ;
6. prévient le serveur quand l'objectif est atteint.

```text
synchro-hzd-client --server 192.168.1.20:38281 --name Aloy --deathlink
synchro-hzd-client --status        # combien d'adresses sont déjà trouvées
```

Le client retient dans `synchro-hzd-<nom>.json` les objets déjà donnés : il peut être
relancé sans rien donner deux fois.

Tout cela est testé de bout en bout avec un faux jeu : deux joueurs, les 224 checks,
les objets qui passent d'un monde à l'autre, le DeathLink et l'objectif.

## Ce qui reste : trouver les adresses

Le client lit `hzd-addresses.yml`. Ce fichier dit où le jeu range chaque check, chaque
objet et la santé d'Aloy. Au départ, il est vide : chaque entrée a `path: []` et est
ignorée. On le remplit avec Cheat Engine, entrée par entrée. Le client marche dès les
premières adresses trouvées.

### Format

```yaml
checks:
  "Machine - Watcher": { path: [0x2A1B3C0, 0x18, 0x40], type: u32 }      # fait à >= 1
  "Machine - 10 Watchers Destroyed": { path: [0x2A1B3C0, 0x18, 0x40], type: u32, at_least: 10 }
  "Metal Flower #1": { path: [0x2A1C000], type: u8, bit: 3 }            # fait quand le bit est à 1
items:
  "Ropecaster": { path: [0x2A1D000, 0x20], type: u8, op: set, value: 1 }
  "Metal Shards (250)": { path: [0x2A1D000, 0x88], type: u32, op: add, value: 250 }
health: { path: [0x2A1E000, 0x10, 0x2C], type: f32 }
goal: { path: [0x2A1F000], type: u8 }
```

- `path` : le premier nombre est un décalage depuis le début de `HorizonZeroDawn.exe`.
  Chaque nombre suivant suit un pointeur. C'est exactement ce que Cheat Engine appelle
  un *pointer path*.
- `type` : `u8`, `u16`, `u32`, `i32` ou `f32`.

### Trouver une adresse avec Cheat Engine

1. Lance le jeu, puis Cheat Engine, et choisis le processus `HorizonZeroDawn.exe`.
2. **Un compteur** (machines tuées, éclats de métal) : cherche la valeur actuelle, change-la
   en jeu (tue un Veilleur, dépense des éclats), cherche la nouvelle valeur. Recommence
   jusqu'à ce qu'il reste une ou deux adresses.
3. **Un objet ramassé ou une quête finie** : cherche « Unknown initial value », fais l'action
   en jeu, puis « Changed value ». Ensuite, « Unchanged value » plusieurs fois sans rien faire.
4. Clic droit sur l'adresse > *Pointer scan for this address*. Relance le jeu et garde le
   chemin qui pointe toujours au bon endroit. C'est ce chemin qui va dans `path`.
5. Lance `synchro-hzd-client --status` pour voir ce qui est couvert.

La santé d'Aloy (pour le DeathLink) et les compteurs de machines sont les plus simples
à trouver, il vaut mieux commencer par eux.

## Limites connues

- **Les objets d'origine restent dans le jeu.** Si Aloy achète un Ropecaster chez un
  marchand, elle l'a, même si Synchro ne le lui a pas encore donné. Pour un vrai
  verrouillage, il faudra modifier les données du jeu (récompenses et marchands) avec les
  outils de modding Decima. Pour l'instant, on joue en s'interdisant de les prendre.
- **Les objets numérotés** (« Fleur de métal #12 ») sont rangés dans une région approximative
  tant qu'ils ne sont pas placés sur la carte.
- **Une mise à jour du jeu peut déplacer les adresses.** Il faut alors refaire le pointer scan.
- Le client lit la mémoire d'un autre programme : certains antivirus peuvent le signaler.

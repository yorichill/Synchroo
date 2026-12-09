# Difficulté des sessions

Réglages choisis par l'hôte dans « Nouvelle session », section Difficulté. Ils
reprennent ce qu'Archipelago et sa communauté utilisent déjà, et ce que le
serveur Synchro peut faire pour tous les jeux à la fois.

| Réglage | D'où ça vient | Ce que fait Synchro |
|---|---|---|
| DeathLink | Tag `DeathLink` du protocole Archipelago | Active l'option DeathLink de chaque jeu (`death_link_option` de sa config). Le serveur compte les morts de chacun (session, overlay). |
| Amnistie DeathLink | Option `death_link_amnesty` de certains mondes (Celeste, Pokémon…) | Appliquée par le serveur, donc pour tous les jeux : seule une mort sur N est transmise aux autres. Les autres morts sont seulement comptées. |
| Prix des indices | `hint_cost` d'Archipelago (% des checks du joueur) | Curseur de 0 (gratuit) à 50 %. |
| Indice de chemin `!path <objet>` | N'existe pas dans Archipelago ; inspiré des sphères du spoiler et du suivi par sphères du tracker web | Révèle l'objet et les objets de progression qui mènent à lui, d'un monde à l'autre, sur trois niveaux au plus (15 indices). Coûte N indices. |
| TrapLink | Tag `TrapLink` des clients communautaires | Les pièges partagés sont relayés comme tout Bounce et apparaissent dans le fil et l'overlay. L'option se règle dans chaque jeu qui la gère. |
| Libérer à la victoire | `release_mode` d'Archipelago | Inchangé. |

Préréglages : Détente, Normal (valeurs d'Archipelago), Difficile, Hardcore.

## Indice de chemin : comment il est calculé

Le générateur donne les **sphères** de la seed : les lieux atteignables à chaque
étape d'une partie complète (`spheres` dans le multidata d'Archipelago depuis
0.4.6, et calculées par le générateur Synchro). Pour un objet placé dans le monde
W à la sphère k, W peut avoir besoin de n'importe lequel de ses objets de
progression placés avant k. Le serveur les ajoute (les plus proches d'abord),
puis recommence pour chacun d'eux.

C'est une approximation large : le chemin contient tout ce qui *peut* être
nécessaire, pas seulement le strict minimum, car le multidata ne contient pas la
logique des jeux. Les objets déjà trouvés n'y figurent pas.

## Pistes pour la suite

- Liens d'Archipelago entre jeux compatibles : RingLink, EnergyLink (DataStorage), dès que des jeux de Synchro les gèrent.
- Indices offerts au départ (`start_hints`) et indices automatiques à X % de progression.
- Mode « brouillard » : cacher dans l'overlay ce que reçoivent les autres joueurs.

# Horizon Zero Dawn dans Synchro

Version visée : **PS4 (Complete Edition), jouée sur PC avec l'émulateur shadPS4**.

## Ce qui existe ailleurs

Aucun randomizer d'objets n'existe pour Horizon Zero Dawn, ni dans Archipelago ni ailleurs.
Le seul mod proche, *HZD Enemy Randomizer* (Nexus Mods, version PC), mélange les ennemis,
pas les objets. Synchro fournit donc son propre monde.

## Les checks (224, DLC inclus)

Chaque joueur choisit à la création de la session quels types de checks il joue.
Les types désactivés sont retirés de sa seed.

| Type | Jeu de base | + The Frozen Wilds | Contenu |
|---|---|---|---|
| Machines | 38 | +6 | Première destruction de chacune des 26 machines, plus 12 paliers (10 Veilleurs, 3 Rôdeurs…). DLC : Brûleur, Griffe-de-givre, Griffe-de-feu, Tour de contrôle, machine démoniaque, palier démoniaque. |
| Objets à trouver | 103 | +16 | 30 fleurs de métal, 6 figurines Banuk, 12 vases anciens, 12 points de vue, 23 mannequins de Brouteur, 5 Grands-Cous, 4 cœurs de Chaudron, 5 Power Cells, 6 camps de bandits. DLC : 6 figurines animales, 9 pigments, Chaudron EPSILON. |
| Quêtes | 42 | +19 | 21 quêtes principales (la dernière est l'objectif), 21 quêtes secondaires. DLC : 5 quêtes principales, 7 secondaires, 7 courses. |

Ce qu'Aloy reçoit (les objets qui ouvrent la carte) : Brave Nora, Laissez-passer Carja,
Totem Banuk, Ropecaster, Tripcaster, Blast Sling, Tearblaster, Sharpshot Bow, les flèches
de feu, de glace et de choc, chaque Override de Chaudron, le Master Override, 5 Power Cells
et la monture Strider. L'objectif est de vaincre HADES à la Flèche.

Les objets numérotés (« Fleur de métal #12 ») sont rangés dans une région approximative.
Il faudra les placer précisément sur la carte avant de jouer pour de vrai.

## Ce qui bloque pour jouer

1. **L'émulateur** : début décembre 2026, Horizon Zero Dawn est classé « Loadable » sur
   shadPS4 (il se lance, mais aucun rapport ne le dit jouable). Il faut attendre que
   shadPS4 le fasse tourner.
2. **Le client** : un programme qui lit et écrit la mémoire du jeu pendant que shadPS4 tourne,
   comme le fait BizHawk pour les jeux rétro. Il doit :
   - se connecter au serveur Synchro (protocole compatible Archipelago, WebSocket) ;
   - envoyer un `LocationChecks` quand une machine est détruite, un objet ramassé ou une quête finie ;
   - donner à Aloy les objets reçus et bloquer ceux qui ne sont pas encore reçus ;
   - optionnellement, gérer DeathLink.
   shadPS4 n'a pas d'interface de script ; il faudra lire la mémoire du processus depuis
   l'extérieur ou passer par ses patchs.

## Ce qui est en place dans Synchro

- Bibliothèque : le jeu apparaît avec la plateforme « PS4 (shadPS4) ».
- Paramètres > Connexions : shadPS4 est détecté, ou son dossier peut être indiqué à la main.
- Nouvelle session : interrupteurs Machines, Objets à trouver, Quêtes et DLC pour chaque joueur.
- Seeds générées par Synchro, seules ou mélangées avec les autres jeux, testées pour chaque
  combinaison de types de checks, avec et sans le DLC.

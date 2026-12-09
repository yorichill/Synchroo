# Horizon Zero Dawn dans Synchro

## Ce qui existe déjà

Aucun randomizer d'objets n'existe pour Horizon Zero Dawn, ni dans Archipelago ni ailleurs.
Le seul mod proche, *HZD Enemy Randomizer* (Nexus Mods), mélange les machines et les ennemis,
pas les objets. Synchro fournit donc son propre monde.

## Ce que fait Synchro aujourd'hui

- **Bibliothèque** : le jeu apparaît, détecté sur Steam en Complete Edition (app 1151640)
  ou en Remastered (app 2561580). Synchro garde l'édition installée ou possédée.
- **Monde** (`packages/game-configs/horizon-zero-dawn/config.yml`) :
  - 53 lieux : l'Étreinte, les terres Nora, le Sundom, Méridian, les Chaudrons
    SIGMA, RHO, ZETA, XI et EPSILON, les ruines (Maker's End, Grave-Hoard, GAIA Prime),
    Sunfall et The Cut.
  - Les objets qui ouvrent la carte : Brave Nora, Laissez-passer Carja, Totem Banuk,
    Ropecaster, Tripcaster, Blast Sling, Tearblaster, Sharpshot Bow, chaque Override de
    Chaudron, le Master Override, 5 Power Cells (l'armure Shield-Weaver) et la monture Strider.
  - L'objectif est de vaincre HADES à la Flèche (The Spire).
  - Option `frozen_wilds` : sans le DLC, rien d'utile n'est placé dans The Cut.
- **Seeds** : générées par le générateur de Synchro, seules ou mélangées avec les autres jeux.
  Indices, `!path`, DeathLink et overlay marchent comme pour les autres jeux.

## Ce qui manque pour jouer

Un **mod client** dans le jeu, qui doit :

1. se connecter au serveur Synchro (protocole compatible Archipelago, WebSocket) ;
2. envoyer un `LocationChecks` quand Aloy ouvre un lieu de la liste (coffre, Chaudron,
   Grand-Cou, camp de bandits…) ;
3. donner à Aloy les objets reçus (`ReceivedItems`) et bloquer ceux qui ne sont pas encore
   reçus (armes, Overrides, accès aux régions) ;
4. optionnellement, gérer DeathLink.

Le jeu tourne sur le moteur Decima. Les outils de modding PC existants (Decima Workshop,
mods de fichiers `.bin` et `.core`) permettent de modifier les données et les récompenses
de quêtes, mais pas encore d'injecter du code réseau. Il faudra une DLL injectée
(comme le mod Elden Ring) qui lit et écrit l'inventaire en mémoire.

Tant que ce mod n'existe pas, le jeu reste marqué « mod du jeu à écrire » dans le README.

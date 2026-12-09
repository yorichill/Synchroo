# Synchro

> Multiworld Randomizer nouvelle génération — Plug & Play, rétrocompatible Archipelago.

Synchro est un système de modification inter-jeux révolutionnaire qui fusionne vos titres préférés en une seule expérience multijoueur unifiée.

## Pourquoi Synchro ?

| Fonctionnalité | Archipelago | Synchro |
|---|---|---|
| Setup | ~45 min (Python, YAML, serveur) | < 2 min |
| Détection des jeux | Manuelle | Automatique (Steam + émulateurs) |
| Jeux émulés + PC natifs | Non | Oui |
| Pathfinder intelligent | Non | ✅ Exclusivité |
| Overlay OBS natif | Non | ✅ Intégré |
| Compatibilité AP | — | ✅ Protocole compatible |

## Jeux supportés

| Jeu | Plateforme | Génération | Statut |
|---|---|---|---|
| Hollow Knight | Steam + mod Archipelago | Native (logique importée d'Archipelago) | ✅ Testé de bout en bout (serveur) |
| Elden Ring | Steam (hors ligne) + mod | Archipelago (`eldenring.apworld`) | ✅ Seed mixte testée (serveur) |
| Breath of the Wild | Savage Wind (PC) + dump Switch 1.9.0 | Archipelago (`botwsw.apworld`) | ✅ Seed mixte testée (serveur) |
| Ocarina of Time | BizHawk + ROM NTSC 1.0 | Archipelago (intégré) | 🟡 Logique OK, sortie à tester avec une ROM |
| Hollow Knight: Silksong | Steam + mod BepInEx | Archipelago (`silksong.apworld`) | 🟡 Branché, génération à tester |
| Horizon Zero Dawn | Steam (Complete Edition ou Remastered) + client Synchro | Native (monde Synchro, 224 checks DLC inclus) | 🟠 Logique, seeds et client prêts ; adresses mémoire à trouver ([détails](docs/horizon-zero-dawn.md)) |
| A Link to the Past | — | — | 🟠 Exemple, pas encore jouable |
| Dragon Age: Origins | — | — | 🟠 Exemple, pas encore jouable |

« Testé (serveur) » : la seed est générée, hébergée par Synchro et les objets passent entre les jeux ; pas encore testé manette en main.

## Stack technique

- **Backend** : Rust + Tauri 2
- **Frontend** : React 18 + Tailwind CSS
- **Protocole** : WebSocket (compatible Archipelago)
- **Config jeux** : YAML

## Structure du repo

```
/synchro
├── apps/
│   ├── desktop/          # Launcher principal (Tauri)
│   └── overlay/          # Web-app OBS (Source Navigateur)
├── packages/
│   ├── net-server/       # Serveur WebSocket compatible AP
│   ├── engine-generator/ # Génération de seed + Pathfinder
│   ├── detector/         # Détection Steam + émulateurs
│   ├── patcher-core/     # Hash SHA256 + patch ROM
│   ├── game-configs/     # YAML des jeux (items, locations, règles)
│   └── ui-shared/        # Composants React communs
├── docs/                 # Documentation complète (stages 1-5)
└── scripts/              # Utilitaires dev
```

## Démarrage rapide

```bash
# Prérequis : Node 20+, pnpm 10, Rust stable
bash scripts/setup.sh
pnpm dev
```

## Contribution

Voir [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md). Ajouter un jeu = créer un fichier `packages/game-configs/<game-id>/config.yml`.

## Licence

MIT — voir [`LICENSE`](LICENSE).

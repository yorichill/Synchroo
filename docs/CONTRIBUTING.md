# Contribuer à Synchro

## Prérequis

- Node 20+ et pnpm 10
- Rust stable
- Linux : `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev` (dépendances Tauri)

## Vérifications avant une PR

Ce sont les mêmes commandes que la CI :

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
pnpm lint
pnpm typecheck
pnpm test
```

Sous Linux, `cargo clippy` compile aussi l'app Tauri : créez d'abord `apps/desktop/dist` (`mkdir -p apps/desktop/dist`) si le frontend n'a jamais été buildé.

## Ajouter un jeu

1. Créez `packages/game-configs/<game-id>/config.yml` (voir `hollow-knight/config.yml`).
2. Chaque item et chaque location a un `id` unique ; chaque location et chaque sortie pointe vers une région déclarée dans `regions`.
3. `cargo test -p engine-generator` vérifie automatiquement ces règles pour toutes les configs.
4. Ajoutez le jeu au catalogue `apps/desktop/src/data/games.ts`.

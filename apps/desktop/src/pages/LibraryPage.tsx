import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Btn, Card, Col, EmptyState, GameCover, inputStyle, Notice, Row, Shell } from "../ui/primitives";
import { GAMES } from "../data/games";
import { api, type DetectedGame } from "../lib/api";
import { errorMessage } from "../lib/session";
import { useSettings } from "../lib/settings";

const LAUNCHER_LABEL: Record<string, string> = {
  steam: "Steam",
  cemu: "Cemu",
  ryujinx: "Ryujinx",
  retro_arch: "RetroArch",
  project64: "Project64",
  native: "PC",
  manual: "Ajouté à la main",
};

export default function LibraryPage() {
  const [games, setGames] = useState<DetectedGame[]>([]);
  const [loading, setLoading] = useState(true);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const navigate = useNavigate();
  const { replace } = useSettings();

  const detect = useCallback(() => {
    setLoading(true);
    api
      .detectGames()
      .then(setGames)
      .catch((e) => {
        setGames([]);
        setError(errorMessage(e));
      })
      .finally(() => setLoading(false));
  }, []);

  useEffect(detect, [detect]);

  const remove = async (gameId: string) => {
    try {
      replace(await api.removeManualGame(gameId));
      detect();
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  return (
    <Shell
      title="Bibliothèque"
      subtitle={loading ? "Détection en cours…" : games.length === 0 ? "Aucun jeu détecté pour le moment" : `${games.length} jeu(x) trouvé(s)`}
      actions={
        <>
          <Btn variant="ghost" size="sm" icon="↻" onClick={detect}>Lancer la détection</Btn>
          <Btn variant="ghost" size="sm" icon="+" onClick={() => setAdding(true)}>Ajouter manuellement</Btn>
          <Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>+ Nouvelle session</Btn>
        </>
      }
    >
      <Col gap={16}>
        {error && <Notice>{error}</Notice>}
        {adding && (
          <AddGameForm
            onCancel={() => setAdding(false)}
            onAdded={() => {
              setAdding(false);
              detect();
            }}
          />
        )}
        {!loading && games.length === 0 ? (
          <EmptyState
            title="Aucun jeu détecté"
            message="La détection cherche dans Steam et tes émulateurs. Un jeu installé ailleurs (Savage Wind, BizHawk…) s'ajoute à la main."
            action={
              <Row gap={8}>
                <Btn variant="primary" size="sm" icon="↻" onClick={detect}>Détecter maintenant</Btn>
                <Btn variant="ghost" size="sm" onClick={() => setAdding(true)}>Ajouter manuellement</Btn>
              </Row>
            }
          />
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))", gap: 14 }}>
            {games.map((g) => (
              <Card key={`${g.game_id}-${g.install_path}`} padding={0} style={{ overflow: "hidden" }}>
                <GameCover gameId={g.game_id} ratio="16/10" />
                <div style={{ padding: 14 }}>
                  <div style={{ fontWeight: 600, fontSize: 14 }}>{GAMES[g.game_id]?.name ?? g.name}</div>
                  <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginTop: 4 }}>
                    {LAUNCHER_LABEL[g.launcher] ?? g.launcher}
                  </div>
                  <div title={g.install_path} style={{
                    fontSize: 10.5, color: "var(--color-text-dim)", marginTop: 4, fontFamily: "var(--font-mono)",
                    overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
                  }}>{g.install_path}</div>
                  {g.launcher === "manual" && (
                    <Btn variant="ghost" size="sm" style={{ marginTop: 10 }} onClick={() => remove(g.game_id)}>Retirer</Btn>
                  )}
                </div>
              </Card>
            ))}
          </div>
        )}
      </Col>
    </Shell>
  );
}

function AddGameForm({ onCancel, onAdded }: { onCancel: () => void; onAdded: () => void }) {
  const [gameId, setGameId] = useState("");
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const { replace } = useSettings();

  const add = async () => {
    setError(null);
    try {
      replace(await api.addManualGame(gameId, path));
      onAdded();
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  return (
    <Card padding={14}>
      <Col gap={10}>
        <div style={{ fontWeight: 600, fontSize: 13 }}>Ajouter un jeu</div>
        <Row gap={10}>
          <select aria-label="Jeu" value={gameId} onChange={(e) => setGameId(e.target.value)} style={{ ...inputStyle, minWidth: 220 }}>
            <option value="">— Choisir un jeu —</option>
            {Object.entries(GAMES).map(([id, g]) => (
              <option key={id} value={id}>{g.name}</option>
            ))}
          </select>
          <input
            aria-label="Dossier du jeu"
            placeholder="Dossier d'installation (ex. D:\Jeux\Savage Wind)"
            value={path}
            onChange={(e) => setPath(e.target.value)}
            style={{ ...inputStyle, flex: 1, fontFamily: "var(--font-mono)" }}
          />
          <Btn variant="ghost" size="sm" onClick={onCancel}>Annuler</Btn>
          <Btn variant="primary" size="sm" disabled={!gameId || !path.trim()} onClick={add}>Ajouter</Btn>
        </Row>
        {error && <Notice>{error}</Notice>}
      </Col>
    </Card>
  );
}

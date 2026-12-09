import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Badge, Btn, Card, Col, GameCover, inputStyle, Notice, Row, Shell } from "../ui/primitives";
import { GAMES } from "../data/games";
import { api, type DetectedGame, type SteamStatus } from "../lib/api";
import { libraryEntries, type Availability } from "../data/library";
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
  const [steam, setSteam] = useState<SteamStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [adding, setAdding] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const navigate = useNavigate();
  const { replace } = useSettings();

  const detect = useCallback(() => {
    setLoading(true);
    setError(null);
    Promise.all([
      api.detectGames().then(setGames),
      api.steamStatus().then(setSteam).catch(() => setSteam(null)),
    ])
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

  const open = (url: string) => api.openUrl(url).catch((e) => setError(errorMessage(e)));
  const entries = libraryEntries(games, steam);
  const ready = entries.filter((e) => e.availability === "ready").length;

  return (
    <Shell
      title="Bibliothèque"
      subtitle={loading ? "Détection en cours…" : `${ready} jeu(x) prêt(s) sur ${entries.length}`}
      actions={
        <>
          <Btn variant="ghost" size="sm" icon="↻" onClick={detect}>Lancer la détection</Btn>
          <Btn variant="ghost" size="sm" icon="+" onClick={() => setAdding("")}>Ajouter manuellement</Btn>
          <Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>+ Nouvelle session</Btn>
        </>
      }
    >
      <Col gap={16}>
        {error && <Notice>{error}</Notice>}
        {!loading && <SteamBanner steam={steam} />}
        {adding !== null && (
          <AddGameForm
            initialGameId={adding}
            onCancel={() => setAdding(null)}
            onAdded={() => {
              setAdding(null);
              detect();
            }}
          />
        )}
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))", gap: 14 }}>
          {entries.map((e) => {
            const meta = GAMES[e.gameId];
            const dim = e.availability !== "ready";
            return (
              <Card key={e.gameId} padding={0} style={{ overflow: "hidden", opacity: dim ? 0.55 : 1 }}>
                <div style={{ filter: dim ? "grayscale(1)" : undefined }}>
                  <GameCover gameId={e.gameId} ratio="16/10" />
                </div>
                <div style={{ padding: 14 }}>
                  <Row gap={8} style={{ justifyContent: "space-between" }}>
                    <div style={{ fontWeight: 600, fontSize: 14 }}>{meta.name}</div>
                    <Badge variant={STATE[e.availability].variant} size="xs">{STATE[e.availability].label}</Badge>
                  </Row>
                  <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginTop: 4 }}>
                    {e.found.length > 0 ? e.found.map((f) => LAUNCHER_LABEL[f.launcher] ?? f.launcher).join(", ") : meta.platform}
                  </div>
                  {e.found[0] && (
                    <div title={e.found[0].install_path} style={{
                      fontSize: 10.5, color: "var(--color-text-dim)", marginTop: 4, fontFamily: "var(--font-mono)",
                      overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
                    }}>{e.found[0].install_path}</div>
                  )}
                  <Row gap={8} style={{ marginTop: 10, flexWrap: "wrap" }}>
                    {e.found.some((f) => f.launcher === "manual") && (
                      <Btn variant="ghost" size="sm" onClick={() => remove(e.gameId)}>Retirer</Btn>
                    )}
                    {e.availability === "in_account" && e.steamAppId && (
                      <Btn variant="primary" size="sm" onClick={() => open(`steam://install/${e.steamAppId}`)}>Installer avec Steam</Btn>
                    )}
                    {e.availability === "missing" && e.steamAppId && (
                      <Btn variant="ghost" size="sm" onClick={() => open(`steam://store/${e.steamAppId}`)}>Voir sur Steam</Btn>
                    )}
                    {e.availability === "missing" && !e.steamAppId && (
                      <Btn variant="ghost" size="sm" onClick={() => setAdding(e.gameId)}>Je l'ai : ajouter</Btn>
                    )}
                  </Row>
                </div>
              </Card>
            );
          })}
        </div>
      </Col>
    </Shell>
  );
}

const STATE: Record<Availability, { label: string; variant: "success" | "warning" | "muted" }> = {
  ready: { label: "Prêt", variant: "success" },
  in_account: { label: "Sur ton compte", variant: "warning" },
  missing: { label: "Pas trouvé", variant: "muted" },
};

function SteamBanner({ steam }: { steam: SteamStatus | null }) {
  if (!steam?.steam_found) {
    return <Notice kind="info">Steam n'est pas installé sur ce PC (ou introuvable) : les jeux Steam ne peuvent pas être détectés.</Notice>;
  }
  if (!steam.account) {
    return <Notice kind="info">Steam est installé, mais aucun compte n'y est connecté. Ouvre Steam et connecte-toi, puis relance la détection.</Notice>;
  }
  const name = steam.account.persona_name || steam.account.account_name;
  return (
    <Notice kind="success">
      Compte Steam connecté automatiquement : {name}. Les jeux de ton compte sont reconnus sans mot de passe, depuis Steam sur ce PC.
    </Notice>
  );
}

function AddGameForm({ initialGameId, onCancel, onAdded }: { initialGameId: string; onCancel: () => void; onAdded: () => void }) {
  const [gameId, setGameId] = useState(initialGameId);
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

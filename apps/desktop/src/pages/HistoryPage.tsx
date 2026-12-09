import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Badge, Btn, Card, Col, EmptyState, Notice, Progress, Row, Shell } from "../ui/primitives";
import { GAMES, gameIdOf } from "../data/games";
import { api, type PastSession } from "../lib/api";
import { errorMessage } from "../lib/session";
import { useSettings } from "../lib/settings";

export default function HistoryPage() {
  const [sessions, setSessions] = useState<PastSession[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [spoiler, setSpoiler] = useState<{ id: string; text: string } | null>(null);
  const { settings } = useSettings();
  const navigate = useNavigate();

  const load = useCallback(() => {
    api
      .listHistory()
      .then(setSessions)
      .catch((e) => setError(errorMessage(e)))
      .finally(() => setLoading(false));
  }, []);
  useEffect(load, [load]);

  const resume = async (id: string) => {
    setBusy(id);
    setError(null);
    try {
      const info = await api.resumeSession(id, settings.default_port);
      navigate(`/session/${info.session_id}`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const showSpoiler = async (id: string) => {
    try {
      setSpoiler({ id, text: await api.readSpoiler(id) });
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  return (
    <Shell
      title="Historique"
      subtitle={loading ? "Chargement…" : `${sessions.length} session(s) enregistrée(s)`}
      actions={<Btn variant="ghost" size="sm" icon="↻" onClick={load}>Actualiser</Btn>}
    >
      <Col gap={14}>
        {error && <Notice>{error}</Notice>}
        {spoiler && (
          <Card padding={0}>
            <Row gap={8} style={{ padding: "10px 14px", borderBottom: "1px solid var(--color-border)" }}>
              <span style={{ fontWeight: 600, fontSize: 13 }}>Spoiler · {spoiler.id}</span>
              <Btn variant="ghost" size="sm" style={{ marginLeft: "auto" }} onClick={() => setSpoiler(null)}>Fermer</Btn>
            </Row>
            <pre style={{
              margin: 0, padding: 14, maxHeight: 360, overflow: "auto",
              fontFamily: "var(--font-mono)", fontSize: 11.5, whiteSpace: "pre-wrap",
            }}>{spoiler.text}</pre>
          </Card>
        )}
        {!loading && sessions.length === 0 ? (
          <EmptyState
            title="Aucune session passée"
            message="Chaque session créée est enregistrée ici : tu pourras la relancer là où elle s'était arrêtée."
            action={<Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>Nouvelle session</Btn>}
          />
        ) : (
          sessions.map((s) => {
            const checked = s.players.reduce((n, p) => n + p.checked, 0);
            const total = s.players.reduce((n, p) => n + p.total, 0);
            const done = s.players.length > 0 && s.players.every((p) => p.goal);
            return (
              <Card key={s.session_id} padding={14}>
                <Row gap={10} align="flex-start">
                  <Col gap={6} style={{ flex: 1, minWidth: 0 }}>
                    <Row gap={8}>
                      <span style={{ fontFamily: "var(--font-mono)", fontWeight: 600, fontSize: 13 }}>{s.session_id}</span>
                      {s.running && <Badge variant="success">En cours</Badge>}
                      {done && <Badge variant="accent">Terminée</Badge>}
                      <span style={{ fontSize: 11, color: "var(--color-text-muted)" }}>
                        {s.created ? new Date(s.created * 1000).toLocaleString("fr-FR") : ""}
                      </span>
                    </Row>
                    <div style={{ fontSize: 12, color: "var(--color-text-muted)" }}>
                      {s.players.map((p) => `${p.name} (${GAMES[gameIdOf(p.game)]?.short ?? p.game})${p.goal ? " ✓" : ""}`).join(" · ")}
                    </div>
                    <Row gap={8}>
                      <div style={{ flex: 1 }}><Progress value={total ? (100 * checked) / total : 0} /></div>
                      <span style={{ fontFamily: "var(--font-mono)", fontSize: 11 }}>{checked}/{total}</span>
                    </Row>
                  </Col>
                  <Col gap={6}>
                    {s.running ? (
                      <Btn variant="primary" size="sm" onClick={() => navigate(`/session/${s.session_id}`)}>Ouvrir</Btn>
                    ) : (
                      <Btn variant="primary" size="sm" disabled={busy !== null} onClick={() => resume(s.session_id)}>
                        {busy === s.session_id ? "Lancement…" : "Relancer"}
                      </Btn>
                    )}
                    <Btn variant="ghost" size="sm" disabled={!s.has_spoiler} onClick={() => showSpoiler(s.session_id)}>Spoiler</Btn>
                    <Btn variant="ghost" size="sm" onClick={() => api.openSessionFolder(s.session_id).catch((e) => setError(errorMessage(e)))}>Dossier</Btn>
                  </Col>
                </Row>
              </Card>
            );
          })
        )}
      </Col>
    </Shell>
  );
}

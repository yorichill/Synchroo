import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate, useParams } from "react-router-dom";
import { Badge, Btn, Card, Col, EmptyState, Progress, Row, Section, Shell, StatusDot } from "../ui/primitives";
import { GAMES } from "../data/games";
import {
  errorMessage,
  formatTime,
  playerStatus,
  progressPercent,
  STATUS_LABEL,
  type SessionState,
} from "../lib/session";

const POLL_MS = 1000;

export default function SessionPage() {
  const { id } = useParams();
  const navigate = useNavigate();
  const [state, setState] = useState<SessionState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);

  // From the sidebar (no id): open the running session if there is one.
  useEffect(() => {
    if (id) return;
    invoke<string[]>("list_sessions")
      .then((ids) => ids.length > 0 && navigate(`/session/${ids[0]}`, { replace: true }))
      .catch(() => undefined);
  }, [id, navigate]);

  useEffect(() => {
    if (!id) return;
    let cancelled = false;
    const refresh = () =>
      invoke<SessionState>("get_session_state", { sessionId: id })
        .then((s) => {
          if (!cancelled) {
            setState(s);
            setError(null);
          }
        })
        .catch((e) => !cancelled && setError(errorMessage(e)));
    refresh();
    const timer = setInterval(refresh, POLL_MS);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [id]);

  if (!id) {
    return (
      <Shell title="Session active" subtitle="Aucune session en cours" padBody={false}>
        <EmptyState
          title="Pas de session en cours"
          message="Crée une nouvelle session, ou rejoins-en une avec un code."
          action={
            <Row gap={8}>
              <Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>Nouvelle session</Btn>
              <Btn variant="ghost" size="sm" onClick={() => navigate("/session/join")}>Rejoindre</Btn>
            </Row>
          }
        />
      </Shell>
    );
  }

  const stop = async () => {
    setStopping(true);
    try {
      await invoke("stop_server", { sessionId: id });
      navigate("/session");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setStopping(false);
    }
  };

  const players = state?.room.players ?? [];
  const events = state?.room.events ?? [];
  const connected = players.filter((p) => p.connected).length;

  return (
    <Shell
      title={`Session ${id}`}
      subtitle={
        error
          ? error
          : `${connected}/${players.length} joueur${players.length > 1 ? "s" : ""} connecté${connected > 1 ? "s" : ""}`
      }
      actions={
        <>
          <Badge variant={error ? "error" : "success"}>
            <Row gap={4}>
              <StatusDot status={error ? "offline" : "connected"} pulse={!error} /> {error ? "Hors ligne" : "En ligne"}
            </Row>
          </Badge>
          {state && (
            <Btn
              variant="ghost"
              size="sm"
              onClick={() => navigator.clipboard?.writeText(`localhost:${state.port}`)}
            >
              Copier l'adresse
            </Btn>
          )}
          <Btn variant="danger" size="sm" disabled={stopping || !!error} onClick={stop}>
            {stopping ? "Arrêt…" : "Arrêter"}
          </Btn>
        </>
      }
    >
      <div style={{ display: "grid", gridTemplateColumns: "340px 1fr", gap: 20 }}>
        <Col gap={16}>
          <Section label={`Joueurs · ${players.length}`}>
            <Col gap={8}>
              {players.map((p) => {
                const status = playerStatus(p);
                return (
                  <Card key={p.slot} padding={12}>
                    <Col gap={8}>
                      <Row gap={8}>
                        <StatusDot status={status} pulse={status === "playing"} />
                        <span style={{ fontWeight: 600, fontSize: 13 }}>{p.name}</span>
                        <span style={{ marginLeft: "auto", fontSize: 11, color: "var(--color-text-muted)" }}>
                          {GAMES[gameIdOf(p.game)]?.short ?? p.game}
                        </span>
                      </Row>
                      <Progress value={progressPercent(p)} />
                      <Row gap={6}>
                        <span style={{ fontSize: 11, color: "var(--color-text-muted)" }}>{STATUS_LABEL[status]}</span>
                        <span style={{ marginLeft: "auto", fontFamily: "var(--font-mono)", fontSize: 11 }}>
                          {p.checked}/{p.total_locations} · {p.received} reçus
                        </span>
                      </Row>
                    </Col>
                  </Card>
                );
              })}
            </Col>
          </Section>

          <Section label="Réseau">
            <Card padding={14}>
              <Col gap={6}>
                <InfoRow label="Port" value={state ? String(state.port) : "—"} />
                <InfoRow label="Seed" value={state?.room.seed_name ?? "—"} />
                <InfoRow label="Dossier" value={state?.dir ?? "—"} />
              </Col>
              <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginTop: 10, lineHeight: 1.5 }}>
                Les joueurs se connectent depuis leur client Archipelago avec l'adresse de cette machine et ce port.
              </div>
            </Card>
          </Section>
        </Col>

        <Col gap={16}>
          <Section label="Journal">
            <Card padding={0}>
              <div style={{
                padding: 16, minHeight: 280, maxHeight: 520, overflowY: "auto",
                fontFamily: "var(--font-mono)", fontSize: 12,
                display: "flex", flexDirection: "column", gap: 6,
              }}>
                {events.length === 0 ? (
                  <span style={{ color: "var(--color-text-muted)" }}>En attente d'événements…</span>
                ) : (
                  [...events].reverse().map((e, i) => (
                    <span key={`${e.time}-${i}`}>
                      <span style={{ color: "var(--color-text-dim)" }}>[{formatTime(e.time)}]</span>{" "}
                      <span style={{ color: e.kind === "ItemSend" ? "var(--color-text)" : "var(--color-text-muted)" }}>
                        {e.text}
                      </span>
                    </span>
                  ))
                )}
              </div>
            </Card>
          </Section>
        </Col>
      </div>
    </Shell>
  );
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <Row gap={6}>
      <span style={{ fontSize: 11, color: "var(--color-text-muted)", width: 60 }}>{label}</span>
      <span style={{ fontFamily: "var(--font-mono)", fontSize: 12, overflow: "hidden", textOverflow: "ellipsis" }}>
        {value}
      </span>
    </Row>
  );
}

/** Archipelago game name ("Hollow Knight") → launcher catalogue id ("hollow-knight"). */
function gameIdOf(apName: string): string {
  const entry = Object.entries(GAMES).find(([, g]) => g.name === apName);
  return entry ? entry[0] : apName;
}

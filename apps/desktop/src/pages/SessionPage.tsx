import { useEffect, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { Badge, Btn, Card, Col, EmptyState, Progress, Row, Section, Shell, StatusDot } from "../ui/primitives";
import { GAMES, gameIdOf } from "../data/games";
import { api, shareAddress } from "../lib/api";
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
  const [localIp, setLocalIp] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    api.networkInfo().then((n) => setLocalIp(n.local_ip)).catch(() => undefined);
  }, []);

  // From the sidebar (no id): open the running session if there is one.
  useEffect(() => {
    if (id) return;
    api.listSessions()
      .then((ids) => ids.length > 0 && navigate(`/session/${ids[0]}`, { replace: true }))
      .catch(() => undefined);
  }, [id, navigate]);

  useEffect(() => {
    if (!id) return;
    let cancelled = false;
    const refresh = () =>
      api.sessionState(id)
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
          message="Crée une nouvelle session, relance-en une depuis l'historique, ou rejoins celle d'un ami."
          action={
            <Row gap={8}>
              <Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>Nouvelle session</Btn>
              <Btn variant="ghost" size="sm" onClick={() => navigate("/history")}>Historique</Btn>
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
      await api.stopServer(id);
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
  const hints = state?.room.hints ?? [];
  const address = state ? shareAddress(localIp, state.port) : "";
  const copy = (text: string) => {
    navigator.clipboard?.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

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
            <Btn variant="ghost" size="sm" onClick={() => copy(address)}>
              {copied ? "Copié ✓" : "Copier l'adresse"}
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
                          {p.checked}/{p.total_locations} · {p.received} reçus{p.deaths ? ` · 💀 ${p.deaths}` : ""}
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
                <InfoRow label="Adresse" value={address || "—"} />
                <InfoRow label="Seed" value={state?.room.seed_name ?? "—"} />
                <InfoRow label="Dossier" value={state?.dir ?? "—"} />
              </Col>
              <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginTop: 10, lineHeight: 1.5 }}>
                Les joueurs se connectent depuis le client de leur jeu avec cette adresse
                (réseau local). Depuis Internet : ton IP publique et ce port, redirigé sur ta box.
              </div>
              <Row gap={6} style={{ marginTop: 10, flexWrap: "wrap" }}>
                <Btn variant="ghost" size="sm" onClick={() => api.openSessionFolder(id).catch((e) => setError(errorMessage(e)))}>
                  Ouvrir le dossier
                </Btn>
                {state?.has_patches && (
                  <Btn variant="ghost" size="sm" onClick={() => api.openSessionFolder(id, true).catch((e) => setError(errorMessage(e)))}>
                    Patchs à envoyer
                  </Btn>
                )}
                {state?.overlay_url && (
                  <Btn variant="ghost" size="sm" onClick={() => navigate("/overlay")}>Overlay OBS</Btn>
                )}
              </Row>
            </Card>
          </Section>

          <Section
            label={`Indices · ${hints.length}`}
            action={hints.length > 0 ? <Btn variant="ghost" size="sm" onClick={() => navigate("/hints")}>Tout voir</Btn> : undefined}
          >
            <Card padding={12}>
              {hints.length === 0 ? (
                <span style={{ fontSize: 12, color: "var(--color-text-muted)" }}>
                  Aucun indice pour l'instant (les joueurs en demandent avec !hint).
                </span>
              ) : (
                <Col gap={6}>
                  {hints.slice(-4).reverse().map((h, i) => (
                    <span key={i} style={{ fontSize: 12, opacity: h.found ? 0.5 : 1 }}>
                      <b>{h.item}</b> de {h.receiver} : {h.location} ({h.finder})
                    </span>
                  ))}
                </Col>
              )}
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

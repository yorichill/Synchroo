import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Badge, Btn, Card, Col, Field, inputStyle, Notice, Progress, Row, Section, Shell, StatusDot } from "../ui/primitives";
import { GAMES, gameIdOf } from "../data/games";
import { api, shareAddress } from "../lib/api";
import { formatTime } from "../lib/session";
import { useJoin } from "../lib/join";
import { useSettings } from "../lib/settings";

/**
 * Follow a session (hosted here or by a friend) from the launcher: the room's
 * messages, chat and !commands, your received items and hints. The game itself
 * connects from its own client (mod, BizHawk Client, Savage Wind…).
 */
export default function JoinSessionPage() {
  const { state, client } = useJoin();
  const { settings } = useSettings();
  const [address, setAddress] = useState("");
  const [slot, setSlot] = useState(settings.display_name);
  const [password, setPassword] = useState("");
  const [chat, setChat] = useState("");
  const [localSession, setLocalSession] = useState<string | null>(null);
  const logRef = useRef<HTMLDivElement>(null);
  const navigate = useNavigate();

  useEffect(() => {
    if (!slot && settings.display_name) setSlot(settings.display_name);
  }, [settings.display_name, slot]);

  // offer the session hosted on this computer, if any
  useEffect(() => {
    api
      .listSessions()
      .then(async (ids) => {
        if (ids.length === 0) return;
        const s = await api.sessionState(ids[0]);
        setLocalSession(shareAddress("localhost", s.port));
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    logRef.current?.scrollTo({ top: logRef.current.scrollHeight });
  }, [state.messages.length]);

  const busy = state.status === "connecting";
  const live = state.status === "connected";
  const me = state.players.find((p) => p.slot === state.slot);
  const total = state.checked + state.missing;

  const send = () => {
    client.say(chat);
    setChat("");
  };

  if (!live) {
    return (
      <Shell title="Rejoindre une session" subtitle="Suis une partie : messages, chat, objets reçus et indices">
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 18, maxWidth: 900 }}>
          <Card padding={20}>
            <Col gap={12}>
              <div style={{ fontSize: 11, letterSpacing: 1.5, fontWeight: 700, color: "var(--color-text-muted)", textTransform: "uppercase" }}>
                Se connecter
              </div>
              <Field label="Adresse du serveur" placeholder="192.168.1.20:38281" mono value={address} onChange={setAddress} />
              <Field label="Nom du slot" placeholder="Ton nom dans la session" value={slot} onChange={setSlot} />
              <Field label="Mot de passe (optionnel)" type="password" value={password} onChange={setPassword} />
              {state.error && <Notice>{state.error}</Notice>}
              {state.status === "closed" && <Notice kind="info">Le serveur a fermé la connexion.</Notice>}
              <Row gap={8}>
                <Btn variant="primary" disabled={!address.trim() || !slot.trim() || busy} onClick={() => client.connect(address, slot, password)}>
                  {busy ? "Connexion…" : "Rejoindre ↗"}
                </Btn>
                {localSession && (
                  <Btn variant="ghost" onClick={() => setAddress(localSession)}>Ma session ({localSession})</Btn>
                )}
              </Row>
            </Col>
          </Card>
          <Card padding={20}>
            <Col gap={10}>
              <div style={{ fontSize: 11, letterSpacing: 1.5, fontWeight: 700, color: "var(--color-text-muted)", textTransform: "uppercase" }}>
                Comment ça marche
              </div>
              <div style={{ fontSize: 12.5, lineHeight: 1.6, color: "var(--color-text-muted)" }}>
                Ton <b>jeu</b> se connecte depuis son propre client (mod Hollow Knight, client Elden
                Ring, Savage Wind pour BotW, BizHawk Client pour OoT), avec la même adresse et
                le même nom de slot.
                <br /><br />
                Ici, Synchro se connecte en plus comme <b>suivi</b> : il voit tout ce qui se passe,
                te montre tes objets reçus et tes indices, et te permet de discuter et
                d'utiliser les commandes (<code>!hint objet</code>, <code>!path objet</code>, <code>!players</code>,
                <code>!remaining</code>, <code>!release</code>…). Il fonctionne avec tout serveur
                Synchro ou Archipelago.
              </div>
            </Col>
          </Card>
        </div>
      </Shell>
    );
  }

  return (
    <Shell
      title={`${me?.name ?? "Session"} · ${me?.game ?? ""}`}
      subtitle={`Connecté à ${state.url}`}
      actions={
        <>
          <Badge variant="success"><Row gap={4}><StatusDot status="connected" pulse /> En ligne</Row></Badge>
          <Btn variant="ghost" size="sm" onClick={() => navigate("/hints")}>Indices ({state.hints.length})</Btn>
          <Btn variant="danger" size="sm" onClick={() => client.disconnect()}>Se déconnecter</Btn>
        </>
      }
    >
      <div style={{ display: "grid", gridTemplateColumns: "320px 1fr", gap: 20 }}>
        <Col gap={16}>
          <Section label="Ma progression">
            <Card padding={14}>
              <Col gap={8}>
                <Progress value={total ? (100 * state.checked) / total : 0} />
                <Row gap={6}>
                  <span style={{ fontSize: 12 }}>{state.checked}/{total} checks</span>
                  <span style={{ marginLeft: "auto", fontSize: 12, color: "var(--color-text-muted)" }}>
                    {state.hintPoints} point(s) d'indice
                  </span>
                </Row>
              </Col>
            </Card>
          </Section>
          <Section label={`Objets reçus · ${state.received.length}`}>
            <Card padding={0}>
              <div style={{ maxHeight: 260, overflowY: "auto", padding: 12, display: "flex", flexDirection: "column", gap: 4 }}>
                {state.received.length === 0 ? (
                  <span style={{ fontSize: 12, color: "var(--color-text-muted)" }}>Rien pour l'instant.</span>
                ) : (
                  [...state.received].reverse().map((it, i) => (
                    <span key={i} style={{ fontSize: 12 }}>
                      <b>{client.itemName(it)}</b>
                      <span style={{ color: "var(--color-text-muted)" }}>
                        {it.player === 0 ? " · départ" : ` · de ${client.playerName(it.player)}`}
                      </span>
                    </span>
                  ))
                )}
              </div>
            </Card>
          </Section>
          <Section label={`Joueurs · ${state.players.length}`}>
            <Card padding={12}>
              <Col gap={6}>
                {state.players.map((p) => (
                  <Row key={p.slot} gap={8}>
                    <span style={{ fontSize: 12.5, fontWeight: p.slot === state.slot ? 600 : 400 }}>{p.name}</span>
                    <span style={{ marginLeft: "auto", fontSize: 11, color: "var(--color-text-muted)" }}>
                      {GAMES[gameIdOf(p.game)]?.short ?? p.game}
                    </span>
                  </Row>
                ))}
              </Col>
            </Card>
          </Section>
        </Col>

        <Section label="Messages">
          <Card padding={0}>
            <div ref={logRef} style={{
              padding: 16, height: 420, overflowY: "auto",
              fontFamily: "var(--font-mono)", fontSize: 12,
              display: "flex", flexDirection: "column", gap: 6,
            }}>
              {state.messages.map((m, i) => (
                <span key={i}>
                  <span style={{ color: "var(--color-text-dim)" }}>[{formatTime(m.time)}]</span>{" "}
                  <span style={{ color: m.kind === "CommandResult" ? "var(--color-accent)" : m.kind === "Chat" ? "var(--color-text)" : "var(--color-text-muted)", whiteSpace: "pre-wrap" }}>
                    {m.text}
                  </span>
                </span>
              ))}
            </div>
            <Row gap={8} style={{ padding: 12, borderTop: "1px solid var(--color-border)" }}>
              <input
                aria-label="Message"
                placeholder="Message, ou !hint objet, !path objet, !players, !remaining…"
                value={chat}
                onChange={(e) => setChat(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && send()}
                style={{ ...inputStyle, flex: 1 }}
              />
              <Btn variant="primary" size="sm" disabled={!chat.trim()} onClick={send}>Envoyer</Btn>
            </Row>
          </Card>
        </Section>
      </div>
    </Shell>
  );
}

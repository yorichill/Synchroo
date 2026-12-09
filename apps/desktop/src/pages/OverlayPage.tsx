import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Btn, Card, Col, EmptyState, inputStyle, Row, Section, Shell } from "../ui/primitives";
import { api } from "../lib/api";
import { useSettings } from "../lib/settings";

/** Overlay layouts, with the browser-source size that fits each in OBS. */
const VIEWS: { key: string; label: string; help: string; size: [number, number] }[] = [
  { key: "full", label: "Complet", help: "Chrono, objectifs atteints, chaque joueur et le fil d'événements", size: [360, 520] },
  { key: "goals", label: "Course aux objectifs", help: "Classement : ceux qui ont fini d'abord (avec leur temps), puis par progression", size: [360, 420] },
  { key: "player", label: "Un joueur", help: "Pour ton stream : ta progression et tes derniers objets reçus", size: [360, 320] },
  { key: "bar", label: "Bandeau", help: "Une ligne en bas de l'écran : chrono, % de chacun, dernier événement", size: [1920, 48] },
  { key: "feed", label: "Fil seul", help: "Seulement les derniers objets envoyés, victoires et indices", size: [360, 260] },
];

const KINDS: { key: string; label: string }[] = [
  { key: "ItemSend", label: "Objets envoyés" },
  { key: "Goal", label: "Victoires" },
  { key: "Hint", label: "Indices" },
  { key: "Join", label: "Connexions" },
  { key: "Chat", label: "Chat" },
  { key: "DeathLink", label: "Morts (DeathLink)" },
  { key: "TrapLink", label: "Pièges (TrapLink)" },
];

export default function OverlayPage() {
  const [sessions, setSessions] = useState<{ id: string; url: string | null; players: string[] }[] | null>(null);
  const [view, setView] = useState("full");
  const [player, setPlayer] = useState("");
  const [timer, setTimer] = useState(true);
  const [celebrate, setCelebrate] = useState(true);
  const [progression, setProgression] = useState(false);
  const [transparent, setTransparent] = useState(false);
  const [scale, setScale] = useState(1);
  const [lines, setLines] = useState(5);
  const [kinds, setKinds] = useState<string[]>(["ItemSend", "Goal", "DeathLink"]);
  const [copied, setCopied] = useState(false);
  const { settings } = useSettings();
  const navigate = useNavigate();

  useEffect(() => {
    api
      .listSessions()
      .then((ids) => Promise.all(ids.map((id) => api.sessionState(id))))
      .then((states) =>
        setSessions(states.map((s) => ({ id: s.session_id, url: s.overlay_url, players: s.room.players.map((p) => p.name) }))),
      )
      .catch(() => setSessions([]));
  }, []);

  const current = sessions?.find((s) => s.url);
  const chosen = VIEWS.find((v) => v.key === view) ?? VIEWS[0];
  const focus = view === "player" ? player || current?.players[0] || "" : "";
  const params = new URLSearchParams({ view, events: String(lines), kinds: kinds.join(",") });
  if (focus) params.set("player", focus);
  if (!timer) params.set("timer", "0");
  if (!celebrate) params.set("celebrate", "0");
  if (progression && view === "player") params.set("progression", "1");
  if (transparent) params.set("bg", "0");
  if (scale !== 1) params.set("scale", String(scale));
  const url = current?.url ? `${current.url}?${params}` : null;

  if (!settings.overlay_enabled) {
    return (
      <Shell title="Overlay OBS" subtitle="Désactivé">
        <EmptyState
          title="Overlay désactivé"
          message="Active-le dans les paramètres : une page web à mettre en Source navigateur dans OBS."
          action={<Btn variant="primary" size="sm" onClick={() => navigate("/settings")}>Paramètres</Btn>}
        />
      </Shell>
    );
  }

  if (sessions !== null && !url) {
    return (
      <Shell title="Overlay OBS" subtitle="Lance une session pour activer l'overlay">
        <EmptyState
          title="Overlay indisponible"
          message="L'overlay montre les joueurs et les derniers événements d'une session hébergée ici. Son adresse s'affichera dès qu'une session sera lancée."
          action={<Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>Nouvelle session</Btn>}
        />
      </Shell>
    );
  }

  return (
    <Shell title="Overlay OBS" subtitle={current ? `Session ${current.id}` : "Chargement…"}>
      <div style={{ display: "grid", gridTemplateColumns: view === "bar" ? "1fr" : "1fr 380px", gap: 20 }}>
        <Col gap={16}>
          <Section label="Adresse à mettre dans OBS">
            <Card padding={14}>
              <Row gap={8}>
                <input readOnly value={url ?? ""} style={{ ...inputStyle, flex: 1, fontFamily: "var(--font-mono)" }} />
                <Btn
                  variant="primary"
                  size="sm"
                  disabled={!url}
                  onClick={() => {
                    if (!url) return;
                    navigator.clipboard?.writeText(url);
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  }}
                >{copied ? "Copié ✓" : "Copier"}</Btn>
              </Row>
              <div style={{ fontSize: 12, color: "var(--color-text-muted)", marginTop: 10, lineHeight: 1.6 }}>
                Dans OBS : Sources → + → <b>Navigateur</b> → colle l'adresse, largeur {Math.round(chosen.size[0] * scale)},
                hauteur {Math.round(chosen.size[1] * scale)}. Le fond de la page est transparent. Tu peux ajouter
                plusieurs overlays (par exemple le bandeau et la vue de ton joueur).
              </div>
            </Card>
          </Section>
          <Section label="Disposition">
            <Card padding={14}>
              <Col gap={8}>
                {VIEWS.map((v) => (
                  <label key={v.key} style={{ display: "flex", gap: 10, alignItems: "flex-start", cursor: "pointer" }}>
                    <input type="radio" name="view" checked={view === v.key} onChange={() => setView(v.key)} style={{ marginTop: 3 }} />
                    <span>
                      <span style={{ fontSize: 13, fontWeight: 600 }}>{v.label}</span>
                      <span style={{ display: "block", fontSize: 11.5, color: "var(--color-text-muted)" }}>{v.help}</span>
                    </span>
                  </label>
                ))}
                {view === "player" && (
                  <Row gap={10} style={{ marginTop: 6 }}>
                    <span style={{ fontSize: 12.5, width: 140 }}>Joueur suivi</span>
                    <select value={focus} onChange={(e) => setPlayer(e.target.value)} style={inputStyle}>
                      {(current?.players ?? []).map((n) => <option key={n} value={n}>{n}</option>)}
                    </select>
                  </Row>
                )}
              </Col>
            </Card>
          </Section>
          <Section label="Contenu">
            <Card padding={14}>
              <Col gap={12}>
                <Row gap={8} style={{ flexWrap: "wrap" }}>
                  <Btn variant={timer ? "primary" : "ghost"} size="sm" onClick={() => setTimer(!timer)}>Chrono</Btn>
                  <Btn variant={celebrate ? "primary" : "ghost"} size="sm" onClick={() => setCelebrate(!celebrate)}>Annonce des victoires</Btn>
                  {view === "player" && (
                    <Btn variant={progression ? "primary" : "ghost"} size="sm" onClick={() => setProgression(!progression)}>Objets importants seulement</Btn>
                  )}
                  <Btn variant={transparent ? "primary" : "ghost"} size="sm" onClick={() => setTransparent(!transparent)}>Sans fond</Btn>
                </Row>
                <Row gap={10}>
                  <span style={{ fontSize: 12.5, width: 140 }}>Taille</span>
                  <select value={scale} onChange={(e) => setScale(Number(e.target.value))} style={inputStyle}>
                    {[0.8, 1, 1.25, 1.5, 2].map((v) => <option key={v} value={v}>{Math.round(v * 100)} %</option>)}
                  </select>
                </Row>
                <Row gap={10}>
                  <span style={{ fontSize: 12.5, width: 140 }}>Lignes d'événements</span>
                  <input
                    type="number"
                    min={0}
                    max={15}
                    value={lines}
                    onChange={(e) => setLines(Math.max(0, Math.min(15, Number(e.target.value) || 0)))}
                    style={{ ...inputStyle, width: 70 }}
                  />
                </Row>
                <Row gap={8} style={{ flexWrap: "wrap" }}>
                  {KINDS.map((k) => {
                    const on = kinds.includes(k.key);
                    return (
                      <Btn
                        key={k.key}
                        variant={on ? "primary" : "ghost"}
                        size="sm"
                        onClick={() => setKinds((cur) => (on ? cur.filter((x) => x !== k.key) : [...cur, k.key]))}
                      >{k.label}</Btn>
                    );
                  })}
                </Row>
              </Col>
            </Card>
          </Section>
        </Col>
        <Section label="Aperçu">
          <Card padding={0} style={{ background: "repeating-conic-gradient(#2a2a3a 0% 25%, #1a1a24 0% 50%) 50% / 20px 20px" }}>
            {url && (
              <iframe
                title="Aperçu de l'overlay"
                src={url}
                style={{ width: "100%", height: view === "bar" ? 70 : Math.min(560, chosen.size[1] * scale + 20), border: "none" }}
              />
            )}
          </Card>
        </Section>
      </div>
    </Shell>
  );
}

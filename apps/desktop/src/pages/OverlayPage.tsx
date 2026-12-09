import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Btn, Card, Col, EmptyState, inputStyle, Row, Section, Shell } from "../ui/primitives";
import { api } from "../lib/api";
import { useSettings } from "../lib/settings";

const KINDS: { key: string; label: string }[] = [
  { key: "ItemSend", label: "Objets envoyés" },
  { key: "Goal", label: "Victoires" },
  { key: "Hint", label: "Indices" },
  { key: "Join", label: "Connexions" },
  { key: "Chat", label: "Chat" },
];

export default function OverlayPage() {
  const [sessions, setSessions] = useState<{ id: string; url: string | null }[] | null>(null);
  const [lines, setLines] = useState(5);
  const [kinds, setKinds] = useState<string[]>(["ItemSend", "Goal"]);
  const [copied, setCopied] = useState(false);
  const { settings } = useSettings();
  const navigate = useNavigate();

  useEffect(() => {
    api
      .listSessions()
      .then((ids) => Promise.all(ids.map((id) => api.sessionState(id))))
      .then((states) => setSessions(states.map((s) => ({ id: s.session_id, url: s.overlay_url }))))
      .catch(() => setSessions([]));
  }, []);

  const current = sessions?.find((s) => s.url);
  const params = new URLSearchParams({ events: String(lines), kinds: kinds.join(",") });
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
      <div style={{ display: "grid", gridTemplateColumns: "1fr 380px", gap: 20 }}>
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
                Dans OBS : Sources → + → <b>Navigateur</b> → colle l'adresse, largeur 360, hauteur 400.
                Le fond est transparent.
              </div>
            </Card>
          </Section>
          <Section label="Contenu">
            <Card padding={14}>
              <Col gap={12}>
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
            {url && <iframe title="Aperçu de l'overlay" src={url} style={{ width: "100%", height: 400, border: "none" }} />}
          </Card>
        </Section>
      </div>
    </Shell>
  );
}

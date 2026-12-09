import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  Btn,
  Card,
  Col,
  inputStyle,
  Notice,
  Row,
  Section,
  Shell,
  Toggle,
} from "../ui/primitives";
import { GAMES, needsArchipelago } from "../data/games";
import WorldsPanel from "../components/WorldsPanel";
import { api, parseSeed, randomSeed } from "../lib/api";
import { errorMessage } from "../lib/session";
import { useSettings } from "../lib/settings";

interface Slot {
  name: string;
  game: string;
}

interface Switches {
  death_link: boolean;
  free_hints: boolean;
  race: boolean;
  release_on_goal: boolean;
}

const MAX_SLOTS = 8;

const SWITCHES: { key: keyof Switches; label: string; help: string }[] = [
  {
    key: "death_link",
    label: "Death link",
    help: "Quand un joueur meurt, tous les autres meurent aussi (Hollow Knight, Silksong, Elden Ring, OoT ; BotW l'active dans son launcher).",
  },
  { key: "free_hints", label: "Indices gratuits", help: "!hint ne coûte aucun point." },
  { key: "race", label: "Mode course", help: "Aucun spoiler n'est gardé : personne ne peut voir la solution." },
  {
    key: "release_on_goal",
    label: "Libérer à la victoire",
    help: "Quand un joueur finit, les objets restant dans son monde partent aux autres. Sinon il peut le faire avec !release.",
  },
];

export default function CreateSessionPage() {
  const { settings } = useSettings();
  const [slots, setSlots] = useState<Slot[]>([]);
  const [port, setPort] = useState(String(settings.default_port));
  const [password, setPassword] = useState("");
  const [apDir, setApDir] = useState(settings.archipelago_dir);
  const [seedText, setSeedText] = useState("");
  const [switches, setSwitches] = useState<Switches>({
    death_link: false,
    free_hints: false,
    race: false,
    release_on_goal: true,
  });
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const navigate = useNavigate();

  // settings arrive after the first render
  useEffect(() => setPort(String(settings.default_port)), [settings.default_port]);
  useEffect(() => setApDir(settings.archipelago_dir), [settings.archipelago_dir]);

  const viaArchipelago = needsArchipelago(slots.map((s) => s.game));
  const archipelagoGames = [
    ...new Set(slots.filter((s) => GAMES[s.game]?.generator === "archipelago").map((s) => GAMES[s.game].name)),
  ];
  const portNumber = Number(port);
  const portValid = Number.isInteger(portNumber) && portNumber > 0 && portNumber < 65536;
  const seed = seedText.trim() ? parseSeed(seedText) : null;
  const seedValid = !seedText.trim() || seed !== null;
  const ready = slots.length > 0 && slots.every((s) => s.name.trim() && s.game) && portValid && seedValid;

  const addSlot = () => setSlots((s) => (s.length < MAX_SLOTS ? [...s, { name: "", game: "" }] : s));
  const removeSlot = (i: number) => setSlots((s) => s.filter((_, idx) => idx !== i));
  const updateSlot = (i: number, field: keyof Slot, value: string) =>
    setSlots((s) => s.map((slot, idx) => (idx === i ? { ...slot, [field]: value } : slot)));

  const handleCreate = async () => {
    setSubmitting(true);
    setError(null);
    try {
      const info = await api.createSession({
        slots,
        port: portNumber,
        password: password || null,
        seed,
        archipelago_dir: viaArchipelago && apDir.trim() ? apDir.trim() : null,
        ...switches,
      });
      navigate(`/session/${info.session_id}`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Shell
      title="Nouvelle session"
      subtitle={submitting ? "Génération en cours…" : "Configure les slots, génère une seed, lance le serveur"}
      actions={
        <Btn variant="primary" disabled={!ready || submitting} onClick={handleCreate}>
          {submitting ? "Génération…" : "Générer & Lancer ↗"}
        </Btn>
      }
    >
      <div style={{ display: "grid", gridTemplateColumns: "1fr 320px", gap: 20 }}>
        <Col gap={18}>
          {error && <Notice>{error}</Notice>}
          <Section
            label={`Slots · ${slots.length}/${MAX_SLOTS}`}
            action={
              <Btn variant="ghost" size="sm" disabled={slots.length >= MAX_SLOTS} onClick={addSlot}>
                + Ajouter un slot
              </Btn>
            }
          >
            {slots.length === 0 ? (
              <Card padding={0} style={{ borderStyle: "dashed" }}>
                <div style={{ padding: 32, textAlign: "center", color: "var(--color-text-muted)", fontSize: 13 }}>
                  Aucun slot. Ajoute un joueur pour commencer.
                </div>
              </Card>
            ) : (
              <Col gap={8}>
                {slots.map((slot, i) => (
                  <Card key={i} padding={12}>
                    <Row gap={10}>
                      <div style={{
                        width: 28, height: 28, borderRadius: 4,
                        background: "var(--color-bg)", border: "1px solid var(--color-border)",
                        display: "grid", placeItems: "center",
                        fontFamily: "var(--font-mono)", fontWeight: 700, fontSize: 12,
                        color: "var(--color-text-muted)",
                      }}>{i + 1}</div>
                      <input
                        aria-label={`Nom du joueur ${i + 1}`}
                        placeholder={`Joueur ${i + 1}`}
                        value={slot.name}
                        onChange={(e) => updateSlot(i, "name", e.target.value)}
                        style={{ ...inputStyle, flex: 1 }}
                      />
                      <select
                        aria-label={`Jeu du joueur ${i + 1}`}
                        value={slot.game}
                        onChange={(e) => updateSlot(i, "game", e.target.value)}
                        style={{ ...inputStyle, minWidth: 200 }}
                      >
                        <option value="">— Choisir un jeu —</option>
                        {Object.entries(GAMES).map(([id, g]) => (
                          <option key={id} value={id}>
                            {g.name}{g.generator === "archipelago" ? " (via Archipelago)" : ""}
                          </option>
                        ))}
                      </select>
                      <button
                        aria-label={`Retirer le joueur ${i + 1}`}
                        onClick={() => removeSlot(i)}
                        style={{
                          width: 28, height: 28, borderRadius: 4,
                          border: "1px solid var(--color-border)",
                          background: "transparent", color: "var(--color-text-muted)",
                        }}
                      >×</button>
                    </Row>
                  </Card>
                ))}
              </Col>
            )}
          </Section>

          {viaArchipelago && (
            <Section label="Génération par Archipelago">
              <Card padding={14}>
                <div style={{ fontSize: 12.5, color: "var(--color-text-muted)", marginBottom: 10, lineHeight: 1.5 }}>
                  {archipelagoGames.join(", ")}{" "}
                  {archipelagoGames.length > 1 ? "n'ont" : "n'a"} pas de logique native : toute la seed
                  est générée par ton installation d'Archipelago (avec le monde de chaque jeu dans
                  son dossier custom_worlds), puis hébergée par Synchro.
                </div>
                <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginBottom: 4 }}>
                  Dossier d'Archipelago (vide : recherche automatique ; par défaut celui des Paramètres)
                </div>
                <input
                  placeholder="C:\ProgramData\Archipelago"
                  value={apDir}
                  onChange={(e) => setApDir(e.target.value)}
                  style={{ ...inputStyle, width: "100%", fontFamily: "var(--font-mono)" }}
                />
              </Card>
              <WorldsPanel only={[...new Set(slots.map((s) => s.game))]} onlyProblems reloadKey={settings.archipelago_dir} />
            </Section>
          )}

          <Section label="Réseau">
            <Card padding={14}>
              <Row gap={14}>
                <div style={{ flex: 1 }}>
                  <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginBottom: 4 }}>Port</div>
                  <input
                    value={port}
                    onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
                    style={{ ...inputStyle, width: "100%", fontFamily: "var(--font-mono)", borderColor: portValid ? undefined : "var(--color-error)" }}
                  />
                </div>
                <div style={{ flex: 1 }}>
                  <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginBottom: 4 }}>Mot de passe (optionnel)</div>
                  <input
                    type="password"
                    placeholder="—"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    style={{ ...inputStyle, width: "100%" }}
                  />
                </div>
              </Row>
            </Card>
          </Section>
        </Col>

        <Col gap={14}>
          <Section label="Seed">
            <Card padding={14}>
              <input
                aria-label="Seed"
                placeholder="Aléatoire"
                value={seedText}
                onChange={(e) => setSeedText(e.target.value.replace(/\D/g, "").slice(0, 16))}
                style={{
                  ...inputStyle, width: "100%",
                  fontFamily: "var(--font-mono)", fontWeight: 700, fontSize: 18,
                  borderColor: seedValid ? undefined : "var(--color-error)",
                }}
              />
              <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginTop: 6, lineHeight: 1.5 }}>
                Vide : une seed aléatoire est tirée au lancement. La même seed avec les mêmes
                joueurs et jeux redonne la même partie.
              </div>
              <Row gap={6} style={{ marginTop: 10 }}>
                <Btn variant="ghost" size="sm" icon="↻" onClick={() => setSeedText(String(randomSeed()))}>Tirer</Btn>
                <Btn variant="ghost" size="sm" icon="✕" disabled={!seedText} onClick={() => setSeedText("")}>Aléatoire</Btn>
              </Row>
            </Card>
          </Section>

          <Section label="Options de la session">
            <Card padding={14}>
              <Col gap={12}>
                {SWITCHES.map((s) => (
                  <Row key={s.key} gap={10} align="flex-start">
                    <Toggle on={switches[s.key]} onChange={(v) => setSwitches((cur) => ({ ...cur, [s.key]: v }))} />
                    <div>
                      <div style={{ fontSize: 12.5, fontWeight: 500 }}>{s.label}</div>
                      <div style={{ fontSize: 11, color: "var(--color-text-muted)", lineHeight: 1.4, marginTop: 2 }}>{s.help}</div>
                    </div>
                  </Row>
                ))}
              </Col>
            </Card>
          </Section>
        </Col>
      </div>
    </Shell>
  );
}

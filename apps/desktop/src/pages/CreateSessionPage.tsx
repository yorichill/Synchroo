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
  options: Record<string, boolean>;
}

/** A game with check types needs at least one of them on. */
function noChecks(slot: Slot): boolean {
  return (
    (GAMES[slot.game]?.toggles ?? []).some((t) => t.key.endsWith("_checks")) &&
    !Object.entries(slot.options).some(([k, v]) => k.endsWith("_checks") && v)
  );
}

/** The game's own on/off options, at their defaults. */
function defaultOptions(game: string): Record<string, boolean> {
  return Object.fromEntries((GAMES[game]?.toggles ?? []).map((t) => [t.key, t.default]));
}

interface Switches {
  death_link: boolean;
  race: boolean;
  release_on_goal: boolean;
}

interface Difficulty {
  death_link: boolean;
  death_link_amnesty: number;
  hint_cost: number;
  path_hint_cost: number;
  release_on_goal: boolean;
}

/** Ready-made difficulty levels; each value can then be changed by hand. */
const PRESETS: { key: string; label: string; help: string; values: Difficulty }[] = [
  { key: "chill", label: "Détente", help: "Indices pas chers, chemins disponibles, pas de mort partagée",
    values: { death_link: false, death_link_amnesty: 1, hint_cost: 5, path_hint_cost: 2, release_on_goal: true } },
  { key: "normal", label: "Normal", help: "Les réglages d'Archipelago par défaut",
    values: { death_link: false, death_link_amnesty: 1, hint_cost: 10, path_hint_cost: 3, release_on_goal: true } },
  { key: "hard", label: "Difficile", help: "DeathLink (1 mort sur 3 transmise), indices chers",
    values: { death_link: true, death_link_amnesty: 3, hint_cost: 15, path_hint_cost: 5, release_on_goal: true } },
  { key: "hardcore", label: "Hardcore", help: "Chaque mort tue tout le monde, indices très chers, pas de chemin",
    values: { death_link: true, death_link_amnesty: 1, hint_cost: 25, path_hint_cost: 0, release_on_goal: false } },
];

const MAX_SLOTS = 8;

const SWITCHES: { key: keyof Switches; label: string; help: string }[] = [
  {
    key: "death_link",
    label: "DeathLink",
    help: "Quand un joueur meurt, les autres meurent aussi (Hollow Knight, Silksong, Elden Ring, OoT ; BotW l'active dans son launcher).",
  },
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
    race: false,
    release_on_goal: true,
  });
  const [amnesty, setAmnesty] = useState(1);
  const [hintCost, setHintCost] = useState(10);
  const [pathHintCost, setPathHintCost] = useState(3);
  const applyPreset = (d: Difficulty) => {
    setSwitches((cur) => ({ ...cur, death_link: d.death_link, release_on_goal: d.release_on_goal }));
    setAmnesty(d.death_link_amnesty);
    setHintCost(d.hint_cost);
    setPathHintCost(d.path_hint_cost);
  };
  const preset = PRESETS.find(
    (p) =>
      p.values.death_link === switches.death_link &&
      p.values.release_on_goal === switches.release_on_goal &&
      p.values.hint_cost === hintCost &&
      p.values.path_hint_cost === pathHintCost &&
      (!switches.death_link || p.values.death_link_amnesty === amnesty),
  );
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
  const ready = slots.length > 0 && slots.every((s) => s.name.trim() && s.game && !noChecks(s)) && portValid && seedValid;

  const addSlot = () => setSlots((s) => (s.length < MAX_SLOTS ? [...s, { name: "", game: "", options: {} }] : s));
  const removeSlot = (i: number) => setSlots((s) => s.filter((_, idx) => idx !== i));
  const updateSlot = (i: number, field: "name" | "game", value: string) =>
    setSlots((s) =>
      s.map((slot, idx) =>
        idx !== i ? slot : field === "game" ? { ...slot, game: value, options: defaultOptions(value) } : { ...slot, name: value },
      ),
    );
  const setSlotOption = (i: number, key: string, on: boolean) =>
    setSlots((s) => s.map((slot, idx) => (idx === i ? { ...slot, options: { ...slot.options, [key]: on } } : slot)));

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
        free_hints: false,
        hint_cost: hintCost,
        death_link_amnesty: amnesty,
        path_hint_cost: pathHintCost,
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
                    {(GAMES[slot.game]?.toggles ?? []).length > 0 && (
                      <div style={{ marginTop: 10, marginLeft: 38, display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                        {GAMES[slot.game].toggles!.map((t) => (
                          <Row key={t.key} gap={10} align="flex-start">
                            <Toggle on={slot.options[t.key] ?? t.default} onChange={(v) => setSlotOption(i, t.key, v)} />
                            <div>
                              <div style={{ fontSize: 12.5, fontWeight: 500 }}>{t.label}</div>
                              <div style={{ fontSize: 11, color: "var(--color-text-muted)", lineHeight: 1.4, marginTop: 2 }}>{t.help}</div>
                            </div>
                          </Row>
                        ))}
                        {noChecks(slot) && (
                          <div style={{ gridColumn: "1 / -1", fontSize: 11.5, color: "var(--color-error)" }}>
                            Active au moins un type de checks.
                          </div>
                        )}
                      </div>
                    )}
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

          <Section label="Difficulté">
            <Card padding={14}>
              <Col gap={12}>
                <Row gap={8} style={{ flexWrap: "wrap" }}>
                  {PRESETS.map((p) => (
                    <Btn key={p.key} size="sm" variant={preset?.key === p.key ? "primary" : "ghost"} onClick={() => applyPreset(p.values)}>
                      {p.label}
                    </Btn>
                  ))}
                  {!preset && <Btn size="sm" variant="primary" disabled>Personnalisé</Btn>}
                </Row>
                <div style={{ fontSize: 11, color: "var(--color-text-muted)" }}>
                  {preset?.help ?? "Réglages à la main, ci-dessous."}
                </div>
                <Slider
                  label="Prix d'un indice (!hint)"
                  help={hintCost === 0 ? "Gratuit" : `${hintCost} % des checks du joueur (1 point par check)`}
                  min={0} max={50} step={5} value={hintCost} onChange={setHintCost}
                />
                <Slider
                  label="Indice de chemin (!path)"
                  help={pathHintCost === 0
                    ? "Désactivé"
                    : `Révèle l'objet et les objets clés sur le chemin, dans tous les mondes. Coûte ${pathHintCost} indices.`}
                  min={0} max={10} step={1} value={pathHintCost} onChange={setPathHintCost}
                />
                {switches.death_link && (
                  <Slider
                    label="Amnistie DeathLink"
                    help={amnesty === 1 ? "Chaque mort est envoyée aux autres" : `Une mort sur ${amnesty} est envoyée aux autres`}
                    min={1} max={10} step={1} value={amnesty} onChange={setAmnesty}
                  />
                )}
              </Col>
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

function Slider({ label, help, min, max, step, value, onChange }: {
  label: string; help: string; min: number; max: number; step: number; value: number; onChange: (v: number) => void;
}) {
  return (
    <div>
      <Row gap={10}>
        <span style={{ fontSize: 12.5, fontWeight: 500, flex: 1 }}>{label}</span>
        <input
          type="range" min={min} max={max} step={step} value={value}
          aria-label={label}
          onChange={(e) => onChange(Number(e.target.value))}
          style={{ width: 160, accentColor: "var(--color-accent)" }}
        />
        <span style={{ fontSize: 12, width: 34, textAlign: "right", fontFamily: "var(--font-mono)" }}>{value}</span>
      </Row>
      <div style={{ fontSize: 11, color: "var(--color-text-muted)", marginTop: 2 }}>{help}</div>
    </div>
  );
}

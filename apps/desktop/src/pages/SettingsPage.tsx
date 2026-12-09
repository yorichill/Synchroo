import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Btn, Col, inputStyle, Notice, Row, SettingRow, SettingsGroup, Shell, Toggle } from "../ui/primitives";
import { api, type Settings } from "../lib/api";
import { errorMessage } from "../lib/session";
import { useSettings } from "../lib/settings";
import { GAMES } from "../data/games";
import WorldsPanel from "../components/WorldsPanel";
import ConnectionsSettings from "../components/ConnectionsSettings";
import UpdateCheck from "../components/UpdateCheck";

const SECTIONS = ["Général", "Connexions", "Réseau", "Archipelago", "Overlay OBS", "Jeux ajoutés"] as const;
type SectionName = (typeof SECTIONS)[number];

export default function SettingsPage() {
  const { settings, update } = useSettings();
  const [params] = useSearchParams();
  const [active, setActive] = useState<SectionName>(params.get("section") === "connexions" ? "Connexions" : "Général");
  const [draft, setDraft] = useState<Settings>(settings);
  const [message, setMessage] = useState<{ kind: "error" | "success"; text: string } | null>(null);
  const [version, setVersion] = useState("");
  const navigate = useNavigate();

  useEffect(() => setDraft(settings), [settings]);
  useEffect(() => {
    getVersion().then(setVersion).catch(() => undefined);
  }, []);

  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  const set = <K extends keyof Settings>(key: K, value: Settings[K]) => setDraft((d) => ({ ...d, [key]: value }));

  // the confirmation fades after a few seconds
  useEffect(() => {
    if (message?.kind !== "success") return;
    const t = setTimeout(() => setMessage(null), 3000);
    return () => clearTimeout(t);
  }, [message]);

  const save = async () => {
    try {
      await update(draft);
      setMessage({ kind: "success", text: "Paramètres enregistrés." });
    } catch (e) {
      setMessage({ kind: "error", text: errorMessage(e) });
    }
  };

  const port = (key: "default_port" | "overlay_port") => (
    <input
      value={String(draft[key])}
      onChange={(e) => set(key, Number(e.target.value.replace(/\D/g, "").slice(0, 5)) || 0)}
      style={{ ...inputStyle, width: 100, fontFamily: "var(--font-mono)" }}
    />
  );

  return (
    <Shell
      title="Paramètres"
      subtitle={dirty ? "Modifications non enregistrées" : "Enregistrés sur cet ordinateur"}
      actions={
        <>
          <Btn variant="ghost" size="sm" disabled={!dirty} onClick={() => setDraft(settings)}>Annuler</Btn>
          <Btn variant="primary" size="sm" disabled={!dirty} onClick={save}>Enregistrer</Btn>
        </>
      }
    >
      <div style={{ display: "grid", gridTemplateColumns: "200px 1fr", gap: 24, maxWidth: 920 }}>
        <Col gap={2}>
          {SECTIONS.map((s) => (
            <button
              key={s}
              onClick={() => { setActive(s); setMessage(null); }}
              style={{
                textAlign: "left", padding: "8px 12px", borderRadius: 6, border: "none",
                background: s === active ? "var(--color-accent-dim)" : "transparent",
                color: s === active ? "var(--color-accent)" : "var(--color-text-muted)",
                fontSize: 13, fontWeight: s === active ? 600 : 500,
              }}
            >{s}</button>
          ))}
        </Col>

        <Col gap={20}>
          {message && <Notice kind={message.kind}>{message.text}</Notice>}

          {active === "Général" && (
            <>
              <SettingsGroup title="Apparence">
                <SettingRow label="Thème" sub="Sombre, clair, pastel, ou celui du système">
                  <select
                    value={draft.theme}
                    onChange={(e) => set("theme", e.target.value as Settings["theme"])}
                    style={inputStyle}
                  >
                    <option value="dark">Sombre</option>
                    <option value="light">Clair</option>
                    <option value="system">Système</option>
                    <option value="pastel">Pastel</option>
                    <option value="pastel-night">Pastel nuit</option>
                  </select>
                </SettingRow>
              </SettingsGroup>
              <SettingsGroup title="Mises à jour">
                <UpdateCheck />
              </SettingsGroup>
              <SettingsGroup title="Identité">
                <SettingRow label="Pseudo" sub="Proposé comme nom de slot quand tu rejoins une session">
                  <input
                    placeholder="—"
                    value={draft.display_name}
                    onChange={(e) => set("display_name", e.target.value)}
                    style={{ ...inputStyle, width: 220 }}
                  />
                </SettingRow>
              </SettingsGroup>
            </>
          )}

          {active === "Connexions" && (
            <ConnectionsSettings
              value={draft.connections}
              onChange={(c) => set("connections", c)}
              savedKey={JSON.stringify(settings.connections)}
            />
          )}

          {active === "Réseau" && (
            <SettingsGroup title="Serveur">
              <SettingRow label="Port par défaut" sub="Proposé pour chaque nouvelle session (Archipelago utilise 38281)">
                {port("default_port")}
              </SettingRow>
            </SettingsGroup>
          )}

          {active === "Archipelago" && (
            <SettingsGroup title="Génération par Archipelago">
              <SettingRow
                label="Dossier d'Archipelago"
                sub="Pour Silksong, Elden Ring, Breath of the Wild, Ocarina of Time. Vide : C:\ProgramData\Archipelago ou ~/Archipelago."
              >
                <input
                  placeholder="C:\ProgramData\Archipelago"
                  value={draft.archipelago_dir}
                  onChange={(e) => set("archipelago_dir", e.target.value)}
                  style={{ ...inputStyle, width: 300, fontFamily: "var(--font-mono)" }}
                />
              </SettingRow>
              <SettingRow
                label="Pas encore installé ?"
                sub="Archipelago est gratuit. Installe-le puis laisse le champ vide : Synchro le trouve tout seul."
              >
                <Row gap={8}>
                  <Btn variant="ghost" size="sm" onClick={() => set("archipelago_dir", "")}>Recherche automatique</Btn>
                  <Btn size="sm" onClick={() => api.openUrl("https://github.com/ArchipelagoMW/Archipelago/releases/latest").catch(() => undefined)}>
                    Télécharger Archipelago
                  </Btn>
                </Row>
              </SettingRow>

            </SettingsGroup>
          )}
          {active === "Archipelago" && (
            <SettingsGroup title="Mondes des jeux (.apworld)">
              <WorldsPanel reloadKey={settings.archipelago_dir} />
            </SettingsGroup>
          )}

          {active === "Overlay OBS" && (
            <SettingsGroup title="Overlay">
              <SettingRow label="Activer l'overlay" sub="Une page web à ajouter comme Source navigateur dans OBS, pendant chaque session">
                <Toggle on={draft.overlay_enabled} onChange={(v) => set("overlay_enabled", v)} />
              </SettingRow>
              <SettingRow label="Port de l'overlay" sub="Sur cet ordinateur uniquement (localhost)">
                {port("overlay_port")}
              </SettingRow>
            </SettingsGroup>
          )}

          {active === "Jeux ajoutés" && (
            <SettingsGroup title="Jeux ajoutés à la main">
              {settings.manual_games.length === 0 ? (
                <SettingRow label="Aucun jeu" sub="Ajoute-en depuis la Bibliothèque">
                  <Btn variant="ghost" size="sm" onClick={() => navigate("/")}>Bibliothèque</Btn>
                </SettingRow>
              ) : (
                settings.manual_games.map((g) => (
                  <SettingRow key={g.game_id} label={GAMES[g.game_id]?.name ?? g.game_id} sub={g.install_path}>
                    <Btn variant="ghost" size="sm" onClick={() => navigate("/")}>Gérer</Btn>
                  </SettingRow>
                ))
              )}
            </SettingsGroup>
          )}

          <Row gap={6}>
            <div style={{ fontSize: 11, color: "var(--color-text-dim)", fontFamily: "var(--font-mono)" }}>
              Synchro {version && `v${version}`} · MIT
            </div>
          </Row>
        </Col>
      </div>
    </Shell>
  );
}

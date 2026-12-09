// Archipelago worlds (.apworld) the bundled games need: state in the user's
// custom_worlds folder, one-click install from the pinned source, and a link
// to each world's own project page.

import { useCallback, useEffect, useState } from "react";
import { api, type WorldsReport, type WorldState } from "../lib/api";
import { errorMessage } from "../lib/session";
import { Badge, Btn, Notice, Row, SettingRow } from "../ui/primitives";

const LABEL: Record<WorldState, { text: string; variant: "success" | "warning" | "error" }> = {
  installed: { text: "Installé", variant: "success" },
  other_version: { text: "Autre version", variant: "warning" },
  missing: { text: "Manquant", variant: "error" },
};

/**
 * `only` limits the list to these game ids; with `onlyProblems`, installed
 * worlds are hidden (and the panel renders nothing once all are installed).
 * `reloadKey` re-reads the report when it changes (e.g. after saving settings).
 */
export default function WorldsPanel({ only, onlyProblems = false, reloadKey }: { only?: string[]; onlyProblems?: boolean; reloadKey?: unknown }) {
  const [report, setReport] = useState<WorldsReport | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.listWorlds().then((r) => { setReport(r); setError(null); }).catch((e) => setError(errorMessage(e)));
  }, []);
  useEffect(load, [load, reloadKey]);

  const install = async (gameId: string) => {
    setBusy(gameId);
    setError(null);
    try {
      setReport(await api.installWorld(gameId));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  if (error && !report) return <div style={{ padding: 12 }}><Notice>{error}</Notice></div>;
  if (!report) return onlyProblems ? null : <div style={{ padding: 12, fontSize: 12, color: "var(--color-text-muted)" }}>Chargement…</div>;

  const worlds = report.worlds.filter(
    (w) => (!only || only.includes(w.game_id)) && (!onlyProblems || w.state !== "installed"),
  );
  if (onlyProblems && worlds.length === 0 && report.archipelago_dir) return null;

  return (
    <div>
      {!report.archipelago_dir && (
        <div style={{ padding: 12 }}>
          <Notice kind="info">
            Archipelago est introuvable. Installe-le (bouton « Télécharger Archipelago » ci-dessus) pour que
            Synchro installe les mondes en un clic. En attendant, tu peux télécharger chaque fichier et le
            mettre toi-même dans le dossier custom_worlds d'Archipelago.
          </Notice>
        </div>
      )}
      {worlds.map((w) => (
        <SettingRow
          key={w.game_id}
          label={`${w.name} · ${w.file} ${w.version}`}
          sub={`Licence ${w.license}. Installé dans custom_worlds.`}
        >
          <Row gap={8}>
          <Badge variant={LABEL[w.state].variant}>{LABEL[w.state].text}</Badge>
          <Btn variant="ghost" size="sm" onClick={() => api.openUrl(w.homepage).catch((e) => setError(errorMessage(e)))}>
            Page du projet
          </Btn>
          {w.state !== "installed" && !report.archipelago_dir && (
            <Btn variant="ghost" size="sm" onClick={() => api.openUrl(w.url).catch((e) => setError(errorMessage(e)))}>
              Télécharger le fichier
            </Btn>
          )}
          {w.state !== "installed" && report.archipelago_dir && (
            <Btn size="sm" disabled={busy !== null} onClick={() => install(w.game_id)}>
              {busy === w.game_id ? "Installation…" : w.state === "missing" ? "Installer" : "Mettre à jour"}
            </Btn>
          )}
          </Row>
        </SettingRow>
      ))}
      {error && <div style={{ padding: 12 }}><Notice>{error}</Notice></div>}
    </div>
  );
}

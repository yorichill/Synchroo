// Settings > Général: current version, and a manual check for updates.

import { useState } from "react";
import { api, type UpdateInfo } from "../lib/api";
import { errorMessage } from "../lib/session";
import { Btn, Row, SettingRow } from "../ui/primitives";

export default function UpdateCheck() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (install: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (install) await api.installUpdate();
      else setInfo(await api.checkUpdate());
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const sub = error
    ?? (info === null
      ? "Synchro vérifie au démarrage et te propose les nouvelles versions."
      : info.available
        ? `Version ${info.available} disponible (tu as la ${info.current}).`
        : `Tu as la dernière version (${info.current}).`);

  return (
    <SettingRow label="Mises à jour automatiques" sub={sub}>
      <Row gap={8}>
        <Btn variant="ghost" size="sm" disabled={busy} onClick={() => run(false)}>Vérifier</Btn>
        {info?.available && <Btn size="sm" disabled={busy} onClick={() => run(true)}>Mettre à jour</Btn>}
      </Row>
    </SettingRow>
  );
}

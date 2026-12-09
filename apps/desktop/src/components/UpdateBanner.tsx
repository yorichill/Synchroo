// Checks for a new Synchro version at start-up and offers to install it.

import { useEffect, useState } from "react";
import { api, type UpdateInfo } from "../lib/api";
import { errorMessage } from "../lib/session";
import { Btn, Row } from "../ui/primitives";

export default function UpdateBanner() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [installing, setInstalling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hidden, setHidden] = useState(false);

  useEffect(() => {
    // Offline or no release yet: stay silent, Settings can check by hand.
    api.checkUpdate().then(setInfo).catch(() => undefined);
  }, []);

  if (hidden || !info?.available) return null;

  const install = async () => {
    setInstalling(true);
    setError(null);
    try {
      await api.installUpdate(); // restarts Synchro when done
    } catch (e) {
      setError(errorMessage(e));
      setInstalling(false);
    }
  };

  return (
    <Row
      gap={12}
      style={{
        padding: "8px 16px",
        background: "var(--color-accent)",
        color: "#fff",
        fontSize: 12.5,
        justifyContent: "space-between",
      }}
    >
      <span>
        {error ?? (installing
          ? "Installation de la mise à jour… Synchro va redémarrer."
          : `Synchro ${info.available} est disponible (tu as la ${info.current}).`)}
      </span>
      {!installing && (
        <Row gap={8}>
          <Btn variant="subtle" size="sm" onClick={install}>Mettre à jour</Btn>
          <Btn variant="ghost" size="sm" style={{ color: "#fff" }} onClick={() => setHidden(true)}>Plus tard</Btn>
        </Row>
      )}
    </Row>
  );
}

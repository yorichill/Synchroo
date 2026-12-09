// Settings > Connexions: every place Synchro looks for games, each one the
// user's choice. New stores and emulators slot in here as they are added.

import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api, type Connections, type ConnectionsStatus, type EmulatorKind } from "../lib/api";
import { errorMessage } from "../lib/session";
import { Badge, Btn, inputStyle, Notice, Row, SettingRow, SettingsGroup, Toggle } from "../ui/primitives";

const LAST = "__last__";
const OTHER = "__other__";

/** Stores that are planned but not wired yet, shown so users know what is coming. */
const COMING = ["Xbox / Microsoft Store", "EA app", "Ubisoft Connect", "Battle.net", "itch.io"];

export default function ConnectionsSettings({
  value,
  onChange,
  savedKey,
}: {
  value: Connections;
  onChange: (c: Connections) => void;
  /** Changes when settings are saved, to refresh what each connection finds. */
  savedKey: unknown;
}) {
  const [status, setStatus] = useState<ConnectionsStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [other, setOther] = useState(false);
  const navigate = useNavigate();

  useEffect(() => {
    api.connectionsStatus().then(setStatus).catch((e) => setError(errorMessage(e)));
  }, [savedKey]);

  const set = <K extends keyof Connections>(key: K, v: Connections[K]) => onChange({ ...value, [key]: v });
  const emulatorPath = (kind: EmulatorKind) => value.emulators.find((e) => e.kind === kind)?.path ?? "";
  const setEmulatorPath = (kind: EmulatorKind, path: string) =>
    set("emulators", [
      ...value.emulators.filter((e) => e.kind !== kind),
      ...(path.trim() ? [{ kind, path }] : []),
    ]);

  const account = status?.steam?.account;
  const known = (status?.steam?.accounts ?? []).some((a) => a.steam_id === value.steam_account_id);
  const accountChoice = other || (value.steam_account_id && !known) ? OTHER : value.steam_account_id || LAST;
  return (
    <>
      {error && <Notice>{error}</Notice>}
      <SettingsGroup title="Steam">
        <SettingRow label="Détecter les jeux Steam installés" sub="Lit les dossiers de Steam sur ce PC">
          <Toggle on={value.steam} onChange={(v) => onChange({ ...value, steam: v, steam_account: v && value.steam_account })} />
        </SettingRow>
        <SettingRow
          label="Connecter mon compte Steam"
          sub={
            value.steam_account
              ? account
                ? `Connecté : ${account.persona_name || account.account_name || account.steam_id}. Enregistre pour appliquer un changement.`
                : "Aucun compte ouvert dans Steam sur ce PC pour le moment"
              : "Facultatif. Montre aussi les jeux de ton compte non installés. Lu depuis Steam sur ce PC, sans mot de passe."
          }
        >
          <Toggle on={value.steam_account} disabled={!value.steam} onChange={(v) => set("steam_account", v)} />
        </SettingRow>
        {value.steam && value.steam_account && (
          <SettingRow
            label="Quel compte ?"
            sub={
              (status?.steam?.accounts.length ?? 0) > 1
                ? "Plusieurs comptes se sont connectés à Steam sur ce PC : choisis le tien."
                : "Ton compte n'est pas dans la liste ? Choisis « Autre compte » et colle ton SteamID64 (17 chiffres, visible sur steamid.io)."
            }
          >
            <Row gap={8}>
              <select
                aria-label="Compte Steam"
                value={accountChoice}
                onChange={(e) => {
                  const v = e.target.value;
                  setOther(v === OTHER);
                  set("steam_account_id", v === OTHER || v === LAST ? "" : v);
                }}
                style={{ ...inputStyle, minWidth: 200 }}
              >
                <option value={LAST}>Le dernier connecté à Steam</option>
                {(status?.steam?.accounts ?? []).map((a) => (
                  <option key={a.steam_id} value={a.steam_id}>
                    {a.persona_name || a.account_name} ({a.account_name})
                  </option>
                ))}
                <option value={OTHER}>Autre compte (SteamID64)…</option>
              </select>
              {accountChoice === OTHER && (
                <input
                  aria-label="SteamID64"
                  placeholder="76561198…"
                  value={value.steam_account_id}
                  onChange={(e) => set("steam_account_id", e.target.value.replace(/\D/g, "").slice(0, 17))}
                  style={{ ...inputStyle, width: 170, fontFamily: "var(--font-mono)" }}
                />
              )}
            </Row>
          </SettingRow>
        )}
      </SettingsGroup>

      <SettingsGroup title="Autres stores PC">
        <SettingRow label="Epic Games" sub="Jeux installés avec le launcher Epic">
          <Toggle on={value.epic} onChange={(v) => set("epic", v)} />
        </SettingRow>
        <SettingRow label="GOG" sub="Jeux installés avec GOG Galaxy ou les installateurs GOG">
          <Toggle on={value.gog} onChange={(v) => set("gog", v)} />
        </SettingRow>
        {COMING.map((name) => (
          <SettingRow key={name} label={name} sub="Prévu dans une prochaine mise à jour">
            <Badge variant="muted">Bientôt</Badge>
          </SettingRow>
        ))}
      </SettingsGroup>

      <SettingsGroup title="Émulateurs">
        {(status?.emulators ?? []).map((emu) => (
          <SettingRow
            key={emu.kind}
            label={`${emu.name} · ${emu.systems}`}
            sub={emu.path ? `${emu.manual ? "Dossier choisi" : "Trouvé"} : ${emu.path}` : "Pas trouvé dans les dossiers habituels : indique son dossier"}
          >
            <Row gap={8}>
              <Badge variant={emu.path ? "success" : "muted"}>{emu.path ? "Connecté" : "Absent"}</Badge>
              <input
                aria-label={`Dossier de ${emu.name}`}
                placeholder={`Dossier de ${emu.name}`}
                value={emulatorPath(emu.kind)}
                onChange={(e) => setEmulatorPath(emu.kind, e.target.value)}
                style={{ ...inputStyle, width: 220, fontFamily: "var(--font-mono)" }}
              />
            </Row>
          </SettingRow>
        ))}
        <SettingRow label="Un autre jeu ou émulateur ?" sub="Ajoute-le à la main depuis la Bibliothèque, avec son dossier">
          <Btn variant="ghost" size="sm" onClick={() => navigate("/")}>Bibliothèque</Btn>
        </SettingRow>
      </SettingsGroup>
    </>
  );
}

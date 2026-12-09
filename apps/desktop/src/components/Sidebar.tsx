import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { NavLink, useLocation } from "react-router-dom";
import { StatusDot } from "../ui/primitives";
import { api } from "../lib/api";
import { useJoin } from "../lib/join";

interface NavItem {
  to: string;
  label: string;
  icon: string;
  end?: boolean;
}

const mainItems: NavItem[] = [
  { to: "/",            label: "Bibliothèque",     icon: "▦", end: true },
  { to: "/session/new", label: "Nouvelle session", icon: "+" },
  { to: "/session/join", label: "Rejoindre",       icon: "→" },
  { to: "/session",     label: "Session active",   icon: "●", end: true },
  { to: "/hints",       label: "Indices",          icon: "?" },
  { to: "/history",     label: "Historique",       icon: "⟲" },
];

const bottomItems: NavItem[] = [
  { to: "/overlay",  label: "Overlay OBS", icon: "▢" },
  { to: "/settings", label: "Paramètres",  icon: "⚙" },
];

/** "Session active" also covers /session/<id>, but not /session/new or /session/join. */
function isSessionPage(path: string): boolean {
  return /^\/session\/(?!new$|join$)[^/]+$/.test(path);
}

function NavGroup({ label, items }: { label?: string; items: NavItem[] }) {
  const { pathname } = useLocation();
  return (
    <div style={{ marginBottom: 4 }}>
      {label && (
        <div style={{
          fontSize: 9.5, letterSpacing: 1.5, fontWeight: 700,
          color: "var(--color-text-dim)", textTransform: "uppercase",
          padding: "8px 10px 6px",
        }}>{label}</div>
      )}
      {items.map((it) => (
        <NavLink
          key={it.to}
          to={it.to}
          end={it.end}
          style={({ isActive: matched }) => {
            const isActive = matched || (it.to === "/session" && isSessionPage(pathname));
            return {
            width: "100%", display: "flex", alignItems: "center", gap: 10,
            padding: "7px 10px", borderRadius: 5, border: "none",
            background: isActive ? "var(--color-accent-dim)" : "transparent",
            color: isActive ? "var(--color-accent)" : "var(--color-text-muted)",
            fontSize: 13, fontWeight: isActive ? 600 : 500, textAlign: "left",
            marginBottom: 1, textDecoration: "none",
          };
          }}
        >
          <span style={{ width: 14, fontFamily: "var(--font-mono)", fontSize: 12, opacity: 0.85, textAlign: "center" }}>{it.icon}</span>
          <span>{it.label}</span>
        </NavLink>
      ))}
    </div>
  );
}

/** What the footer says: sessions hosted here and the joined session. */
function useStatus(): { online: boolean; text: string } {
  const [hosted, setHosted] = useState(0);
  const { state } = useJoin();
  useEffect(() => {
    const refresh = () => api.listSessions().then((ids) => setHosted(ids.length)).catch(() => setHosted(0));
    refresh();
    const timer = setInterval(refresh, 3000);
    return () => clearInterval(timer);
  }, []);
  const parts = [];
  if (hosted > 0) parts.push(hosted > 1 ? `${hosted} sessions hébergées` : "Session hébergée");
  if (state.status === "connected") parts.push("session rejointe");
  return parts.length ? { online: true, text: parts.join(" · ") } : { online: false, text: "Aucune session" };
}

export default function Sidebar() {
  const status = useStatus();
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then(setVersion).catch(() => undefined);
  }, []);
  return (
    <aside style={{
      width: 220, flexShrink: 0,
      background: "var(--color-surface)",
      borderRight: "1px solid var(--color-border)",
      display: "flex", flexDirection: "column",
      padding: "18px 12px",
    }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "0 8px 18px" }}>
        <div style={{
          width: 22, height: 22, borderRadius: 5,
          background: "var(--color-accent)",
          display: "grid", placeItems: "center",
          fontFamily: "var(--font-mono)", fontWeight: 700, fontSize: 13, color: "#fff",
        }}>S</div>
        <div style={{ fontWeight: 700, letterSpacing: 1, fontSize: 13 }}>SYNCHRO</div>
        <div style={{ marginLeft: "auto", fontFamily: "var(--font-mono)", fontSize: 9, color: "var(--color-text-dim)" }}>{version && `v${version}`}</div>
      </div>

      <NavGroup label="Navigation" items={mainItems} />
      <div style={{ flex: 1 }} />
      <NavGroup items={bottomItems} />

      <div style={{
        marginTop: 12, padding: "10px 8px",
        borderTop: "1px solid var(--color-border)",
        fontSize: 11, color: "var(--color-text-muted)",
        display: "flex", alignItems: "center", gap: 8,
      }}>
        <StatusDot status={status.online ? "connected" : "offline"} pulse={status.online} />
        <span>{status.text}</span>
      </div>
    </aside>
  );
}

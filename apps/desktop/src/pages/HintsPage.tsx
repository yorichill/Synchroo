import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Badge, Btn, Card, Col, EmptyState, inputStyle, Row, Section, Shell } from "../ui/primitives";
import { api } from "../lib/api";
import { useJoin } from "../lib/join";
import type { HintView } from "../lib/session";

const POLL_MS = 2000;

/** Hints of the sessions hosted here, and of the session joined from "Rejoindre". */
export default function HintsPage() {
  const [hosted, setHosted] = useState<{ id: string; hints: HintView[] }[]>([]);
  const [filter, setFilter] = useState("");
  const [hideFound, setHideFound] = useState(false);
  const { state, client } = useJoin();
  const navigate = useNavigate();

  useEffect(() => {
    let cancelled = false;
    const refresh = async () => {
      try {
        const ids = await api.listSessions();
        const states = await Promise.all(ids.map((id) => api.sessionState(id)));
        if (!cancelled) setHosted(states.map((s) => ({ id: s.session_id, hints: s.room.hints })));
      } catch {
        if (!cancelled) setHosted([]);
      }
    };
    refresh();
    const timer = setInterval(refresh, POLL_MS);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);

  const joined: HintView[] =
    state.status === "connected"
      ? state.hints.map((h) => {
          const names = client.hintText(h);
          return {
            finder: client.playerName(h.finding_player),
            receiver: client.playerName(h.receiving_player),
            item: names.item,
            location: names.location,
            entrance: h.entrance ?? "",
            found: h.found,
          };
        })
      : [];

  const groups = [
    ...hosted.map((h) => ({ title: `Session hébergée ${h.id}`, hints: h.hints })),
    ...(state.status === "connected" ? [{ title: `Session rejointe (${state.url})`, hints: joined }] : []),
  ];
  const q = filter.trim().toLowerCase();
  const visible = (h: HintView) =>
    (!hideFound || !h.found) &&
    (!q || [h.item, h.location, h.finder, h.receiver].some((t) => t.toLowerCase().includes(q)));
  const total = groups.reduce((n, g) => n + g.hints.length, 0);

  return (
    <Shell
      title="Indices"
      subtitle={groups.length === 0 ? "Aucune session active" : `${total} indice(s)`}
      actions={
        groups.length > 0 ? (
          <>
            <input
              placeholder="Filtrer (objet, lieu, joueur)"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              style={{ ...inputStyle, width: 220 }}
            />
            <Btn variant={hideFound ? "primary" : "ghost"} size="sm" onClick={() => setHideFound((v) => !v)}>
              {hideFound ? "Afficher les trouvés" : "Masquer les trouvés"}
            </Btn>
          </>
        ) : undefined
      }
    >
      {groups.length === 0 ? (
        <EmptyState
          title="Aucun indice"
          message="Les indices d'une session hébergée ici, ou d'une session rejointe, s'affichent ici. Les joueurs en demandent avec !hint <objet> (où est l'objet) ou !path <objet> (l'objet et les objets clés sur le chemin) dans leur client."
          action={
            <Row gap={8}>
              <Btn variant="primary" size="sm" onClick={() => navigate("/session/new")}>Nouvelle session</Btn>
              <Btn variant="ghost" size="sm" onClick={() => navigate("/session/join")}>Rejoindre</Btn>
            </Row>
          }
        />
      ) : (
        <Col gap={18}>
          {groups.map((g) => {
            const hints = g.hints.filter(visible);
            return (
              <Section key={g.title} label={`${g.title} · ${hints.length}`}>
                <Card padding={0}>
                  {hints.length === 0 ? (
                    <div style={{ padding: 14, fontSize: 12.5, color: "var(--color-text-muted)" }}>
                      Aucun indice{q || hideFound ? " avec ces filtres" : " pour l'instant"}.
                    </div>
                  ) : (
                    <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12.5 }}>
                      <thead>
                        <tr style={{ textAlign: "left", color: "var(--color-text-muted)", fontSize: 11 }}>
                          {["Objet", "Pour", "Où", "Monde de", ""].map((h) => (
                            <th key={h} style={{ padding: "8px 12px", fontWeight: 500 }}>{h}</th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {hints.map((h, i) => (
                          <tr key={i} style={{ borderTop: "1px solid var(--color-border)", opacity: h.found ? 0.55 : 1 }}>
                            <td style={{ padding: "8px 12px", fontWeight: 600 }}>{h.item}</td>
                            <td style={{ padding: "8px 12px" }}>{h.receiver}</td>
                            <td style={{ padding: "8px 12px" }}>{h.location}{h.entrance ? ` (${h.entrance})` : ""}</td>
                            <td style={{ padding: "8px 12px" }}>{h.finder}</td>
                            <td style={{ padding: "8px 12px" }}>
                              {h.found ? <Badge variant="success">Trouvé</Badge> : <Badge variant="warning">À chercher</Badge>}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                </Card>
              </Section>
            );
          })}
        </Col>
      )}
    </Shell>
  );
}

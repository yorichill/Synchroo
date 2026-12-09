// A small Archipelago-protocol client, used by "Rejoindre" to follow a session
// (any Synchro or Archipelago server) as a text/tracker client: messages, chat,
// items received, hints. It plays no game: it connects with the TextOnly and
// Tracker tags, like Archipelago's own text client.

export interface NetworkItem {
  item: number;
  location: number;
  player: number;
  flags: number;
}

export interface Hint {
  receiving_player: number;
  finding_player: number;
  location: number;
  item: number;
  found: boolean;
  entrance?: string;
}

export interface MessagePart {
  type?: string;
  text?: string;
  player?: number;
  flags?: number;
}

export interface ApPlayer {
  slot: number;
  name: string;
  game: string;
}

export interface ApMessage {
  time: number;
  kind: string;
  text: string;
}

export interface ApState {
  status: "idle" | "connecting" | "connected" | "error" | "closed";
  error: string | null;
  url: string;
  slot: number;
  team: number;
  players: ApPlayer[];
  checked: number;
  missing: number;
  hintPoints: number;
  received: NetworkItem[];
  hints: Hint[];
  messages: ApMessage[];
}

export const INITIAL_STATE: ApState = {
  status: "idle",
  error: null,
  url: "",
  slot: 0,
  team: 0,
  players: [],
  checked: 0,
  missing: 0,
  hintPoints: 0,
  received: [],
  hints: [],
  messages: [],
};

const MAX_MESSAGES = 300;
export const DEFAULT_PORT = 38281;

/** "1.2.3.4", "host:1234", "ws://…", "wss://…" → a WebSocket URL. */
export function normalizeAddress(address: string): string {
  let a = address.trim();
  if (!a) return "";
  if (!/^wss?:\/\//i.test(a)) a = `ws://${a}`;
  const url = new URL(a);
  if (!url.port) url.port = String(DEFAULT_PORT);
  return `${url.protocol}//${url.host}`;
}

/** Item and location names per game, from the data package. */
export class Names {
  private items = new Map<string, Map<number, string>>();
  private locations = new Map<string, Map<number, string>>();

  add(game: string, data: { item_name_to_id: Record<string, number>; location_name_to_id: Record<string, number> }) {
    this.items.set(game, new Map(Object.entries(data.item_name_to_id).map(([n, id]) => [id, n])));
    this.locations.set(game, new Map(Object.entries(data.location_name_to_id).map(([n, id]) => [id, n])));
  }

  item(game: string | undefined, id: number): string {
    return (game && this.items.get(game)?.get(id)) || `Objet ${id}`;
  }

  location(game: string | undefined, id: number): string {
    return (game && this.locations.get(game)?.get(id)) || `Lieu ${id}`;
  }
}

/** PrintJSON parts → text, resolving players, items and locations. */
export function renderParts(parts: MessagePart[], players: ApPlayer[], names: Names): string {
  const game = (slot?: number) => players.find((p) => p.slot === slot)?.game;
  return parts
    .map((p) => {
      const id = Number(p.text);
      switch (p.type) {
        case "player_id":
          return players.find((pl) => pl.slot === id)?.name ?? p.text ?? "";
        case "item_id":
          return names.item(game(p.player), id);
        case "location_id":
          return names.location(game(p.player), id);
        default:
          return p.text ?? "";
      }
    })
    .join("");
}

type Listener = (state: ApState) => void;

export class ApClient {
  private ws: WebSocket | null = null;
  private state: ApState = INITIAL_STATE;
  private names = new Names();
  private slotName = "";
  private password = "";
  private games: string[] = [];

  constructor(private listener: Listener) {}

  get current(): ApState {
    return this.state;
  }

  private set(change: Partial<ApState>) {
    this.state = { ...this.state, ...change };
    this.listener(this.state);
  }

  private log(kind: string, text: string) {
    const messages = [...this.state.messages, { time: Date.now() / 1000, kind, text }];
    this.set({ messages: messages.slice(-MAX_MESSAGES) });
  }

  connect(address: string, slotName: string, password: string) {
    this.disconnect();
    let url: string;
    try {
      url = normalizeAddress(address);
    } catch {
      this.set({ ...INITIAL_STATE, status: "error", error: "Adresse invalide." });
      return;
    }
    this.slotName = slotName.trim();
    this.password = password;
    this.names = new Names();
    this.set({ ...INITIAL_STATE, status: "connecting", url });
    const ws = new WebSocket(url);
    this.ws = ws;
    ws.onmessage = (e) => {
      try {
        for (const packet of JSON.parse(String(e.data))) this.handle(packet);
      } catch {
        /* ignore malformed packets */
      }
    };
    ws.onerror = () => {
      if (this.ws === ws) this.set({ status: "error", error: `Impossible de joindre ${url}.` });
    };
    ws.onclose = () => {
      if (this.ws === ws && this.state.status === "connected") this.set({ status: "closed" });
    };
  }

  disconnect() {
    const ws = this.ws;
    this.ws = null;
    ws?.close();
    if (this.state.status !== "idle") this.set({ status: "idle" });
  }

  private send(packet: object) {
    this.ws?.send(JSON.stringify([packet]));
  }

  say(text: string) {
    const t = text.trim();
    if (t) this.send({ cmd: "Say", text: t });
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private handle(p: any) {
    switch (p.cmd) {
      case "RoomInfo":
        this.games = p.games ?? [];
        this.send({ cmd: "GetDataPackage", games: this.games });
        this.send({
          cmd: "Connect",
          game: "",
          name: this.slotName,
          password: this.password || null,
          uuid: `synchro-${Math.random().toString(36).slice(2)}`,
          version: { major: 0, minor: 6, build: 0, class: "Version" },
          items_handling: 0b111,
          tags: ["TextOnly", "Tracker"],
          slot_data: false,
        });
        break;
      case "DataPackage":
        for (const [game, data] of Object.entries(p.data?.games ?? {})) {
          this.names.add(game, data as never);
        }
        this.set({});
        break;
      case "ConnectionRefused":
        this.set({ status: "error", error: refusalText(p.errors ?? []) });
        this.ws?.close();
        break;
      case "Connected": {
        const players: ApPlayer[] = (p.players ?? []).map((pl: { slot: number; name: string }) => ({
          slot: pl.slot,
          name: pl.name,
          game: p.slot_info?.[pl.slot]?.game ?? "",
        }));
        this.set({
          status: "connected",
          error: null,
          slot: p.slot,
          team: p.team,
          players,
          checked: (p.checked_locations ?? []).length,
          missing: (p.missing_locations ?? []).length,
          hintPoints: p.hint_points ?? 0,
        });
        const key = `_read_hints_${p.team}_${p.slot}`;
        this.send({ cmd: "SetNotify", keys: [key] });
        this.send({ cmd: "Get", keys: [key] });
        break;
      }
      case "ReceivedItems": {
        const items: NetworkItem[] = p.items ?? [];
        const received = p.index === 0 ? items : [...this.state.received, ...items];
        this.set({ received });
        break;
      }
      case "RoomUpdate":
        this.set({
          checked: p.checked_locations
            ? this.state.checked + p.checked_locations.length
            : this.state.checked,
          hintPoints: p.hint_points ?? this.state.hintPoints,
        });
        break;
      case "Retrieved":
      case "SetReply": {
        const key = `_read_hints_${this.state.team}_${this.state.slot}`;
        const value = p.cmd === "Retrieved" ? p.keys?.[key] : p.key === key ? p.value : undefined;
        if (Array.isArray(value)) this.set({ hints: value });
        break;
      }
      case "PrintJSON":
        this.log(p.type ?? "", renderParts(p.data ?? [], this.state.players, this.names));
        break;
    }
  }

  /** Name of an item received by the connected slot. */
  itemName(item: NetworkItem): string {
    const game = this.state.players.find((pl) => pl.slot === this.state.slot)?.game;
    return this.names.item(game, item.item);
  }

  hintText(h: Hint): { item: string; location: string } {
    const game = (slot: number) => this.state.players.find((pl) => pl.slot === slot)?.game;
    return {
      item: this.names.item(game(h.receiving_player), h.item),
      location: this.names.location(game(h.finding_player), h.location),
    };
  }

  playerName(slot: number): string {
    return this.state.players.find((p) => p.slot === slot)?.name ?? `Joueur ${slot}`;
  }
}

function refusalText(errors: string[]): string {
  const texts: Record<string, string> = {
    InvalidSlot: "Ce nom de slot n'existe pas dans la session.",
    InvalidGame: "Le jeu ne correspond pas à ce slot.",
    InvalidPassword: "Mot de passe incorrect.",
    IncompatibleVersion: "Version incompatible avec ce serveur.",
    InvalidItemsHandling: "Connexion refusée par le serveur.",
  };
  return errors.map((e) => texts[e] ?? e).join(" ") || "Connexion refusée.";
}

// The launcher's own connection to a session (page "Rejoindre"), shared with "Indices".

import { createContext, useContext, useMemo, useState, type ReactNode } from "react";
import { ApClient, INITIAL_STATE, type ApState } from "./apclient";

interface JoinContextValue {
  state: ApState;
  client: ApClient;
}

const JoinContext = createContext<JoinContextValue | null>(null);

export function JoinProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<ApState>(INITIAL_STATE);
  const client = useMemo(() => new ApClient(setState), []);
  return <JoinContext.Provider value={{ state, client }}>{children}</JoinContext.Provider>;
}

export function useJoin(): JoinContextValue {
  const value = useContext(JoinContext);
  if (!value) throw new Error("useJoin outside JoinProvider");
  return value;
}

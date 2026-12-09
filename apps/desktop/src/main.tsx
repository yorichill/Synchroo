import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import App from "./App";
import { SettingsProvider } from "./lib/settings";
import { JoinProvider } from "./lib/join";
import "./index.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <BrowserRouter>
      <SettingsProvider>
        <JoinProvider>
          <App />
        </JoinProvider>
      </SettingsProvider>
    </BrowserRouter>
  </React.StrictMode>
);

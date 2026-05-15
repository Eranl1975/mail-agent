import type { ReactNode } from "react";

interface ShellProps {
  sidebar: ReactNode;
  main: ReactNode;
}

export function Shell({ sidebar, main }: ShellProps) {
  return (
    <div style={{ display: "flex", height: "100vh", fontFamily: "system-ui, sans-serif" }}>
      <aside
        style={{
          width: 240,
          borderRight: "1px solid #e0e0e0",
          display: "flex",
          flexDirection: "column",
          overflowY: "auto",
          background: "#f8f8f8",
        }}
      >
        {sidebar}
      </aside>
      <main style={{ flex: 1, overflowY: "auto", padding: "1rem" }}>{main}</main>
    </div>
  );
}

import { useEffect } from "react";
import { useAccountsStore } from "@/store/accounts";

export function AccountList() {
  const { accounts, loading, error, fetchAccounts } = useAccountsStore();

  useEffect(() => {
    fetchAccounts();
  }, [fetchAccounts]);

  if (loading) return <div style={{ padding: "0.5rem" }}>Loading accounts…</div>;
  if (error) return <div style={{ padding: "0.5rem", color: "red" }}>Error: {error}</div>;
  if (accounts.length === 0)
    return (
      <div style={{ padding: "0.5rem", color: "#888" }}>
        No accounts. Add one to get started.
      </div>
    );

  return (
    <ul style={{ listStyle: "none", margin: 0, padding: 0 }}>
      {accounts.map((a) => (
        <li
          key={a.id}
          style={{
            padding: "0.5rem 1rem",
            borderBottom: "1px solid #eee",
            display: "flex",
            flexDirection: "column",
          }}
        >
          <span style={{ fontWeight: 600, fontSize: "0.85rem" }}>{a.alias}</span>
          <span style={{ fontSize: "0.75rem", color: "#888" }}>{a.provider}</span>
        </li>
      ))}
    </ul>
  );
}

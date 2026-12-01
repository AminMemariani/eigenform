import { useEffect, useMemo, useState } from "react";
import type { Notebook, OperationRow, TaggedValue } from "../types";
import { kernel } from "../kernel";

export const SNIPPETS: { title: string; source: string }[] = [
  { title: "Exact: 0.1 + 0.2", source: "0.1 + 0.2" },
  { title: "Exact: (10^100 + 1) - 10^100", source: "(10^100 + 1) - 10^100" },
  {
    title: "Precision: with_precision(100)",
    source: 'with_precision(100) { let x = bigfloat("1e-10000"); let y = bigfloat("1e10000"); display(x*y - 1) }',
  },
  { title: "Matrices: A * A", source: "let A = [[1, 2], [3, 4]]\nA * A" },
  { title: "Eigen: eigh(...).values", source: "eigh([[2, 1], [1, 2]]).values" },
  { title: "Quantum: Pauli commutator", source: "let X = [[0,1],[1,0]]\nlet Y = [[0,-i],[i,0]]\nX*Y - Y*X" },
  { title: "Plot: scatter", source: 'scatter([0, 1, 2], [0, 1, 4], y_label = "y")' },
];

export interface Command {
  id: string;
  title: string;
  run: () => void;
}

export function CommandPalette({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const list = useMemo(() => {
    const t = q.trim().toLowerCase();
    return commands.filter((c) => !t || c.title.toLowerCase().includes(t));
  }, [q, commands]);
  useEffect(() => setSel(0), [q]);
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="palette" role="dialog" aria-label="Command palette" onClick={(e) => e.stopPropagation()}>
        <input
          autoFocus
          aria-label="Search commands"
          placeholder="Type a command or snippet…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(list.length - 1, s + 1)); }
            else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(0, s - 1)); }
            else if (e.key === "Enter" && list[sel]) { list[sel].run(); onClose(); }
            else if (e.key === "Escape") onClose();
          }}
        />
        <ul role="listbox">
          {list.map((c, i) => (
            <li key={c.id} role="option" aria-selected={i === sel} className={i === sel ? "selected" : ""}
              onMouseEnter={() => setSel(i)} onClick={() => { c.run(); onClose(); }}>
              {c.title}
            </li>
          ))}
          {list.length === 0 && <li className="muted">No matching commands</li>}
        </ul>
      </div>
    </div>
  );
}

export function ReferencePanel({ onInsert, onClose }: { onInsert: (src: string) => void; onClose: () => void }) {
  const [rows, setRows] = useState<OperationRow[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [q, setQ] = useState("");
  useEffect(() => {
    kernel.operationTable().then(setRows).catch((e) => setErr(String(e)));
  }, []);
  const list = useMemo(() => {
    const t = q.trim().toLowerCase();
    return (rows ?? []).filter((r) => !t || `${r.name} ${r.signature} ${r.description}`.toLowerCase().includes(t));
  }, [rows, q]);
  return (
    <aside className="side-panel" aria-label="Operation reference">
      <div className="panel-head">
        <h2>Reference</h2>
        <button type="button" onClick={onClose} aria-label="Close reference panel">×</button>
      </div>
      <input aria-label="Search operations" placeholder="Search operations…" value={q} onChange={(e) => setQ(e.target.value)} />
      {err && <p className="error-msg">{err}</p>}
      {rows === null && !err && <p className="muted">Loading…</p>}
      <ul className="op-list">
        {list.map((r) => (
          <li key={r.name}>
            <div className="mono op-sig">{r.signature}</div>
            <div className="op-desc">{r.description}</div>
            <div className="op-meta">
              {r.modes.join(" · ")}{r.dense ? " · dense" : ""}{r.sparse ? " · sparse" : ""}
            </div>
            <button type="button" className="link-btn mono" onClick={() => onInsert(r.example)} aria-label={`Insert example for ${r.name}`}>
              {r.example}
            </button>
          </li>
        ))}
      </ul>
    </aside>
  );
}

export function InspectorPanel({ value, onClose }: { value: TaggedValue; onClose: () => void }) {
  return (
    <aside className="side-panel" aria-label="Value inspector">
      <div className="panel-head">
        <h2>Inspector</h2>
        <button type="button" onClick={onClose} aria-label="Close inspector">×</button>
      </div>
      <div className="muted">type: {value.t}{"prec" in value ? ` · precision ${value.prec}` : ""}</div>
      <pre className="mono inspector-json">{JSON.stringify(value, null, 2)}</pre>
    </aside>
  );
}

export function Welcome({ examples, recovered, onNew, onOpen, onExample, onRecover }: {
  examples: Notebook[];
  recovered: Notebook | null;
  onNew: () => void;
  onOpen: () => void;
  onExample: () => void;
  onRecover: () => void;
}) {
  return (
    <div className="welcome">
      <h1>Eigenform</h1>
      <p className="muted">Exact and arbitrary-precision scientific notebook.</p>
      {recovered && (
        <div className="recover">
          <p>An unsaved notebook was found{recovered.title ? `: “${recovered.title}”` : ""}.</p>
          <button type="button" className="primary" onClick={onRecover}>Recover unsaved notebook</button>
        </div>
      )}
      <div className="welcome-buttons">
        <button type="button" className="big" onClick={onNew}>New notebook</button>
        <button type="button" className="big" onClick={onOpen}>Open notebook</button>
        <button type="button" className="big primary" onClick={onExample} disabled={examples.length === 0}
          title={examples.length === 0 ? "Examples unavailable (kernel not connected)" : examples[0].title}>
          Try a quantum example
        </button>
      </div>
    </div>
  );
}

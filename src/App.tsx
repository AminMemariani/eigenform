import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Cell, CellResult, EvalSettings, Mode, Notebook, TaggedValue } from "./types";
import { kernel, isTauri } from "./kernel";
import CellView, { type CellActions } from "./components/CellView";
import { CommandPalette, InspectorPanel, ReferencePanel, SNIPPETS, Welcome, type Command } from "./components/Panels";

const DEFAULT_SETTINGS: EvalSettings = { mode: "arbitrary", precision: 80, displayDigits: 20 };

function newCell(kind: Cell["kind"] = "code", source = ""): Cell {
  return { id: crypto.randomUUID(), kind, source, outputs: null };
}
function newNotebook(): Notebook {
  return { format: "eigenform-notebook", version: 1, id: crypto.randomUUID(), title: "Untitled", settings: { ...DEFAULT_SETTINGS }, cells: [newCell()] };
}

export default function App() {
  const [nb, setNb] = useState<Notebook | null>(null);
  const [path, setPath] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [examples, setExamples] = useState<Notebook[]>([]);
  const [recovered, setRecovered] = useState<Notebook | null>(null);
  const [running, setRunning] = useState<Record<string, string>>({}); // cellId -> latest jobId
  const [focusId, setFocusId] = useState<string | null>(null);
  const [palette, setPalette] = useState(false);
  const [showRef, setShowRef] = useState(false);
  const [inspect, setInspect] = useState<TaggedValue | null>(null);
  const [status, setStatus] = useState<string>("");
  const [examplesMenu, setExamplesMenu] = useState(false);
  const deletedStack = useRef<{ cell: Cell; index: number }[]>([]);
  const nbRef = useRef(nb);
  nbRef.current = nb;
  const latestJob = useRef<Record<string, string>>({});

  useEffect(() => {
    if (!isTauri()) { setStatus("Running outside the desktop app — kernel unavailable"); return; }
    kernel.listExamples().then(setExamples).catch((e) => setStatus(String(e)));
    kernel.recoverAutosave().then((n) => n && setRecovered(n)).catch(() => {});
  }, []);

  // autosave every 30 s when dirty
  useEffect(() => {
    const t = setInterval(() => {
      const n = nbRef.current;
      if (n && dirty && isTauri()) kernel.autosave(n).catch(() => {});
    }, 30_000);
    return () => clearInterval(t);
  }, [dirty]);

  const update = useCallback((f: (n: Notebook) => Notebook) => {
    setNb((n) => (n ? f(n) : n));
    setDirty(true);
  }, []);

  const effectiveSettings = (n: Notebook, c: Cell): EvalSettings => ({ ...n.settings, ...(c.settings ?? {}) });

  const runCell = useCallback(async (id: string): Promise<CellResult | null> => {
    const n = nbRef.current;
    const cell = n?.cells.find((c) => c.id === id);
    if (!n || !cell || cell.kind !== "code") return null;
    const jobId = crypto.randomUUID();
    latestJob.current[id] = jobId;
    setRunning((r) => ({ ...r, [id]: jobId }));
    let result: CellResult;
    try {
      result = await kernel.runCell(jobId, cell.source, effectiveSettings(n, cell));
    } catch (e) {
      result = { ok: false, jobId, outputs: [], error: { kind: "eval", message: String(e) }, mode: effectiveSettings(n, cell).mode, precision: effectiveSettings(n, cell).precision, elapsedMs: 0 };
    }
    if (latestJob.current[id] !== jobId) return null; // superseded
    delete latestJob.current[id];
    setRunning((r) => { const c = { ...r }; delete c[id]; return c; });
    update((nn) => ({ ...nn, cells: nn.cells.map((c) => (c.id === id ? { ...c, outputs: result, stale: false } : c)) }));
    return result;
  }, [update]);

  const runAll = useCallback(async (notebook?: Notebook) => {
    const n = notebook ?? nbRef.current;
    if (!n) return;
    for (const c of n.cells) if (c.kind === "code") await runCell(c.id);
  }, [runCell]);

  const stop = useCallback((id: string) => {
    const job = latestJob.current[id];
    if (job) kernel.cancelJob(job).catch(() => {});
  }, []);

  const restart = useCallback(async () => {
    try { await kernel.restartKernel(); } catch (e) { setStatus(String(e)); }
    latestJob.current = {};
    setRunning({});
  }, []);

  const loadNotebook = (n: Notebook, p: string | null): Notebook => {
    const loaded = { ...n, cells: n.cells.map((c) => ({ ...c, id: c.id || crypto.randomUUID() })) };
    // Publish synchronously: callers may run cells before React re-renders.
    nbRef.current = loaded;
    setNb(loaded);
    setPath(p);
    setDirty(false);
    setRecovered(null);
    setFocusId(n.cells[0]?.id ?? null);
    return loaded;
  };

  const doOpen = async () => {
    try {
      const p = await open({ multiple: false, filters: [{ name: "Eigenform notebook", extensions: ["json"] }] });
      if (!p || typeof p !== "string") return;
      loadNotebook(await kernel.loadNotebook(p), p);
    } catch (e) { setStatus(String(e)); }
  };
  const doSave = async (as = false) => {
    const n = nbRef.current;
    if (!n) return;
    try {
      let p = path;
      if (as || !p) {
        p = await save({ defaultPath: `${n.title || "notebook"}.eigen.json`, filters: [{ name: "Eigenform notebook", extensions: ["json"] }] });
        if (!p) return;
      }
      await kernel.saveNotebook(p, n);
      setPath(p);
      setDirty(false);
      setStatus(`Saved ${p}`);
    } catch (e) { setStatus(String(e)); }
  };
  const tryExample = async (ex?: Notebook) => {
    const e = ex ?? examples[0];
    if (!e) return;
    const n: Notebook = { ...e, id: crypto.randomUUID(), cells: e.cells.map((c) => ({ ...c, id: crypto.randomUUID() })) };
    const loaded = loadNotebook(n, null);
    setDirty(true);
    await runAll(loaded);
  };

  const insertCell = useCallback((source: string, kind: Cell["kind"] = "code") => {
    const c = newCell(kind, source);
    update((n) => {
      const i = n.cells.findIndex((x) => x.id === focusId);
      const cells = [...n.cells];
      cells.splice(i < 0 ? cells.length : i + 1, 0, c);
      return { ...n, cells };
    });
    setFocusId(c.id);
  }, [focusId, update]);

  const actions: CellActions = useMemo(() => ({
    setSource: (id, source) => update((n) => {
      const i = n.cells.findIndex((c) => c.id === id);
      return { ...n, cells: n.cells.map((c, k) => (c.id === id ? { ...c, source, stale: !!c.outputs } : k > i && c.outputs ? { ...c, stale: true } : c)) };
    }),
    run: (id, advance) => {
      void runCell(id);
      if (advance) {
        const n = nbRef.current;
        if (!n) return;
        const i = n.cells.findIndex((c) => c.id === id);
        if (i === n.cells.length - 1) insertCellAfter(id);
        else setFocusId(n.cells[i + 1].id);
      }
    },
    stop,
    focusRelative: (id, d) => {
      const n = nbRef.current;
      if (!n) return;
      const i = n.cells.findIndex((c) => c.id === id);
      const j = Math.max(0, Math.min(n.cells.length - 1, i + d));
      setFocusId(n.cells[j].id);
    },
    addCell: (id, where) => {
      const c = newCell();
      update((n) => {
        const i = n.cells.findIndex((x) => x.id === id);
        const cells = [...n.cells];
        cells.splice(where === "above" ? i : i + 1, 0, c);
        return { ...n, cells };
      });
      setFocusId(c.id);
    },
    deleteCell: (id) => update((n) => {
      const i = n.cells.findIndex((c) => c.id === id);
      if (i < 0) return n;
      deletedStack.current.push({ cell: n.cells[i], index: i });
      const cells = n.cells.filter((c) => c.id !== id);
      if (cells.length === 0) cells.push(newCell());
      setFocusId(cells[Math.min(i, cells.length - 1)].id);
      return { ...n, cells };
    }),
    moveCell: (id, d) => update((n) => {
      const i = n.cells.findIndex((c) => c.id === id);
      const j = i + d;
      if (i < 0 || j < 0 || j >= n.cells.length) return n;
      const cells = [...n.cells];
      [cells[i], cells[j]] = [cells[j], cells[i]];
      return { ...n, cells };
    }),
    toggleKind: (id) => update((n) => ({ ...n, cells: n.cells.map((c) => (c.id === id ? { ...c, kind: c.kind === "code" ? "markdown" : "code", outputs: null, stale: false } : c)) })),
    setCellSettings: (id, s) => update((n) => ({ ...n, cells: n.cells.map((c) => (c.id === id ? { ...c, settings: s, stale: !!c.outputs } : c)) })),
    inspect: setInspect,
  }), [update, runCell, stop]);

  function insertCellAfter(id: string) {
    const c = newCell();
    update((n) => {
      const i = n.cells.findIndex((x) => x.id === id);
      const cells = [...n.cells];
      cells.splice(i + 1, 0, c);
      return { ...n, cells };
    });
    setFocusId(c.id);
  }

  const undoDelete = useCallback(() => {
    const d = deletedStack.current.pop();
    if (!d) return;
    update((n) => {
      const cells = [...n.cells];
      cells.splice(Math.min(d.index, cells.length), 0, d.cell);
      return { ...n, cells };
    });
    setFocusId(d.cell.id);
  }, [update]);

  // global shortcuts
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      const inText = (e.target as HTMLElement)?.tagName === "TEXTAREA" || (e.target as HTMLElement)?.tagName === "INPUT";
      if (mod && e.key.toLowerCase() === "k") { e.preventDefault(); setPalette((p) => !p); }
      else if (mod && e.key.toLowerCase() === "s") { e.preventDefault(); void doSave(e.shiftKey); }
      else if (mod && e.key.toLowerCase() === "z" && !inText && !e.shiftKey) { e.preventDefault(); undoDelete(); }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  });

  const commands: Command[] = useMemo(() => {
    const base: Command[] = [
      { id: "new", title: "New notebook", run: () => loadNotebook(newNotebook(), null) },
      { id: "open", title: "Open notebook…", run: () => void doOpen() },
      { id: "save", title: "Save", run: () => void doSave() },
      { id: "saveas", title: "Save as…", run: () => void doSave(true) },
      { id: "runall", title: "Run all cells", run: () => void runAll() },
      { id: "restart", title: "Restart kernel", run: () => void restart() },
      { id: "ref", title: "Toggle reference panel", run: () => setShowRef((s) => !s) },
      { id: "addmd", title: "Insert markdown cell", run: () => insertCell("", "markdown") },
      { id: "undo", title: "Undo cell delete", run: undoDelete },
    ];
    for (const s of SNIPPETS) base.push({ id: `snip-${s.title}`, title: `Insert snippet: ${s.title}`, run: () => insertCell(s.source) });
    return base;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [insertCell, runAll, restart, undoDelete]);

  const setSettings = (patch: Partial<EvalSettings>) => update((n) => ({ ...n, settings: { ...n.settings, ...patch }, cells: n.cells.map((c) => (c.outputs ? { ...c, stale: true } : c)) }));
  const anyRunning = Object.keys(running).length > 0;

  return (
    <div className="app">
      <header className="toolbar" role="toolbar" aria-label="Notebook toolbar">
        <button type="button" onClick={() => loadNotebook(newNotebook(), null)}>New</button>
        <button type="button" onClick={() => void doOpen()}>Open</button>
        <button type="button" onClick={() => void doSave()} disabled={!nb}>Save</button>
        <button type="button" onClick={() => void doSave(true)} disabled={!nb}>Save As</button>
        <div className="overflow">
          <button type="button" aria-haspopup="menu" aria-expanded={examplesMenu} onClick={() => setExamplesMenu((m) => !m)} disabled={examples.length === 0}>Examples ▾</button>
          {examplesMenu && (
            <div className="menu" role="menu" onMouseLeave={() => setExamplesMenu(false)}>
              {examples.map((e) => <button key={e.id} type="button" role="menuitem" onClick={() => { setExamplesMenu(false); void tryExample(e); }}>{e.title}</button>)}
            </div>
          )}
        </div>
        <span className="sep" />
        <button type="button" onClick={() => focusId && void runCell(focusId)} disabled={!nb || !focusId}>Run cell</button>
        <button type="button" onClick={() => void runAll()} disabled={!nb}>Run all</button>
        <button type="button" onClick={() => Object.keys(running).forEach(stop)} disabled={!anyRunning}>Stop</button>
        <button type="button" onClick={() => void restart()}>Restart kernel</button>
        <span className="sep" />
        {nb && (
          <>
            <label>Mode
              <select value={nb.settings.mode} onChange={(e) => setSettings({ mode: e.target.value as Mode })}>
                <option value="exact">Exact</option>
                <option value="arbitrary">Arbitrary precision</option>
                <option value="fast">Fast numerical</option>
              </select>
            </label>
            <label>Precision
              <input type="number" min={1} value={nb.settings.precision} onChange={(e) => setSettings({ precision: Math.max(1, +e.target.value) })} aria-label="Working precision in digits" />
            </label>
            {[50, 100, 500].map((p) => <button key={p} type="button" className="chip" onClick={() => setSettings({ precision: p })} aria-label={`Set precision to ${p} digits`}>{p}</button>)}
            <label>Display digits
              <input type="number" min={1} value={nb.settings.displayDigits} onChange={(e) => setSettings({ displayDigits: Math.max(1, +e.target.value) })} />
            </label>
          </>
        )}
        <span className="grow" />
        <button type="button" onClick={() => setShowRef((s) => !s)} aria-pressed={showRef}>Reference</button>
        <button type="button" onClick={() => setPalette(true)} title="⌘K">Commands</button>
      </header>
      <div className="main">
        <main className="notebook" aria-label="Notebook">
          {nb ? (
            <>
              <input className="title" aria-label="Notebook title" value={nb.title} onChange={(e) => update((n) => ({ ...n, title: e.target.value }))} />
              {nb.cells.map((c, i) => (
                <CellView key={c.id} cell={c} index={i} running={c.id in running} focused={focusId === c.id} actions={actions} />
              ))}
              <button type="button" className="add-cell" onClick={() => insertCellAfter(nb.cells[nb.cells.length - 1].id)}>+ Add cell</button>
            </>
          ) : (
            <Welcome examples={examples} recovered={recovered}
              onNew={() => loadNotebook(newNotebook(), null)} onOpen={() => void doOpen()}
              onExample={() => void tryExample()} onRecover={() => recovered && (loadNotebook(recovered, null), setDirty(true))} />
          )}
        </main>
        {showRef && <ReferencePanel onInsert={(src) => { if (!nb) loadNotebook(newNotebook(), null); insertCell(src); }} onClose={() => setShowRef(false)} />}
        {inspect && <InspectorPanel value={inspect} onClose={() => setInspect(null)} />}
      </div>
      <footer className="statusbar" aria-live="polite">
        <span>{path ?? "unsaved"}{dirty ? " •" : ""}</span>
        <span>{anyRunning ? "running…" : "idle"}</span>
        <span className="grow">{status}</span>
      </footer>
      {palette && <CommandPalette commands={commands} onClose={() => setPalette(false)} />}
    </div>
  );
}

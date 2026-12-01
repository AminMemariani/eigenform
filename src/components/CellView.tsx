import { useEffect, useRef, useState } from "react";
import type { Cell, EvalSettings, Mode, TaggedValue } from "../types";
import Outputs from "./Outputs";
import Markdown from "./Markdown";

export interface CellActions {
  setSource: (id: string, source: string) => void;
  run: (id: string, advance: boolean) => void;
  stop: (id: string) => void;
  focusRelative: (id: string, delta: number) => void;
  addCell: (id: string, where: "above" | "below") => void;
  deleteCell: (id: string) => void;
  moveCell: (id: string, delta: number) => void;
  toggleKind: (id: string) => void;
  setCellSettings: (id: string, s: Partial<EvalSettings> | undefined) => void;
  inspect: (v: TaggedValue) => void;
}

interface Props {
  cell: Cell;
  index: number;
  running: boolean;
  focused: boolean;
  actions: CellActions;
}

export default function CellView({ cell, index, running, focused, actions }: Props) {
  const ta = useRef<HTMLTextAreaElement>(null);
  const [editingMd, setEditingMd] = useState(cell.kind === "markdown" && cell.source === "");
  const [menu, setMenu] = useState(false);

  const autoGrow = () => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight + 2}px`;
  };
  useEffect(autoGrow, [cell.source, editingMd]);
  useEffect(() => {
    if (focused && ta.current) ta.current.focus();
  }, [focused, editingMd]);

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && e.shiftKey) {
      e.preventDefault();
      if (cell.kind === "markdown") setEditingMd(false);
      else actions.run(cell.id, true);
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      if (cell.kind === "markdown") setEditingMd(false);
      else actions.run(cell.id, false);
    } else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      actions.focusRelative(cell.id, e.key === "ArrowUp" ? -1 : 1);
    } else if (e.key === "Escape" && cell.kind === "markdown") {
      setEditingMd(false);
    }
  };

  const modeOverride: Mode | "inherit" = cell.settings?.mode ?? "inherit";
  const editor = (
    <textarea
      ref={ta}
      className="cell-editor mono"
      aria-label={`${cell.kind} cell ${index + 1} source`}
      value={cell.source}
      spellCheck={false}
      rows={1}
      onChange={(e) => actions.setSource(cell.id, e.target.value)}
      onKeyDown={onKeyDown}
      onInput={autoGrow}
      onBlur={() => cell.kind === "markdown" && cell.source.trim() && setEditingMd(false)}
    />
  );

  return (
    <section className={`cell cell-${cell.kind} ${focused ? "focused" : ""}`} aria-label={`Cell ${index + 1}`}>
      <div className="cell-gutter">
        <span className="cell-index">[{index + 1}]</span>
        {cell.kind === "code" &&
          (running ? (
            <button type="button" className="icon-btn" onClick={() => actions.stop(cell.id)} aria-label="Stop cell">
              <span className="spinner" aria-hidden="true" /> Stop
            </button>
          ) : (
            <button type="button" className="icon-btn" onClick={() => actions.run(cell.id, false)} aria-label="Run cell">▶ Run</button>
          ))}
        <div className="overflow">
          <button type="button" className="icon-btn" aria-haspopup="menu" aria-expanded={menu} aria-label="Cell menu" onClick={() => setMenu((m) => !m)}>⋯</button>
          {menu && (
            <div className="menu" role="menu" onMouseLeave={() => setMenu(false)}>
              <label>Mode
                <select value={modeOverride} aria-label="Cell mode override"
                  onChange={(e) => {
                    const v = e.target.value;
                    const s = { ...(cell.settings ?? {}) };
                    if (v === "inherit") delete s.mode; else s.mode = v as Mode;
                    actions.setCellSettings(cell.id, Object.keys(s).length ? s : undefined);
                  }}>
                  <option value="inherit">inherit</option>
                  <option value="exact">exact</option>
                  <option value="arbitrary">arbitrary</option>
                  <option value="fast">fast</option>
                </select>
              </label>
              <label>Precision
                <input type="number" min={1} aria-label="Cell precision override" placeholder="inherit"
                  value={cell.settings?.precision ?? ""}
                  onChange={(e) => {
                    const s = { ...(cell.settings ?? {}) };
                    if (e.target.value === "") delete s.precision; else s.precision = Math.max(1, +e.target.value);
                    actions.setCellSettings(cell.id, Object.keys(s).length ? s : undefined);
                  }} />
              </label>
              <button type="button" role="menuitem" onClick={() => { setMenu(false); actions.addCell(cell.id, "above"); }}>Add cell above</button>
              <button type="button" role="menuitem" onClick={() => { setMenu(false); actions.addCell(cell.id, "below"); }}>Add cell below</button>
              <button type="button" role="menuitem" onClick={() => { setMenu(false); actions.moveCell(cell.id, -1); }}>Move up</button>
              <button type="button" role="menuitem" onClick={() => { setMenu(false); actions.moveCell(cell.id, 1); }}>Move down</button>
              <button type="button" role="menuitem" onClick={() => { setMenu(false); actions.toggleKind(cell.id); }}>
                Convert to {cell.kind === "code" ? "markdown" : "code"}
              </button>
              <button type="button" role="menuitem" className="danger" onClick={() => { setMenu(false); actions.deleteCell(cell.id); }}>Delete cell</button>
            </div>
          )}
        </div>
      </div>
      <div className="cell-body">
        {cell.kind === "code" ? (
          <>
            {cell.settings && (
              <div className="cell-override">
                override: {cell.settings.mode ?? "inherit mode"}{cell.settings.precision ? ` · ${cell.settings.precision} digits` : ""}
              </div>
            )}
            {editor}
            {cell.outputs && <Outputs result={cell.outputs} source={cell.source} stale={!!cell.stale} onInspect={actions.inspect} />}
          </>
        ) : editingMd ? (
          editor
        ) : (
          <div onDoubleClick={() => setEditingMd(true)} title="Double-click to edit">
            <Markdown source={cell.source} />
          </div>
        )}
      </div>
    </section>
  );
}

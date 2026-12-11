import { useEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { invoke, Channel } from "@tauri-apps/api/core";
export default function Shell({ path }: { path: string }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const id = crypto.randomUUID();
    const term = new Terminal({
      fontFamily: "Jet, Consolas, monospace",
      fontSize: 12,
      theme: {
        background: "#101114",
        foreground: "#dfdce9",
        cursor: "#ccb9ff",
      },
      cursorBlink: true,
      scrollback: 3000,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host.current!);
    fit.fit();
    let closed = false;
    const io = (p: object) =>
      invoke("term_io", { id, close: false, ...p }).catch((e) => {
        if (!closed) term.writeln(String(e));
      });
    const output = new Channel<number[]>();
    output.onmessage = (b) => {
      if (!closed) {
        if (b.length) term.write(Uint8Array.from(b));
        else term.writeln("\r\n[exit]");
      }
    };
    // ConPTY may ask xterm for the cursor before term_open has resolved.
    const pending: string[] = [];
    let ready = false;
    term.onData((input) =>
      ready ? void io({ input }) : void pending.push(input),
    );
    const started = invoke("term_open", {
      id,
      path,
      cols: term.cols,
      rows: term.rows,
      output,
    })
      .then(() => {
        if (closed) return;
        ready = true;
        if (pending.length) void io({ input: pending.splice(0).join("") });
        term.onResize((dim) => io(dim));
        term.focus();
      })
      .catch((e) => {
        if (!closed) term.writeln(String(e));
      });
    const obs = new ResizeObserver(() => {
      if (host.current?.clientWidth) fit.fit();
    });
    obs.observe(host.current!);
    return () => {
      closed = true;
      obs.disconnect();
      started.then(() => io({ close: true }));
      term.dispose();
    };
  }, [path]);
  return (
    <div
      ref={host}
      style={{ height: "calc(100% - 35px)", padding: "0 10px 6px" }}
    />
  );
}

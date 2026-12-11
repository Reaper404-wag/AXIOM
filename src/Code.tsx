import { useEffect, useRef } from "react";
import * as monaco from "monaco-editor/esm/vs/editor/editor.api.js";
import "monaco-editor/esm/vs/basic-languages/typescript/typescript.contribution.js";
import "monaco-editor/esm/vs/basic-languages/javascript/javascript.contribution.js";
import "monaco-editor/esm/vs/basic-languages/python/python.contribution.js";
import "monaco-editor/esm/vs/basic-languages/rust/rust.contribution.js";
import "monaco-editor/esm/vs/basic-languages/css/css.contribution.js";
import "monaco-editor/esm/vs/basic-languages/html/html.contribution.js";
import "monaco-editor/esm/vs/basic-languages/markdown/markdown.contribution.js";
import "monaco-editor/esm/vs/basic-languages/cpp/cpp.contribution.js";
import "monaco-editor/esm/vs/basic-languages/go/go.contribution.js";
import "monaco-editor/esm/vs/language/typescript/monaco.contribution.js";
import "monaco-editor/esm/vs/language/json/monaco.contribution.js";
import "monaco-editor/esm/vs/editor/contrib/find/browser/findController.js";
import "monaco-editor/esm/vs/editor/contrib/suggest/browser/suggestController.js";
import "monaco-editor/esm/vs/editor/contrib/hover/browser/hoverContribution.js";
import "monaco-editor/esm/vs/editor/contrib/bracketMatching/browser/bracketMatching.js";
import EditorWorker from "monaco-editor/esm/vs/editor/editor.worker.js?worker";
import TSWorker from "monaco-editor/esm/vs/language/typescript/ts.worker.js?worker";
import JSONWorker from "monaco-editor/esm/vs/language/json/json.worker.js?worker";
Object.assign(self, {
  MonacoEnvironment: {
    getWorker: (_: unknown, l: string) =>
      l === "typescript" || l === "javascript"
        ? new TSWorker()
        : l === "json"
          ? new JSONWorker()
          : new EditorWorker(),
  },
});
monaco.editor.defineTheme("axiom", {
  base: "vs-dark",
  inherit: true,
  rules: [],
  colors: {
    "editor.background": "#15161a",
    "editorLineNumber.foreground": "#6c6d79",
    "editor.selectionBackground": "#493a68",
    "editor.lineHighlightBackground": "#1d1e24",
  },
});
export default function Code(props: {
  name: string;
  text: string;
  change: (v: string) => void;
  save: () => void;
  select: (v: string) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const latest = useRef(props);
  latest.current = props;
  useEffect(() => {
    const uri = monaco.Uri.file("/project/" + props.name);
    const doc = monaco.editor.createModel(props.text, undefined, uri);
    const instance = monaco.editor.create(host.current!, {
      model: doc,
      theme: "axiom",
      automaticLayout: true,
      fontFamily: "Jet, Consolas, monospace",
      fontSize: 13,
      lineHeight: 21,
      scrollBeyondLastLine: false,
      minimap: { enabled: false },
      padding: { top: 14 },
      tabSize: 2,
      links: false,
      stickyScroll: { enabled: false },
      fixedOverflowWidgets: true,
    });
    const change = doc.onDidChangeContent(() =>
      latest.current.change(doc.getValue(undefined, true)),
    );
    const selected = instance.onDidChangeCursorSelection((e) =>
      latest.current.select(doc.getValueInRange(e.selection)),
    );
    instance.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () =>
      latest.current.save(),
    );
    return () => {
      change.dispose();
      selected.dispose();
      instance.dispose();
      doc.dispose();
    };
  }, [props.name]);
  return <div ref={host} style={{ width: "100%", height: "100%" }} />;
}

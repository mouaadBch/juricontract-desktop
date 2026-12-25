import { Extension, Node } from "@tiptap/core";
import { Document } from "@tiptap/extension-document";
import { Paragraph } from "@tiptap/extension-paragraph";
import { Text } from "@tiptap/extension-text";
import type { Node as DocNode, Schema } from "@tiptap/pm/model";
import { Plugin, type EditorState, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { EditorContent, useEditor } from "@tiptap/react";
import { memo, useEffect, useRef } from "react";
import { cutAtPlaceholders, isPlaceholder, labelOf, shortName } from "../lib/masking";

/** A placeholder: one block that can be clicked, deleted or moved, but never changed by typing in it. */
const Placeholder = Node.create({
  name: "placeholder",
  group: "inline",
  inline: true,
  atom: true,
  selectable: false,
  addAttributes: () => ({ tag: { rendered: false } }),
  // Pasted from the contract itself. Anything else is plain text.
  parseHTML: () => [
    {
      tag: "bdi.hidden-value",
      getAttrs: ({ textContent }) => (isPlaceholder(textContent ?? "") ? { tag: textContent } : false),
    },
  ],
  renderHTML: ({ node }) => [
    "bdi",
    {
      class: "hidden-value",
      dir: "ltr",
      role: "button",
      tabindex: "0",
      title: `Masqué : ${labelOf(node.attrs.tag)}`,
      // Shown by App.css in place of the text, which stays the real placeholder: it is what the rest
      // of the app reads, and what is copied.
      "data-name": shortName(node.attrs.tag),
      "data-tag": node.attrs.tag,
      "aria-label": `${shortName(node.attrs.tag)}, masqué`,
    },
    node.attrs.tag,
  ],
  renderText: ({ node }) => node.attrs.tag,
  addKeyboardShortcuts() {
    // Browsers don't agree on how to delete a block like this one.
    const remove = (side: "nodeBefore" | "nodeAfter") => () => {
      const { empty, $from } = this.editor.state.selection;
      const block = $from[side];
      if (!empty || block?.type.name !== this.name) return false;
      const from = side === "nodeBefore" ? $from.pos - block.nodeSize : $from.pos;
      return this.editor.commands.deleteRange({ from, to: from + block.nodeSize });
    };
    return { Backspace: remove("nodeBefore"), Delete: remove("nodeAfter") };
  },
});

/**
 * Each paragraph takes its own direction, from its first letter, so Arabic reads right to left and
 * French left to right. One without any letter, such as a placeholder alone, keeps the page's.
 */
const ParagraphDirection = Extension.create({
  name: "paragraphDirection",
  addProseMirrorPlugins: () => [
    new Plugin({
      props: {
        decorations(state) {
          const directions: Decoration[] = [];
          state.doc.forEach((paragraph, start) => {
            // The text without its placeholders.
            if (/\p{L}/u.test(paragraph.textBetween(0, paragraph.content.size)))
              directions.push(Decoration.node(start, start + paragraph.nodeSize, { dir: "auto" }));
          });
          return DecorationSet.create(state.doc, directions);
        },
      },
    }),
  ],
});

/** Text only: the app doesn't keep the layout of a contract. Undoing is done by Rust (see lib/review). */
const EXTENSIONS = [Document, Paragraph, Text, Placeholder, ParagraphDirection];

/** One paragraph per line, empty ones included, so that `toText` gives exactly the same text back. */
function toDoc(schema: Schema, text: string): DocNode {
  const paragraphs = text.split("\n").map((line) => {
    const parts = cutAtPlaceholders(line).filter(({ part }) => part);
    const nodes = parts.map(({ part, label }) =>
      label ? schema.nodes.placeholder.create({ tag: part }) : schema.text(part),
    );
    return schema.nodes.paragraph.create(null, nodes);
  });
  return schema.nodes.doc.create(null, paragraphs);
}

function toText(doc: DocNode): string {
  const lines: string[] = [];
  doc.forEach((paragraph) =>
    lines.push(paragraph.textBetween(0, paragraph.content.size, "", (leaf) => leaf.attrs.tag ?? "")),
  );
  return lines.join("\n");
}

/** Replaces only what differs, so the cursor stays where the user is typing. */
function changeTo(state: EditorState, next: DocNode): Transaction {
  const { doc, tr } = state;
  const replace = (now: DocNode, then: DocNode, at: number) => {
    const start = now.content.findDiffStart(then.content);
    const end = now.content.findDiffEnd(then.content);
    if (start === null || !end) return;
    // "aa" made "aaa": the two ends found can cross each other.
    const crossed = Math.max(0, start - Math.min(end.a, end.b));
    tr.replace(at + start, at + end.a + crossed, then.slice(start, end.b + crossed));
  };
  if (doc.childCount !== next.childCount) {
    replace(doc, next, 0);
    return tr;
  }
  // From the last one to the first: the places of those before don't move.
  const starts: number[] = [];
  doc.forEach((_, start) => starts.push(start + 1));
  for (let i = doc.childCount - 1; i >= 0; i--) replace(doc.child(i), next.child(i), starts[i]);
  return tr;
}

type Props = {
  page: number;
  /** The masked text of the page, one paragraph per line. */
  text: string;
  direction: "rtl" | "ltr";
  onEdit: (page: number, text: string) => void;
};

/** The masked text of a page, that the user can edit like in a word processor. */
export const PageEditor = memo(function PageEditor({ page, text, direction, onEdit }: Props) {
  const latest = useRef({ page, onEdit });
  latest.current = { page, onEdit };
  /** The change comes from Rust, not from the user. */
  const updating = useRef(false);

  const editor = useEditor({
    extensions: EXTENSIONS,
    onBeforeCreate: ({ editor }) => {
      editor.options.content = toDoc(editor.schema, text).toJSON();
    },
    editorProps: {
      attributes: {
        class: "extracted-text",
        dir: direction,
        lang: direction === "rtl" ? "ar" : "fr",
        role: "textbox",
        "aria-multiline": "true",
        "aria-label": `Texte masqué de la page ${page + 1}`,
        spellcheck: "false",
      },
      // The browser's own undo, from its menu: the history is in Rust.
      handleDOMEvents: {
        beforeinput: (_, event) => {
          if (event.inputType.startsWith("history")) event.preventDefault();
          return false;
        },
      },
    },
    onUpdate: ({ editor }) => {
      if (!updating.current) latest.current.onEdit(latest.current.page, toText(editor.state.doc));
    },
  });

  useEffect(() => {
    const next = toDoc(editor.schema, text);
    if (next.eq(editor.state.doc)) return;
    updating.current = true;
    editor.view.dispatch(changeTo(editor.state, next));
    updating.current = false;
  }, [editor, text]);

  return <EditorContent editor={editor} />;
});

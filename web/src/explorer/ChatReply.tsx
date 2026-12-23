import { Lexer, type Token } from "marked";
import { useMemo, useState, type ReactNode } from "react";

// Render only text and known Markdown elements. Links and images show their labels,
// so an agent response cannot load an external resource.
function render(tokens: Token[] = []): ReactNode[] {
  return tokens.map((token, index) => {
    switch (token.type) {
      case "heading": return <p className="reply-heading" key={index}>{render(token.tokens)}</p>;
      case "paragraph": return <p key={index}>{render(token.tokens)}</p>;
      case "text": return token.tokens ? <span key={index}>{render(token.tokens)}</span> : token.text;
      case "strong": return <strong key={index}>{render(token.tokens)}</strong>;
      case "em": return <em key={index}>{render(token.tokens)}</em>;
      case "codespan": return <code key={index}>{token.text}</code>;
      case "code": return <pre key={index}><code>{token.text}</code></pre>;
      case "br": return <br key={index} />;
      case "link":
      case "image": return token.text;
      case "blockquote": return <blockquote key={index}>{render(token.tokens)}</blockquote>;
      case "list": {
        const List = token.ordered ? "ol" : "ul";
        return <List key={index}>{token.items.map((item: { tokens: Token[] }, at: number) =>
          <li key={at}>{render(item.tokens)}</li>)}</List>;
      }
      case "space": return null;
      default: return token.raw;
    }
  });
}

const icons = {
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  copied: "m5 12 5 5 9-10",
  fork: "M6 3v12M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM18 9a9 9 0 0 1-9 9",
};

function IconButton({ icon, label, tip = label, disabled, onClick }: {
  icon: keyof typeof icons;
  label: string;
  tip?: string;
  disabled?: boolean;
  onClick: () => void;
}) {
  return <button className="tip" type="button" aria-label={label} data-tip={tip} disabled={disabled} onClick={onClick}>
    <svg aria-hidden="true" width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor"
      strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d={icons[icon]} /></svg>
  </button>;
}

export default function ChatReply({ text, busy, fork, followUp }: {
  text: string;
  busy: boolean;
  fork: () => void;
  followUp: () => void;
}) {
  const content = useMemo(() => render(Lexer.lex(text)), [text]);
  const [status, setStatus] = useState("");
  return <div className="chat-reply">
    {content}
    <div className="reply-actions">
      <IconButton icon={status === "Copied" ? "copied" : "copy"} label="Copy answer" tip={status || "Copy answer"} onClick={() => {
        navigator.clipboard.writeText(text).then(() => setStatus("Copied")).catch(() => setStatus("Could not copy"));
      }} />
      <IconButton icon="fork" label="Fork from this answer" disabled={busy} onClick={fork} />
      <button type="button" onClick={followUp}>Explain with an example</button>
      <span className="sr-only" role="status">{status}</span>
    </div>
  </div>;
}

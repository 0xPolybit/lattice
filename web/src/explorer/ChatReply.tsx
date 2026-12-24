import { Lexer, type Token } from "marked";
import Icon, { type IconName } from "./icons";
import { useMemo, useState, type ReactNode } from "react";

// Render only text and known Markdown elements. Links and images show their labels,
// so an agent response cannot load an external resource.
type Find = (name: string) => (() => void) | undefined;

function render(tokens: Token[] = [], find: Find): ReactNode[] {
  return tokens.map((token, index) => {
    switch (token.type) {
      case "heading": return <p className="reply-heading" key={index}>{render(token.tokens, find)}</p>;
      case "paragraph": return <p key={index}>{render(token.tokens, find)}</p>;
      case "text": return token.tokens ? <span key={index}>{render(token.tokens, find)}</span> : token.text;
      case "strong": return <strong key={index}>{render(token.tokens, find)}</strong>;
      case "em": return <em key={index}>{render(token.tokens, find)}</em>;
      case "codespan": {
        const open = find(token.text);
        const name = <code key={index}>{token.text}</code>;
        return open ? <button className="text-button" key={index} onClick={open} type="button">{name}</button> : name;
      }
      case "code": return <pre key={index}><code>{token.text}</code></pre>;
      case "br": return <br key={index} />;
      case "link":
      case "image": return token.text;
      case "blockquote": return <blockquote key={index}>{render(token.tokens, find)}</blockquote>;
      case "list": {
        const List = token.ordered ? "ol" : "ul";
        return <List key={index}>{token.items.map((item: { tokens: Token[] }, at: number) =>
          <li key={at}>{render(item.tokens, find)}</li>)}</List>;
      }
      case "space": return null;
      default: return token.raw;
    }
  });
}

function IconButton({ icon, label, tip = label, disabled, onClick }: {
  icon: IconName;
  label: string;
  tip?: string;
  disabled?: boolean;
  onClick: () => void;
}) {
  return <button className="icon-button tip" type="button" aria-label={label} data-tip={tip} disabled={disabled} onClick={onClick}>
    <Icon name={icon} />
  </button>;
}

export default function ChatReply({ text, find, busy, fork, followUp }: {
  text: string;
  find: Find;
  busy: boolean;
  fork: () => void;
  followUp: () => void;
}) {
  const tokens = useMemo(() => Lexer.lex(text), [text]);
  const [status, setStatus] = useState("");
  return <div className="chat-reply">
    {render(tokens, find)}
    <div className="reply-actions">
      <IconButton icon={status === "Copied" ? "check" : "copy"} label="Copy answer" tip={status || "Copy answer"} onClick={() => {
        navigator.clipboard.writeText(text).then(() => setStatus("Copied")).catch(() => setStatus("Could not copy"));
      }} />
      <IconButton icon="git-branch" label="Fork from this answer" disabled={busy} onClick={fork} />
      <button type="button" onClick={followUp}>Explain with an example</button>
      <span className="sr-only" role="status">{status}</span>
    </div>
  </div>;
}

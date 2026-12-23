import { Component, type ReactNode } from "react";
import { Button } from "./components/ui/button";

/** A browser remembers a failed import, so trying again means loading the page again. */
export function LoadError({ what }: { what: string }) {
  return (
    <div className="load-error" role="alert">
      <span>{what} did not load. Check your connection.</span>
      <Button onClick={() => window.location.reload()} size="sm" variant="secondary">
        Try again
      </Button>
    </div>
  );
}

export class LoadBoundary extends Component<{ what: string; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    return this.state.failed ? <LoadError what={this.props.what} /> : this.props.children;
  }
}

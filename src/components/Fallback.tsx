import { Component, type ReactNode } from "react";
import { errorMessage } from "../services/backend";
import { Button } from "./Controls";
import { Notice } from "./Notice";

/** Shows what went wrong in place of a page that can't be drawn. The rest of the app goes on. */
export class Fallback extends Component<{ children: ReactNode }, { error?: unknown }> {
  state: { error?: unknown } = {};

  static getDerivedStateFromError = (error: unknown) => ({ error });

  render() {
    if (this.state.error === undefined) return this.props.children;
    return (
      <div className="mx-auto max-w-[860px] px-10 pt-16">
        <Notice>This page could not be shown. {errorMessage(this.state.error)}</Notice>
        <p className="mb-4 text-muted">Your agents are not affected.</p>
        <Button onClick={() => this.setState({ error: undefined })}>Try again</Button>
      </div>
    );
  }
}

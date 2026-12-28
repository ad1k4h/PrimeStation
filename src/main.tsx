import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ToastOsdWindow } from "./components/ToastOsdWindow";
import "./index.css";

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

class PrimeErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { hasError: false, message: "" };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { hasError: true, message: error?.message || "Unexpected UI error" };
  }

  componentDidCatch(error: Error) {
    console.error("PrimeStation UI caught error:", error);
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="w-screen h-screen bg-[#05070e] text-white flex flex-col items-center justify-center p-10 text-center gap-4">
          <h1 className="text-2xl font-semibold">PrimeStation Recovery</h1>
          <p className="text-sm text-white/65 max-w-md">{this.state.message}</p>
          <button
            onClick={() => this.setState({ hasError: false, message: "" })}
            className="px-6 py-3 rounded-full bg-white text-slate-950 font-semibold text-sm cursor-pointer"
          >
            Resume Console UI
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

const isToastOsdRoute =
  typeof window !== "undefined" && window.location.hash.startsWith("#/toast-osd");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  isToastOsdRoute ? (
    <ToastOsdWindow />
  ) : (
    <PrimeErrorBoundary>
      <App />
    </PrimeErrorBoundary>
  ),
);

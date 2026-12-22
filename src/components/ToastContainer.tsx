import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, CheckCircle2, Download, Gamepad2, Info } from "lucide-react";
import { usePrimeStore } from "../store/usePrimeStore";

export const ToastContainer: React.FC = () => {
  const toasts = usePrimeStore((s) => s.toasts);

  return (
    <div className="fixed top-20 right-9 z-[160] flex flex-col gap-3 pointer-events-none w-[360px]">
      <AnimatePresence>
        {toasts.map((toast) => {
          const Icon =
            toast.kind === "success"
              ? CheckCircle2
              : toast.kind === "warning"
                ? AlertTriangle
                : toast.kind === "download"
                  ? Download
                  : toast.kind === "controller"
                    ? Gamepad2
                    : Info;

          const accent =
            toast.kind === "success"
              ? "text-emerald-400"
              : toast.kind === "warning"
                ? "text-amber-400"
                : toast.kind === "download"
                  ? "text-sky-400"
                  : "text-sky-300";

          return (
            <motion.div
              key={toast.id}
              initial={{ opacity: 0, x: 48, scale: 0.94 }}
              animate={{ opacity: 1, x: 0, scale: 1 }}
              exit={{ opacity: 0, x: 36, scale: 0.94 }}
              transition={{ type: "spring", stiffness: 360, damping: 28 }}
              className="ps5-glass rounded-2xl px-4 py-3.5 flex items-center gap-3.5 shadow-[0_14px_40px_rgba(0,0,0,0.65)]"
            >
              <div className={`w-10 h-10 rounded-xl bg-white/10 flex items-center justify-center shrink-0 ${accent}`}>
                <Icon className="w-5 h-5" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-semibold text-white truncate">{toast.title}</p>
                {toast.subtitle && (
                  <p className="text-xs text-white/65 truncate mt-0.5">{toast.subtitle}</p>
                )}
              </div>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
};

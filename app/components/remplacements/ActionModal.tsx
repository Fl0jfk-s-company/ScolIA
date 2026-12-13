"use client";

import { useState, type ReactNode } from "react";
import { btnCls, btnDarkCls } from "./shared";

export type CanauxChoix = { email: boolean; sms: boolean; push: boolean };

/** Fenêtre de confirmation avec choix des canaux (e-mail, SMS, notification). */
export default function ActionModal({
  title,
  children,
  confirmLabel,
  busyLabel,
  danger,
  prevenir,
  smsDispo,
  smsEssai,
  busy,
  error,
  onConfirm,
  onClose,
}: {
  title: string;
  children: ReactNode;
  confirmLabel: string;
  busyLabel: string;
  danger?: boolean;
  /** Si défini : affiche la case « Prévenir les personnes non retenues » (jamais retenues) avec cette valeur initiale. */
  prevenir?: boolean;
  smsDispo: boolean;
  smsEssai: boolean;
  busy: boolean;
  error: string;
  onConfirm: (canaux: CanauxChoix, prevenirNonRetenus: boolean) => void;
  onClose: () => void;
}) {
  const [email, setEmail] = useState(true);
  const [sms, setSms] = useState(true);
  const [push, setPush] = useState(true);
  const [prev, setPrev] = useState(prevenir ?? true);
  const smsEff = sms && smsDispo;
  const aucunCanal = !email && !smsEff && !push;

  return (
    <div className="fixed inset-0 z-50 flex items-end justify-center bg-slate-900/50 p-0 sm:items-center sm:p-4" role="dialog" aria-modal="true" aria-label={title}>
      <div className="max-h-[92vh] w-full max-w-lg space-y-4 overflow-y-auto rounded-t-2xl bg-white p-5 shadow-xl sm:rounded-2xl">
        <h3 className="text-lg font-bold text-slate-900">{title}</h3>
        <div className="text-sm text-slate-700">{children}</div>

        <div className="space-y-2 border-t border-slate-100 pt-3">
          <p className="text-sm font-bold text-slate-900">Prévenir par :</p>
          <div className="flex flex-wrap gap-4">
            <label className="flex items-center gap-2 text-base font-semibold">
              <input type="checkbox" className="h-5 w-5" checked={email} disabled={busy} onChange={(e) => setEmail(e.target.checked)} /> E-mail
            </label>
            <label className={`flex items-center gap-2 text-base font-semibold ${smsDispo ? "" : "text-slate-400"}`}>
              <input type="checkbox" className="h-5 w-5" checked={smsEff} disabled={!smsDispo || busy} onChange={(e) => setSms(e.target.checked)} /> SMS
              {!smsDispo && <span className="text-xs font-normal">non configuré</span>}
            </label>
            <label className="flex items-center gap-2 text-base font-semibold">
              <input type="checkbox" className="h-5 w-5" checked={push} disabled={busy} onChange={(e) => setPush(e.target.checked)} /> Notification
            </label>
          </div>
          {smsDispo && smsEssai && <p className="rounded-xl bg-amber-50 px-3 py-2 text-sm font-semibold text-amber-900">Mode essai : aucun SMS réel ne sera envoyé.</p>}
          {prevenir !== undefined && (
            <label className="flex items-center gap-2 pt-1 text-base font-semibold">
              <input type="checkbox" className="h-5 w-5" checked={prev} disabled={busy} onChange={(e) => setPrev(e.target.checked)} /> Prévenir les personnes non retenues
              <span className="text-xs font-normal text-slate-500">(celles qui n&apos;ont jamais été retenues ; une personne retenue puis retirée est toujours prévenue)</span>
            </label>
          )}
        </div>

        {error && <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">{error}</p>}

        <div className="flex flex-wrap justify-end gap-2">
          <button type="button" className={btnCls} disabled={busy} onClick={onClose}>
            Retour
          </button>
          <button
            type="button"
            className={danger ? "rounded-xl bg-rose-700 px-4 py-2.5 text-sm font-bold text-white hover:bg-rose-800 disabled:opacity-40 disabled:cursor-not-allowed" : btnDarkCls}
            disabled={busy}
            onClick={() => onConfirm({ email, sms: smsEff, push }, prev)}
          >
            {busy ? busyLabel : aucunCanal ? `${confirmLabel} sans prévenir` : confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

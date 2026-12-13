"use client";

import { useEffect, useState } from "react";
import ModulePageHeader from "@/app/components/module-chrome/ModulePageHeader";
import ModulePageShell from "@/app/components/module-chrome/ModulePageShell";
import ModuleTabNav from "@/app/components/module-chrome/ModuleTabNav";
import { api, type MeInfo } from "./shared";
import DemandesTab from "./DemandesTab";
import ReglagesTab from "./ReglagesTab";

type Tab = "demandes" | "reglages";

export default function RemplacementsClient() {
  const [me, setMe] = useState<MeInfo | null>(null);
  const [denied, setDenied] = useState(false);
  const [loading, setLoading] = useState(true);
  const [tab, setTab] = useState<Tab>("demandes");

  async function loadMe() {
    try {
      setMe(await api<MeInfo>("/api/remplacements/me"));
      setDenied(false);
    } catch {
      setDenied(true);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void loadMe();
  }, []);

  return (
    <ModulePageShell maxWidthClass="max-w-4xl">
      <ModulePageHeader eyebrow="Vie scolaire" title="Remplacements de surveillants" />
      {loading ? (
        <p className="p-6 text-sm text-slate-500">Chargement…</p>
      ) : denied || !me ? (
        <div className="rounded-2xl bg-white p-6 text-center text-base font-semibold text-slate-700 ring-1 ring-slate-200">
          Accès réservé à la gestionnaire des remplacements.
        </div>
      ) : (
        <>
          <ModuleTabNav
            className="mb-4"
            tabs={[
              { id: "demandes", label: "Demandes" },
              { id: "reglages", label: "Réglages" },
            ]}
            active={tab}
            onChange={setTab}
          />
          {tab === "demandes" ? (
            <DemandesTab me={me} />
          ) : (
            <ReglagesTab me={me} onReglagesChanged={loadMe} />
          )}
        </>
      )}
    </ModulePageShell>
  );
}

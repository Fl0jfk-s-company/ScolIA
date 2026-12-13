"use client";

import { Suspense, useEffect, useState } from "react";
import dynamic from "next/dynamic";
import { useSessionUser } from "@/app/hooks/useAppUser";
import { intranetRolesFromMetadata } from "@/app/lib/intranet-roles";
import { canAccessDomainPlanningSettingsFromRoles } from "@/app/lib/intranet-role-utils";
import TransversalSessionsTab from "@/app/components/domain-planning/TransversalSessionsTab";
import ModulePageHeader from "@/app/components/module-chrome/ModulePageHeader";
import ModulePageShell from "@/app/components/module-chrome/ModulePageShell";
import ModuleTabFallback from "@/app/components/module-chrome/ModuleTabFallback";
import ModuleTabNav from "@/app/components/module-chrome/ModuleTabNav";
import { useIsOrgAdmin } from "@/app/hooks/useIsOrgAdmin";

const SpeChoixStaffTab = dynamic(
  () => import("@/app/components/spe-choix/SpeChoixStaffTab"),
  { ssr: false, loading: () => <ModuleTabFallback /> },
);

const DomainPlanningSettingsTab = dynamic(
  () => import("@/app/components/domain-planning/DomainPlanningSettingsTab"),
  { ssr: false, loading: () => <ModuleTabFallback /> },
);

type DomainPlanningTab = "positionnements" | "specialites" | "settings";

type DomainSummary = {
  id: string;
  name?: string;
  coordinatorExternalUserIds?: string[];
};

function DomainPlanningPageContent() {
  const { user, isLoaded } = useSessionUser();
  const isOrgAdmin = useIsOrgAdmin();
  const intranetRoles = intranetRolesFromMetadata(user?.publicMetadata);
  const [domains, setDomains] = useState<DomainSummary[]>([]);
  const [activeTab, setActiveTab] = useState<DomainPlanningTab>("positionnements");

  const canAccessSettings =
    isOrgAdmin ||
    canAccessDomainPlanningSettingsFromRoles(intranetRoles) ||
    Boolean(user?.id && domains.some((d) => d.coordinatorExternalUserIds?.includes(user.id)));

  const domainsWithoutCoordinator = domains.filter((d) => !d.coordinatorExternalUserIds?.length);

  useEffect(() => {
    fetch("/api/domain-planning/domains", { cache: "no-store" })
      .then((r) => r.json())
      .then((j) => setDomains(j.domains || []))
      .catch(() => setDomains([]));
  }, []);

  if (!isLoaded || !user) {
    return <div className="p-20 text-center font-bold">Initialisation…</div>;
  }

  return (
    <ModulePageShell maxWidthClass="max-w-[1400px]" tourModuleId="domain-planning">
      <ModulePageHeader eyebrow="Services" title="Enseignements transversaux" />

      <ModuleTabNav
        className="mb-4"
        tabs={[
          {
            id: "positionnements",
            label: "Positionnements",
            dataAttrs: { "data-domain-planning-tab": "reservation" },
          },
          { id: "specialites", label: "Choix de spécialités", hidden: !canAccessSettings },
          { id: "settings", label: "Paramétrage", hidden: !canAccessSettings },
        ]}
        active={activeTab}
        onChange={setActiveTab}
      />

      {activeTab === "specialites" && canAccessSettings ? (
        <SpeChoixStaffTab />
      ) : activeTab === "settings" && canAccessSettings ? (
        <DomainPlanningSettingsTab />
      ) : (
        <>
          {canAccessSettings && domainsWithoutCoordinator.length > 0 && (
            <div className="mb-4 rounded-2xl bg-amber-50 border border-amber-200 py-3 px-4 text-sm text-amber-900">
              <span className="font-black">Première configuration :</span> ouvrez l&apos;onglet{" "}
              <button type="button" className="font-black underline" onClick={() => setActiveTab("settings")}>
                Paramétrage
              </button>{" "}
              pour désigner la ou les responsables
              {domainsWithoutCoordinator.length === 1
                ? ` de « ${domainsWithoutCoordinator[0].name || domainsWithoutCoordinator[0].id} »`
                : " des domaines sans responsable"}.
            </div>
          )}
          <TransversalSessionsTab />
        </>
      )}
    </ModulePageShell>
  );
}

export default function DomainPlanningPage() {
  return (
    <Suspense fallback={<div className="p-8 text-slate-500 text-sm">Chargement…</div>}>
      <DomainPlanningPageContent />
    </Suspense>
  );
}

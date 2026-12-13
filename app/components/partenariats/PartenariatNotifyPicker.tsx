"use client";

import { useEffect, useMemo, useState } from "react";
import { DirectoryPeopleSelect } from "@/app/components/settings/DirectoryPersonSelect";
import type { DirectoryMemberOption } from "@/app/components/prof-room/ProfRoomAdminPicker";
import { joinNotifyEmails, parseNotifyEmails } from "@/app/lib/partenariats-types";

/**
 * Choix des personnes de l’établissement prévenues à chaque nouvelle inscription.
 * Uniquement le personnel ayant un compte ScolIA (contrôlé aussi côté serveur).
 * Valeur = adresses séparées par des virgules (champ `notifyEmail` de l’offre).
 */
export default function PartenariatNotifyPicker({
  value,
  onChange,
}: {
  value: string;
  onChange: (value: string) => void;
}) {
  const [members, setMembers] = useState<DirectoryMemberOption[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const res = await fetch("/api/partenariats/personnel", { cache: "no-store" });
        const data = (await res.json().catch(() => null)) as {
          members?: DirectoryMemberOption[];
          error?: string;
        } | null;
        if (!res.ok) throw new Error(data?.error || "Chargement impossible.");
        if (!cancelled) setMembers(data?.members ?? []);
      } catch (e) {
        if (!cancelled) setLoadError(e instanceof Error ? e.message : "Chargement impossible.");
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const emails = useMemo(() => parseNotifyEmails(value), [value]);
  const emit = (next: string[]) => onChange(joinNotifyEmails(next) ?? "");

  return (
    <div className="space-y-2">
      {loadError ? <p className="text-xs text-rose-600">{loadError}</p> : null}
      <DirectoryPeopleSelect
        members={members}
        selectedEmails={emails}
        onChange={emit}
        loading={loading}
        minQueryLength={2}
        searchPlaceholder="Chercher une personne de l’établissement…"
      />
    </div>
  );
}

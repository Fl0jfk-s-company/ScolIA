"use client";

import { useEffect, useMemo, useState } from "react";
import type { DirectoryMemberOption } from "@/app/components/prof-room/ProfRoomAdminPicker";

function label(m: DirectoryMemberOption): string {
  return m.displayName || `${m.firstName ?? ""} ${m.lastName ?? ""}`.trim() || m.email;
}

/** Remplit l’interlocuteur établissement à partir d’une personne du personnel ScolIA. */
export default function PartenariatStaffFill({
  onPick,
}: {
  onPick: (person: { name: string; email: string }) => void;
}) {
  const [open, setOpen] = useState(false);
  const [members, setMembers] = useState<DirectoryMemberOption[] | null>(null);
  const [q, setQ] = useState("");

  useEffect(() => {
    if (!open || members) return;
    void fetch("/api/partenariats/personnel", { cache: "no-store" })
      .then((r) => r.json())
      .then((d: { members?: DirectoryMemberOption[] }) => setMembers(d.members ?? []))
      .catch(() => setMembers([]));
  }, [open, members]);

  const found = useMemo(() => {
    const s = q.trim().toLowerCase();
    if (s.length < 2 || !members) return [];
    return members.filter((m) => `${label(m)} ${m.email}`.toLowerCase().includes(s)).slice(0, 8);
  }, [q, members]);

  if (!open) {
    return (
      <button
        type="button"
        className="cursor-pointer text-xs font-bold text-sky-700 hover:underline"
        onClick={() => setOpen(true)}
      >
        Choisir dans le personnel
      </button>
    );
  }
  return (
    <div className="space-y-1.5">
      <input
        autoFocus
        className="w-full rounded-xl border border-slate-200 px-3 py-2 text-sm"
        placeholder="Nom d’une personne de l’établissement…"
        value={q}
        onChange={(e) => setQ(e.target.value)}
      />
      {found.map((m) => (
        <button
          key={m.externalUserId}
          type="button"
          className="block w-full cursor-pointer rounded-lg px-2 py-1 text-left text-sm hover:bg-sky-50"
          onClick={() => {
            onPick({ name: label(m), email: m.email });
            setOpen(false);
            setQ("");
          }}
        >
          <span className="font-semibold">{label(m)}</span>{" "}
          <span className="text-xs text-slate-500">{m.email}</span>
        </button>
      ))}
      <button type="button" className="cursor-pointer text-xs text-slate-500 hover:underline" onClick={() => setOpen(false)}>
        Fermer
      </button>
    </div>
  );
}

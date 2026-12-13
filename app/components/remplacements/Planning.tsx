"use client";

import { useMemo } from "react";
import type { RemplacementDemandeDetail } from "@/app/lib/remplacements-db";
import { fmtCreneau, fmtHeure } from "./shared";

type Creneau = RemplacementDemandeDetail["creneaux"][number];
type Invitation = RemplacementDemandeDetail["invitations"][number];

export const selKey = (creneauId: string, destinataireId: string) => `${creneauId}|${destinataireId}`;

function toMin(hhmm: string): number {
  const [h, m] = hhmm.split(":").map(Number);
  return (h || 0) * 60 + (m || 0);
}

const LANE_H = 36; // px par ligne de créneaux

const COUVERTURE_TXT = (c: Creneau): { text: string; cls: string } => {
  if (c.couverture === "attribue") return { text: "pourvu", cls: "bg-sky-100 text-sky-800" };
  if (c.couverture === "disponibles") return { text: `${c.disponibles.length} dispo`, cls: "bg-emerald-100 text-emerald-800" };
  return { text: "personne", cls: "bg-amber-100 text-amber-800" };
};

/**
 * Frise horaire de la journée : une ligne par personne invitée, un bloc par créneau.
 * Les blocs « disponible » ou « sans réponse » sont cliquables quand la décision est permise.
 */
export default function Planning({
  creneaux,
  invitations,
  selected,
  editable,
  onToggle,
}: {
  creneaux: Creneau[];
  invitations: Invitation[];
  selected: Set<string>;
  editable: boolean;
  onToggle: (creneauId: string, destinataireId: string) => void;
}) {
  const geo = useMemo(() => {
    if (creneaux.length === 0) return null;
    const debuts = creneaux.map((c) => toMin(c.debut));
    const fins = creneaux.map((c) => toMin(c.fin));
    const start = Math.floor(Math.min(...debuts) / 60) * 60;
    const end = Math.max(start + 60, Math.ceil(Math.max(...fins) / 60) * 60);
    // Répartition en lignes pour que deux créneaux qui se chevauchent ne se masquent pas.
    const order = [...creneaux].sort((a, b) => toMin(a.debut) - toMin(b.debut));
    const laneEnd: number[] = [];
    const lane = new Map<string, number>();
    for (const c of order) {
      let l = laneEnd.findIndex((e) => e <= toMin(c.debut));
      if (l === -1) {
        l = laneEnd.length;
        laneEnd.push(0);
      }
      laneEnd[l] = toMin(c.fin);
      lane.set(c.id, l);
    }
    const ticks: number[] = [];
    for (let t = start; t <= end; t += 60) ticks.push(t);
    return { start, end, span: end - start, lane, lanes: Math.max(1, laneEnd.length), ticks };
  }, [creneaux]);

  if (!geo) return null;
  const rowH = geo.lanes * LANE_H;
  const pos = (c: Creneau) => ({
    left: `${((toMin(c.debut) - geo.start) / geo.span) * 100}%`,
    width: `${((toMin(c.fin) - toMin(c.debut)) / geo.span) * 100}%`,
    top: (geo.lane.get(c.id) ?? 0) * LANE_H + 2,
    height: LANE_H - 4,
  });

  const grille = (
    <>
      {geo.ticks.map((t) => (
        <div key={t} className="absolute top-0 bottom-0 border-l border-slate-100" style={{ left: `${((t - geo.start) / geo.span) * 100}%` }} />
      ))}
    </>
  );

  return (
    <div className="overflow-x-auto" role="group" aria-label="Planning des disponibilités">
      <div className="min-w-[640px]">
        {/* Axe des heures */}
        <div className="flex">
          <div className="w-36 shrink-0" />
          <div className="relative h-5 flex-1">
            {geo.ticks.map((t) => (
              <span
                key={t}
                className="absolute -translate-x-1/2 text-[11px] font-semibold text-slate-500"
                style={{ left: `${((t - geo.start) / geo.span) * 100}%` }}
              >
                {fmtHeure(`${String(Math.floor(t / 60)).padStart(2, "0")}:00`)}
              </span>
            ))}
          </div>
        </div>

        {/* En-tête : les créneaux et leur couverture */}
        <div className="flex border-t border-slate-200">
          <div className="flex w-36 shrink-0 items-center pr-2 text-xs font-bold uppercase text-slate-500">Créneaux</div>
          <div className="relative flex-1" style={{ height: rowH }}>
            {grille}
            {creneaux.map((c) => {
              const cv = COUVERTURE_TXT(c);
              const label = `${fmtCreneau(c)}${c.mission ? `, ${c.mission}` : ""}${c.lieu ? `, ${c.lieu}` : ""} : ${cv.text}`;
              return (
                <div
                  key={c.id}
                  title={label}
                  aria-label={label}
                  className="absolute overflow-hidden rounded-lg bg-slate-100 px-1.5 py-0.5 text-[11px] leading-tight ring-1 ring-slate-300"
                  style={pos(c)}
                >
                  <div className="truncate font-bold text-slate-900">
                    {fmtCreneau(c)} <span className={`rounded-full px-1.5 py-px text-[10px] font-bold ${cv.cls}`}>{cv.text}</span>
                  </div>
                  <div className="truncate text-slate-600">{[c.mission, c.lieu].filter(Boolean).join(" · ") || " "}</div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Une ligne par personne */}
        {invitations.length === 0 && <p className="border-t border-slate-200 py-3 text-sm text-slate-500">Personne n&apos;a encore été prévenu.</p>}
        {invitations.map((inv) => {
          const nom = inv.destinataire.displayName;
          return (
            <div key={inv.id} className={`flex border-t border-slate-200 ${inv.refusTotal ? "bg-slate-50" : ""}`}>
              <div className="flex w-36 shrink-0 flex-col justify-center pr-2">
                <span className={`truncate text-sm font-semibold ${inv.refusTotal ? "text-slate-400 line-through" : "text-slate-900"}`}>{nom}</span>
                {inv.refusTotal && <span className="text-[11px] font-semibold text-slate-500">ne peut pas</span>}
              </div>
              <div className="relative flex-1" style={{ height: rowH }}>
                {grille}
                {creneaux.map((c) => {
                  const rep = inv.reponses[c.id];
                  const choisi = selected.has(selKey(c.id, inv.destinataire.id));
                  const horaire = `${fmtCreneau(c)}${c.mission ? `, ${c.mission}` : ""}`;
                  let etat: string;
                  let cls: string;
                  let texte: string;
                  let clickable = false;
                  if (choisi) {
                    const avaitDitNon = inv.refusTotal || rep === false;
                    etat = rep === true ? "retenu" : avaitDitNon ? "retenu alors qu'il ou elle avait dit non" : "retenu sans avoir répondu";
                    cls = "bg-blue-600 text-white ring-1 ring-blue-700";
                    texte = rep === true ? "✓ Retenu" : avaitDitNon ? "✓ Retenu (avait dit non)" : "✓ Retenu (sans réponse)";
                    clickable = editable;
                  } else if (inv.refusTotal || rep === false) {
                    etat = inv.refusTotal ? "refus total" : "indisponible";
                    cls = "bg-rose-50 text-rose-700 ring-1 ring-rose-200 line-through opacity-70";
                    texte = "Indispo";
                  } else if (rep === true) {
                    etat = "disponible";
                    cls = "bg-emerald-100 text-emerald-900 ring-1 ring-emerald-400";
                    texte = "Dispo";
                    clickable = editable;
                  } else {
                    etat = "pas de réponse";
                    cls = "bg-white text-slate-500 border border-dashed border-slate-400";
                    texte = "Sans réponse";
                    clickable = editable;
                  }
                  const label = `${nom}, ${horaire} : ${etat}${clickable ? (choisi ? ". Cliquer pour retirer" : ". Cliquer pour choisir") : ""}`;
                  const common = { title: label, "aria-label": label, className: `absolute flex items-center overflow-hidden rounded-lg px-1.5 text-left text-[11px] font-bold ${cls}`, style: pos(c) };
                  return clickable ? (
                    <button
                      key={c.id}
                      type="button"
                      aria-pressed={choisi}
                      onClick={() => onToggle(c.id, inv.destinataire.id)}
                      {...common}
                      className={`${common.className} cursor-pointer hover:brightness-95 focus:outline-none focus-visible:ring-2 focus-visible:ring-slate-900`}
                    >
                      <span className="truncate">{texte}</span>
                    </button>
                  ) : (
                    <div key={c.id} role="img" {...common}>
                      <span className="truncate">{texte}</span>
                    </div>
                  );
                })}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

import { NextResponse } from "next/server";
import { requireInternatAccess } from "@/app/api/internat/_auth";
import { loadAppConfig } from "@/app/lib/app-config";
import {
  filterInternatStudentsByViewerScope,
  isOrgAdminMetadata,
  resolveInternatRollCallViewerScope,
} from "@/app/lib/internat-rbac";
import { getInternatStudents, listRollCallHistory } from "@/app/lib/internat-storage";
import {
  INTERNAT_ROLL_MARK_LABELS,
  studentDisplayName,
  type InternatRollCallPeriod,
  type InternatRollCallRecipients,
} from "@/app/lib/internat-types";
import { inferEstablishmentKind } from "@/app/lib/establishment-visual";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { listAppelsSoirValidesPourInterne } from "@/app/lib/internat-appel-db";
import { mergeAppelSources } from "@/app/lib/internat-suivi-shared";

export async function GET(req: Request) {
  const access = await requireInternatAccess();
  if (!access.ok) return access.response;

  const { searchParams } = new URL(req.url);
  const from = searchParams.get("from") || undefined;
  const to = searchParams.get("to") || undefined;
  const studentId = searchParams.get("studentId") || undefined;
  const periodRaw = searchParams.get("period");
  const period: InternatRollCallPeriod | undefined =
    periodRaw === "matin" ? "matin" : periodRaw === "soir" ? "soir" : undefined;
  const limit = Math.min(120, Math.max(1, Number(searchParams.get("limit") || 60)));
  /** Fiche d'un interne : appels pointés non validés + page « Appel du soir » en plus. */
  const includePending = !!studentId && searchParams.get("includePending") === "1";

  const bundle = await loadAppConfig();
  const notif = bundle.notifications as typeof bundle.notifications & {
    internatRollCallRecipients?: InternatRollCallRecipients;
  };
  const viewerScope = resolveInternatRollCallViewerScope({
    roles: access.roles,
    email: access.user?.primaryEmailAddress?.emailAddress,
    isOrgAdmin: isOrgAdminMetadata(access.user?.publicMetadata),
    recipients: notif.internatRollCallRecipients,
    establishments: bundle.establishments,
  });

  const [history, allStudents] = await Promise.all([
    listRollCallHistory({ from, to, studentId, period, limit, includePending }),
    getInternatStudents(),
  ]);

  const students = filterInternatStudentsByViewerScope(allStudents, viewerScope, bundle.establishments);
  const allowedIds = new Set(students.map((s) => s.id));
  const studentMap = new Map(students.map((s) => [s.id, s]));
  if (studentId && !allowedIds.has(studentId)) {
    return NextResponse.json(
      { error: "Les appels de cet interne ne sont pas dans votre périmètre (collège / lycée)." },
      { status: 403 },
    );
  }

  const rows = history.flatMap((day) =>
    day.marks
      .filter((m) => allowedIds.has(m.studentId))
      .map((m) => {
        const student = studentMap.get(m.studentId);
        return {
          date: day.date,
          period: day.period,
          studentId: m.studentId,
          studentName: student ? studentDisplayName(student) : m.studentId,
          classe: student?.classe,
          etablissement: student?.etablissement,
          etabKind: student
            ? inferEstablishmentKind({ label: student.etablissement })
            : undefined,
          mark: m.mark,
          markLabel: INTERNAT_ROLL_MARK_LABELS[m.mark as keyof typeof INTERNAT_ROLL_MARK_LABELS] || m.mark,
          note: m.note,
          validatedAt: day.validatedAt,
          validatedBy: day.validatedBy,
          validated: day.status === "validee",
          source: "appel" as "appel" | "appel-soir",
        };
      }),
  );

  if (includePending && studentId && period !== "matin") {
    const student = studentMap.get(studentId);
    const etabId = student ? await resolveCurrentEtablissementId().catch(() => null) : null;
    if (student && etabId) {
      try {
        const soirs = await listAppelsSoirValidesPourInterne(etabId, student.eleveRef, { from, to });
        for (const a of soirs) {
          rows.push({
            date: a.date,
            period: "soir",
            studentId,
            studentName: studentDisplayName(student),
            classe: student.classe,
            etablissement: student.etablissement,
            etabKind: inferEstablishmentKind({ label: student.etablissement }),
            mark: a.marque,
            markLabel: INTERNAT_ROLL_MARK_LABELS[a.marque] || a.marque,
            note: a.note ?? undefined,
            validatedAt: a.valideAt ?? undefined,
            validatedBy: undefined,
            validated: true,
            source: "appel-soir",
          });
        }
      } catch (e) {
        // La page « Appel du soir » est un complément : son échec ne doit pas vider la fiche.
        console.error("[internat] appels du soir (fiche interne)", e);
      }
    }
  }

  return NextResponse.json({
    history: includePending ? mergeAppelSources(rows) : rows,
    students: students.filter((s) => s.actif),
    viewerScope,
  });
}

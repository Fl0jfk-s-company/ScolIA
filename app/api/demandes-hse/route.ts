import { safeCurrentUser } from "@/app/lib/intranet-session";
import { rolesFromUserLike } from "@/app/lib/intranet-roles";
import { NextResponse } from "next/server";
import {
  createTenantTransporter,
  getTenantSmtpConfig,
} from "@/app/lib/tenant-mail";
import { loadAppConfig, getEstablishmentByLabel } from "@/app/lib/app-config";
import { requireAuth } from "@/app/lib/intranet-auth";
import { getJson, putJson, putObject } from "@/app/lib/s3-storage";
import { tenantAbsolutePath } from "@/app/lib/tenant-context";
import {
  buildHseAcceptancePdf,
  hseAcceptancePdfFilename,
} from "@/app/lib/hse-acceptance-pdf";
import { matchEstablishment } from "@/app/lib/establishment-catalog";
import type { Establishment } from "@/app/lib/app-config-schemas";
import {
  canAccessHseModule,
  canCancelHseDemand,
  canCreateHseDemand,
  canCreateHseOnBehalf,
  canManageHseDemand,
  canViewHseDemand,
  type HseEtablissement,
} from "@/app/lib/demandes-hse-access";
import { listDirectoryMembers } from "@/app/lib/directory-members";

const INDEX_KEY = "demandes-hse/index.json";

/** Réception des HSE acceptées ; surclassable par HSE_OPS_EMAIL. */
const DEFAULT_HSE_OPS_EMAIL = "sarah.buno@ac-normandie.fr";

type HseRecord = {
  id: string;
  createdAt: string;
  updatedAt: string;
  status: "EN_ATTENTE" | "ACCEPTEE" | "REFUSEE" | "ANNULEE";
  createdBy: { userId: string; name: string; email: string };
  /** Saisie pour le compte de l'enseignant (administratif, compta, direction). */
  submittedBy?: { userId: string; name: string; email: string };
  etablissement: HseEtablissement;
  resumeDemande: string;
  motif: string;
  nombreHeures?: number;
  classe: string;
  details: string;
  decidedBy?: { userId: string; name: string };
  decidedAt?: string;
  directionNote?: string;
  acceptancePdfPath?: string;
};


async function resolveDirectorMail( etab: HseEtablissement) {
  const bundle = await loadAppConfig();
  const est = getEstablishmentByLabel(bundle, etab);
  if (est) {
    return { name: est.directorName || est.label, email: est.directorEmail || "", label: est.label };
  }
  return { name: bundle.identity.name, email: "", label: etab };
}

async function getMailer() {
  const smtp = await getTenantSmtpConfig();
  if (!smtp) return null;
  const transporter = await createTenantTransporter();
  if (!transporter) return null;
  return { smtp, transporter };
}

async function getIndex(): Promise<HseRecord[]> {
  const hit = await getJson<HseRecord[]>( INDEX_KEY);
  return hit?.data ?? [];
}

async function saveIndex( rows: HseRecord[]) {
  await putJson(INDEX_KEY, rows);
}

function isValidEtab(v: string, establishments: Establishment[]): boolean {
  return Boolean(matchEstablishment(establishments, v));
}

function parseNombreHeures(raw: unknown): { ok: true; value: number } | { ok: false; error: string } {
  const n =
    typeof raw === "number"
      ? raw
      : Number(String(raw ?? "").trim().replace(",", "."));
  if (!Number.isFinite(n) || n <= 0) {
    return { ok: false, error: "Indiquez le nombre d’heures demandé (supérieur à 0)." };
  }
  const quarters = Math.round(n * 4);
  if (Math.abs(n * 4 - quarters) > 1e-6) {
    return { ok: false, error: "Le nombre d’heures doit être un multiple de 0,25 (ex. 1, 1,25, 2,5…)." };
  }
  if (quarters > 4000) {
    return { ok: false, error: "Nombre d’heures trop élevé." };
  }
  return { ok: true, value: quarters / 4 };
}

function formatNombreHeures(h: number): string {
  const text = Number.isInteger(h) ? String(h) : h.toFixed(2).replace(/\.?0+$/, "").replace(".", ",");
  return `${text} h`;
}

export async function GET() {
  const gate = await requireAuth();
  if (!gate.ok) return gate.response;
  const { userId } = gate.ctx;

  const user = await safeCurrentUser();
  const roles = rolesFromUserLike(user);

  if (!canAccessHseModule(roles)) {
    return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
  }

  try {
    const all = await getIndex();
    const bundle = await loadAppConfig();
    const filtered = all.filter((r) => canViewHseDemand(r, userId, roles, bundle.establishments));
    filtered.sort((a, b) => +new Date(b.createdAt) - +new Date(a.createdAt));
    return NextResponse.json({ items: filtered });
  } catch (e) {
    console.error("[demandes-hse] GET", e);
    return NextResponse.json({ error: "Impossible de charger les demandes." }, { status: 500 });
  }
}

export async function POST(req: Request) {
  const gate = await requireAuth();
  if (!gate.ok) return gate.response;
  const { userId } = gate.ctx;

  const user = await safeCurrentUser();
  const roles = rolesFromUserLike(user);

  if (!canCreateHseDemand(roles) && !canCreateHseOnBehalf(roles)) {
    return NextResponse.json({ error: "Vous ne pouvez pas créer de demande HSE." }, { status: 403 });
  }

  let body: Record<string, unknown>;
  try {
    body = await req.json();
  } catch {
    return NextResponse.json({ error: "JSON invalide" }, { status: 400 });
  }

  const onBehalfRaw = body?.onBehalfOf && typeof body.onBehalfOf === "object" ? body.onBehalfOf : null;
  const onBehalfUserId = onBehalfRaw ? String((onBehalfRaw as { userId?: string }).userId || "").trim() : "";

  let creatorUserId = userId;
  let creatorName = user?.fullName || user?.firstName || "Utilisateur";
  let creatorEmail = user?.primaryEmailAddress?.emailAddress?.trim() || "";
  let submittedBy: HseRecord["submittedBy"];

  if (onBehalfUserId) {
    if (!canCreateHseOnBehalf(roles)) {
      return NextResponse.json(
        { error: "Seuls l'administratif, la comptabilité et la direction peuvent déposer une demande HSE pour un collègue." },
        { status: 403 },
      );
    }
    if (onBehalfUserId === userId) {
      return NextResponse.json({ error: "Pour vous-même, décochez « Pour une autre personne »." }, { status: 400 });
    }
    const members = await listDirectoryMembers();
    const subject = members.find((m) => m.externalUserId === onBehalfUserId && !m.pending);
    if (!subject) {
      return NextResponse.json({ error: "Collègue introuvable dans l'annuaire." }, { status: 404 });
    }
    if (!subject.roles?.includes("professeur")) {
      return NextResponse.json({ error: "Les demandes HSE ne concernent que les enseignants." }, { status: 400 });
    }
    creatorUserId = subject.externalUserId;
    creatorName =
      subject.displayName?.trim() ||
      `${subject.firstName ?? ""} ${subject.lastName ?? ""}`.trim() ||
      subject.email;
    creatorEmail = subject.email || "";
    submittedBy = {
      userId,
      name: user?.fullName || user?.firstName || "Utilisateur",
      email: user?.primaryEmailAddress?.emailAddress?.trim() || "",
    };
  } else if (!canCreateHseDemand(roles)) {
    return NextResponse.json({ error: "Seuls les enseignants peuvent créer leur propre demande HSE." }, { status: 403 });
  }

  if (!creatorEmail) {
    return NextResponse.json(
      { error: "Le demandeur doit avoir une adresse e-mail pour suivre les réponses." },
      { status: 400 },
    );
  }

  const etablissement = String(body.etablissement || "").trim();
  const bundle = await loadAppConfig();
  if (!isValidEtab(etablissement, bundle.establishments)) {
    return NextResponse.json({ error: "Établissement invalide. Choisissez un site configuré." }, { status: 400 });
  }

  const resumeDemande = String(body.resumeDemande ?? "").trim();
  const classe = String(body.classe ?? "").trim();
  const details = String(body.details ?? "").trim();
  const heuresParsed = parseNombreHeures(body.nombreHeures);

  if (!resumeDemande || resumeDemande.length > 8000) {
    return NextResponse.json({ error: "Décrivez votre demande (objet et motivation)." }, { status: 400 });
  }
  if (!heuresParsed.ok) {
    return NextResponse.json({ error: heuresParsed.error }, { status: 400 });
  }
  if (!classe || classe.length > 4000) {
    return NextResponse.json({ error: "Précisez la classe ou le contexte pédagogique." }, { status: 400 });
  }
  if (details.length > 12000) {
    return NextResponse.json({ error: "Les précisions sont trop longues." }, { status: 400 });
  }

  const nombreHeures = heuresParsed.value;
  const motif = resumeDemande;

  const record: HseRecord = {
    id: crypto.randomUUID(),
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
    status: "EN_ATTENTE",
    createdBy: {
      userId: creatorUserId,
      name: creatorName,
      email: creatorEmail,
    },
    ...(submittedBy ? { submittedBy } : {}),
    etablissement,
    resumeDemande,
    motif,
    nombreHeures,
    classe,
    details,
  };

  try {
    const all = await getIndex();
    all.push(record);
    await saveIndex( all);

    const dir = await resolveDirectorMail( etablissement);
    const mail = await getMailer();
    const hseLink = await tenantAbsolutePath("/demandes-hse");
    if (mail) {
      const { smtp, transporter } = mail;
      try {
        await transporter.sendMail({
          from: `"Demandes HSE" <${smtp.user}>`,
          to: dir.email,
          subject: `HSE — nouvelle demande (${etablissement})`,
          text: [
            `Bonjour ${dir.name},`,
            ``,
            `Une nouvelle demande d’heures supplémentaires exceptionnelles (HSE) a été déposée sur l’intranet.`,
            ``,
            `Demandeur : ${record.createdBy.name} (${record.createdBy.email})`,
            ...(record.submittedBy ? [`Saisie pour son compte par : ${record.submittedBy.name}`] : []),
            `Établissement : ${etablissement}`,
            `Nombre d’heures demandé : ${formatNombreHeures(nombreHeures)}`,
            `Demande :`,
            resumeDemande,
            `Classe / contexte : ${classe}`,
            details ? `Précisions : ${details}` : "",
            ``,
            `Traiter la demande : ${hseLink}`,
            ``,
            `Cordialement,`,
            `Plateforme La Providence Nicolas Barré`,
          ].join("\n"),
        });
      } catch (mailErr) {
        console.error("[demandes-hse] mail direction:", mailErr);
      }
      if (record.submittedBy) {
        // Prévenir l'enseignant : la demande part à son nom, il peut l'annuler tant qu'elle est en attente.
        try {
          await transporter.sendMail({
            from: `"Demandes HSE" <${smtp.user}>`,
            to: record.createdBy.email,
            subject: `HSE — demande déposée pour vous (${etablissement})`,
            text: [
              `Bonjour ${record.createdBy.name},`,
              ``,
              `${record.submittedBy.name} a déposé en votre nom une demande d’heures supplémentaires exceptionnelles (HSE). Elle est transmise à la direction comme si vous l’aviez faite ; vous recevrez sa décision.`,
              ``,
              `Établissement : ${etablissement}`,
              `Nombre d’heures demandé : ${formatNombreHeures(nombreHeures)}`,
              `Demande :`,
              resumeDemande,
              `Classe / contexte : ${classe}`,
              ...(details ? [`Précisions : ${details}`] : []),
              ``,
              `Tant qu’elle est en attente, vous pouvez l’annuler ici : ${hseLink}`,
              ``,
              `Cordialement,`,
              `Plateforme La Providence Nicolas Barré`,
            ].join("\n"),
          });
        } catch (mailErr) {
          console.error("[demandes-hse] mail enseignant (dépôt pour son compte):", mailErr);
        }
      }
    } else {
      console.warn("[demandes-hse] SMTP non configuré — pas d’email direction.");
    }

    return NextResponse.json({ success: true, id: record.id });
  } catch (e) {
    console.error("[demandes-hse] POST", e);
    return NextResponse.json({ error: "Enregistrement impossible." }, { status: 500 });
  }
}

export async function PATCH(req: Request) {
  const gate = await requireAuth();
  if (!gate.ok) return gate.response;
  const { userId } = gate.ctx;

  const user = await safeCurrentUser();
  const roles = rolesFromUserLike(user);

  let body: { id?: string; status?: string; directionNote?: string };
  try {
    body = await req.json();
  } catch {
    return NextResponse.json({ error: "JSON invalide" }, { status: 400 });
  }

  const id = String(body?.id || "").trim();
  const statusRaw = String(body?.status || "").trim().toUpperCase();
  const directionNote = String(body?.directionNote || "").trim();

  if (!id || !["ACCEPTEE", "REFUSEE", "ANNULEE"].includes(statusRaw)) {
    return NextResponse.json({ error: "Paramètres invalides." }, { status: 400 });
  }

  try {
    const all = await getIndex();
    const idx = all.findIndex((r) => r.id === id);
    if (idx < 0) return NextResponse.json({ error: "Demande introuvable." }, { status: 404 });

    const current = all[idx];
    if (current.status !== "EN_ATTENTE") {
      return NextResponse.json({ error: "Cette demande a déjà été traitée." }, { status: 400 });
    }

    if (statusRaw === "ANNULEE") {
      if (!canCancelHseDemand(current, userId)) {
        return NextResponse.json(
          { error: "Seul l'enseignant concerné ou la personne qui a déposé la demande peut l'annuler." },
          { status: 403 },
        );
      }

      const updated: HseRecord = {
        ...current,
        status: "ANNULEE",
        updatedAt: new Date().toISOString(),
      };
      all[idx] = updated;
      await saveIndex(all);

      const dir = await resolveDirectorMail(updated.etablissement);
      const mail = await getMailer();
      if (mail?.transporter && dir.email) {
        try {
          await mail.transporter.sendMail({
            from: `"Demandes HSE" <${mail.smtp.user}>`,
            to: dir.email,
            subject: `HSE — demande annulée (${updated.etablissement})`,
            text: [
              `Bonjour ${dir.name},`,
              ``,
              updated.createdBy.userId === userId
                ? `Le demandeur ${updated.createdBy.name} (${updated.createdBy.email}) a annulé sa demande HSE encore en attente.`
                : `${user?.fullName || user?.firstName || "La personne qui l’avait déposée"} a annulé la demande HSE encore en attente de ${updated.createdBy.name} (${updated.createdBy.email}).`,
              ``,
              `Établissement : ${updated.etablissement}`,
              updated.nombreHeures != null
                ? `Nombre d’heures : ${formatNombreHeures(updated.nombreHeures)}`
                : "",
              `Demande : ${updated.resumeDemande}`,
              ``,
              `Aucune action de votre part n’est nécessaire.`,
            ]
              .filter(Boolean)
              .join("\n"),
          });
        } catch (e) {
          console.error("[demandes-hse] mail annulation direction:", e);
        }
      }

      return NextResponse.json({ success: true });
    }

    const bundle = await loadAppConfig();
    if (!canManageHseDemand(current, roles, bundle.establishments, userId)) {
      return NextResponse.json({ error: "Décision réservée à la direction concernée." }, { status: 403 });
    }

    let updated: HseRecord = {
      ...current,
      status: statusRaw as "ACCEPTEE" | "REFUSEE",
      updatedAt: new Date().toISOString(),
      decidedBy: { userId, name: user?.fullName || user?.firstName || "Direction" },
      decidedAt: new Date().toISOString(),
      directionNote: directionNote || undefined,
    };

    let acceptancePdfBuffer: Buffer | null = null;
    if (updated.status === "ACCEPTEE") {
      try {
        acceptancePdfBuffer = Buffer.from(await buildHseAcceptancePdf(updated));
        const pdfPath = `demandes-hse/acceptance/${updated.id}.pdf`;
        await putObject(pdfPath, acceptancePdfBuffer, "application/pdf");
        updated = { ...updated, acceptancePdfPath: pdfPath };
      } catch (pdfErr) {
        console.error("[demandes-hse] génération PDF attestation:", pdfErr);
      }
    }

    all[idx] = updated;
    await saveIndex(all);

    const creatorEmail = updated.createdBy.email;
    const base = await tenantAbsolutePath("/demandes-hse");

    const mail = await getMailer();
    if (mail) {
      const { smtp, transporter } = mail;
      try {
        if (creatorEmail) {
          const pdfName = hseAcceptancePdfFilename(updated);
          await transporter.sendMail({
            from: `"Demandes HSE" <${smtp.user}>`,
            to: creatorEmail,
            subject:
              updated.status === "ACCEPTEE"
                ? "Votre demande HSE a été acceptée"
                : "Votre demande HSE a été refusée",
            attachments:
              updated.status === "ACCEPTEE" && acceptancePdfBuffer
                ? [
                    {
                      filename: pdfName,
                      content: acceptancePdfBuffer,
                      contentType: "application/pdf",
                    },
                  ]
                : undefined,
            text:
              updated.status === "ACCEPTEE"
                ? [
                    `Bonjour ${updated.createdBy.name},`,
                    ``,
                    `Votre demande d’heures supplémentaires exceptionnelles a été acceptée par la direction (${updated.etablissement}).`,
                    updated.nombreHeures != null
                      ? `Nombre d’heures : ${formatNombreHeures(updated.nombreHeures)}`
                      : "",
                    `Demande : ${updated.resumeDemande}`,
                    `Classe / contexte : ${updated.classe}`,
                    updated.details ? `Précisions : ${updated.details}` : "",
                    directionNote ? `Message de la direction : ${directionNote}` : "",
                    acceptancePdfBuffer
                      ? `Vous trouverez en piece jointe l'attestation officielle d'acceptation signee par la direction.`
                      : "",
                    ``,
                    `Détail sur l’intranet : ${base}`,
                    ``,
                    `Cordialement,`,
                    `La Providence Nicolas Barré`,
                  ]
                    .filter(Boolean)
                    .join("\n")
                : [
                    `Bonjour ${updated.createdBy.name},`,
                    ``,
                    `Votre demande HSE n’a pas été acceptée.`,
                    `Établissement : ${updated.etablissement}`,
                    directionNote ? `Motif précisé par la direction : ${directionNote}` : "",
                    ``,
                    `Détail : ${base}`,
                    ``,
                    `Cordialement,`,
                    `La Providence Nicolas Barré`,
                  ]
                    .filter(Boolean)
                    .join("\n"),
          });
        }
      } catch (e) {
        console.error("[demandes-hse] mail demandeur:", e);
      }

      const nCfg = (await loadAppConfig()).notifications;
      const opsMail = process.env.HSE_OPS_EMAIL?.trim() || nCfg.hseOps || DEFAULT_HSE_OPS_EMAIL;
      if (updated.status === "ACCEPTEE" && opsMail) {
        try {
          const pdfName = hseAcceptancePdfFilename(updated);
          await transporter.sendMail({
            from: `"Demandes HSE" <${smtp.user}>`,
            to: opsMail,
            subject: `[À traiter] HSE acceptée — ${updated.etablissement}`,
            attachments: acceptancePdfBuffer
              ? [
                  {
                    filename: pdfName,
                    content: acceptancePdfBuffer,
                    contentType: "application/pdf",
                  },
                ]
              : undefined,
            text: [
              `Une demande HSE a été ACCEPTÉE par la direction.`,
              ``,
              `Demandeur : ${updated.createdBy.name} (${updated.createdBy.email})`,
              `Établissement : ${updated.etablissement}`,
              updated.nombreHeures != null
                ? `Nombre d’heures : ${formatNombreHeures(updated.nombreHeures)}`
                : "",
              `Décision par : ${updated.decidedBy?.name}`,
              `Demande : ${updated.resumeDemande}`,
              `Classe / contexte : ${updated.classe}`,
              updated.details ? `Précisions : ${updated.details}` : "",
              directionNote ? `Note direction : ${directionNote}` : "",
              ``,
              `Voir sur l’intranet : ${base}`,
            ]
              .filter(Boolean)
              .join("\n"),
          });
        } catch (e) {
          console.error("[demandes-hse] mail ops:", e);
        }
      }
    }

    return NextResponse.json({ success: true });
  } catch (e) {
    console.error("[demandes-hse] PATCH", e);
    return NextResponse.json({ error: "Mise à jour impossible." }, { status: 500 });
  }
}

import type {
  StageCompanyDetails,
  StageConvention,
  StageSignerRole,
} from "@/app/lib/stage-types";

export const STAGE_COMPANY_DETAIL_FIELDS: ReadonlyArray<{
  key: keyof StageCompanyDetails;
  label: string;
  maxLength: number;
}> = [
  { key: "name", label: "Raison sociale", maxLength: 200 },
  { key: "address", label: "Adresse (rue)", maxLength: 300 },
  { key: "postalCode", label: "Code postal", maxLength: 12 },
  { key: "city", label: "Ville", maxLength: 120 },
  { key: "siret", label: "SIRET", maxLength: 40 },
  { key: "activity", label: "Activité", maxLength: 300 },
];

export function pickCompanyDetails(company: StageCompanyDetails): StageCompanyDetails {
  return {
    name: company.name || "",
    address: company.address || "",
    postalCode: company.postalCode || undefined,
    city: company.city || undefined,
    siret: company.siret || undefined,
    activity: company.activity || "",
  };
}

/** « Ville : Rouen → Le Havre · … » */
export function describeCompanyDetailsChanges(
  previous: StageCompanyDetails,
  next: StageCompanyDetails,
): string {
  return STAGE_COMPANY_DETAIL_FIELDS.filter(
    ({ key }) => (previous[key] || "") !== (next[key] || ""),
  )
    .map(({ key, label }) => `${label} : ${previous[key] || "—"} → ${next[key] || "—"}`)
    .join(" · ");
}

/** Valide une saisie ; un champ absent de la saisie garde sa valeur actuelle. */
export function parseCompanyDetails(
  raw: unknown,
  current: StageCompanyDetails,
): { ok: true; details: StageCompanyDetails } | { ok: false; error: string } {
  const input = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const previous = pickCompanyDetails(current);
  const values = {} as Record<keyof StageCompanyDetails, string>;
  for (const { key, label, maxLength } of STAGE_COMPANY_DETAIL_FIELDS) {
    const value = typeof input[key] === "string" ? (input[key] as string) : previous[key] || "";
    const trimmed = value.replace(/\s+/g, " ").trim();
    if (trimmed.length > maxLength) return { ok: false, error: `${label} : saisie trop longue.` };
    values[key] = trimmed;
  }
  if (!values.name) return { ok: false, error: "La raison sociale est obligatoire." };
  if (!values.address) return { ok: false, error: "L'adresse est obligatoire." };

  values.siret = values.siret.replace(/[\s.]/g, "");
  // Un SIRET ancien mal formé ne bloque pas la correction d'un autre champ.
  if (values.siret && values.siret !== (previous.siret || "") && !/^\d{14}$/.test(values.siret)) {
    return { ok: false, error: "SIRET invalide : 14 chiffres attendus." };
  }

  const details: StageCompanyDetails = {
    name: values.name,
    address: values.address,
    postalCode: values.postalCode || undefined,
    city: values.city || undefined,
    siret: values.siret || undefined,
    activity: values.activity,
  };
  if (!describeCompanyDetailsChanges(previous, details)) {
    return { ok: false, error: "Aucune modification détectée." };
  }
  return { ok: true, details };
}

/** Tuteur / RH, via leur lien, une fois les signatures lancées. */
export function canRequestCompanyDetailsChange(
  convention: StageConvention,
  role: StageSignerRole,
): boolean {
  if (convention.status !== "signatures_pending" && convention.status !== "signed") return false;
  if (role !== "tuteur_entreprise" && role !== "rh_entreprise") return false;
  const sig = convention.signatures.find((s) => s.role === role);
  return Boolean(sig && sig.status !== "refuse");
}

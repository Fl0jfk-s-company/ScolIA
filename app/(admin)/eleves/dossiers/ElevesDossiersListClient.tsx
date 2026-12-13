"use client";

import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import Link from "@/app/components/ui/AppLink";
import { useRouter, useSearchParams } from "next/navigation";
import ModulePageHeader from "@/app/components/module-chrome/ModulePageHeader";
import ModulePageShell from "@/app/components/module-chrome/ModulePageShell";
import { schoolClassesMatch } from "@/app/lib/school-classes-catalog";
import { personMatchesSearchQuery } from "@/app/lib/person-name-search";
import {
  accompagnementKindDef,
  type AccompagnementKind,
} from "@/app/lib/eleve-pap";
import {
  DOCUMENT_ACCESS_DURATION_OPTIONS,
  documentAccessDurationLabel,
} from "@/app/lib/eleve-document-access-duration";
import ElevePhotoLazy from "@/app/components/eleves/ElevePhotoLazy";
import InscriptionDocsDropZone from "@/app/components/eleves/InscriptionDocsDropZone";
import { uploadInscriptionDocuments } from "@/app/lib/inscription-docs-upload-client";
import FamilleConnueCard, { type FamilleConnue } from "@/app/(admin)/eleves/dossiers/FamilleConnueCard";

type EleveAccompagnementListDoc = {
  kind: AccompagnementKind;
  id: string;
  canOpen: boolean;
  fileUrl: string | null;
};

type EleveRow = {
  id: string;
  nom: string;
  prenom: string;
  classe: string | null;
  classeLabel?: string | null;
  status: string;
  siteId: string | null;
  siteLabel?: string | null;
  folderName: string;
  ine: string | null;
  photoUrl?: string | null;
  accompagnements?: EleveAccompagnementListDoc[];
  accompagnementKinds?: AccompagnementKind[];
  hasPap?: boolean;
  hasPai?: boolean;
  hasPps?: boolean;
  hasGevasco?: boolean;
};

type SiteOption = { siteId: string; label: string };

type ClassOption = {
  value: string;
  label: string;
  siteId: string | null;
  siteLabel: string | null;
};

type Preinsc = {
  id: string;
  nom: string;
  prenom: string;
  siteId: string | null;
  niveauVise: string | null;
  status: string;
  createdAt: string;
};

type AccessReq = {
  id: string;
  documentId: string;
  status: string;
  durationDays: number;
  note: string | null;
  docTitle?: string;
  docTiroir?: string;
  eleveId?: string;
  eleveNom?: string;
  elevePrenom?: string;
  eleveClasse?: string | null;
  requesterName?: string | null;
  requesterEmail?: string | null;
};

const STATUS_OPTIONS = [
  { value: "inscrit", label: "Scolarisé" },
  { value: "all", label: "Tous statuts" },
  { value: "preinscrit", label: "Préinscription" },
  { value: "ancien", label: "Ancien" },
];

export default function ElevesDossiersListClient() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const [eleves, setEleves] = useState<EleveRow[]>([]);
  const [preinsc, setPreinsc] = useState<Preinsc[]>([]);
  const [accessReqs, setAccessReqs] = useState<AccessReq[]>([]);
  const [canDecideAccess, setCanDecideAccess] = useState(false);
  const [canViewFullHub, setCanViewFullHub] = useState(false);
  const [canManagePreinscriptions, setCanManagePreinscriptions] = useState(false);
  const [canOpenDetail, setCanOpenDetail] = useState(true);
  const [profScoped, setProfScoped] = useState(false);
  const [sites, setSites] = useState<SiteOption[]>([]);
  const [siteLabelById, setSiteLabelById] = useState<Record<string, string>>({});
  const [classOptions, setClassOptions] = useState<ClassOption[]>([]);
  const [listMessage, setListMessage] = useState<string | null>(null);
  const [metaReady, setMetaReady] = useState(false);
  const [q, setQ] = useState(() => searchParams.get("q")?.trim() || "");
  const [siteFilter, setSiteFilter] = useState(() => searchParams.get("site")?.trim() || "");
  const [classeFilter, setClasseFilter] = useState(
    () => searchParams.get("classe")?.trim() || "",
  );
  const [statusFilter, setStatusFilter] = useState(
    () => searchParams.get("status")?.trim() || "inscrit",
  );
  const [preSiteFilter, setPreSiteFilter] = useState("");
  const [tab, setTab] = useState<"dossiers" | "preinscriptions" | "acces">(() => {
    const t = searchParams.get("tab");
    if (t === "preinscriptions" || t === "acces") return t;
    return "dossiers";
  });
  const [error, setError] = useState<string | null>(null);
  const [listLoading, setListLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [showCreate, setShowCreate] = useState(false);
  const [createBusy, setCreateBusy] = useState(false);
  const [createPendingFiles, setCreatePendingFiles] = useState<File[]>([]);
  const [createUploadProgress, setCreateUploadProgress] = useState<string | null>(null);
  type CreateParentSlot = {
    firstName: string;
    lastName: string;
    email: string;
    phone: string;
  };
  const emptyParentSlot = (): CreateParentSlot => ({
    firstName: "",
    lastName: "",
    email: "",
    phone: "",
  });
  const [createForm, setCreateForm] = useState({
    prenom: "",
    nom: "",
    parents: [emptyParentSlot(), emptyParentSlot()] as CreateParentSlot[],
    classe: "",
    siteId: "",
    /** Foyer existant choisi (« C'est cette famille »), vide sinon. */
    foyerId: "",
  });
  const [famillesConnues, setFamillesConnues] = useState<FamilleConnue[]>([]);
  const [famillesEcartees, setFamillesEcartees] = useState<string[]>([]);

  /** Dès qu'un e-mail parent est saisi : cette famille est-elle déjà chez nous ? */
  async function chercherFamille(parents: CreateParentSlot[]) {
    const emails = parents.map((p) => p.email.trim()).filter((e) => e.includes("@"));
    if (!emails.length) {
      setFamillesConnues([]);
      setCreateForm((f) => ({ ...f, foyerId: "" }));
      return;
    }
    try {
      const res = await fetch("/api/eleves/famille-connue", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ emails }),
      });
      if (!res.ok) return;
      const j = (await res.json()) as { familles?: FamilleConnue[] };
      const familles = Array.isArray(j.familles) ? j.familles : [];
      setFamillesConnues(familles);
      // Famille choisie qui ne correspond plus aux e-mails saisis : on l'oublie.
      setCreateForm((f) =>
        f.foyerId && !familles.some((fam) => fam.foyerId === f.foyerId) ? { ...f, foyerId: "" } : f,
      );
    } catch {
      // Aide facultative : silencieuse si indisponible.
    }
  }

  function choisirFamille(fam: FamilleConnue) {
    setCreateForm((f) => {
      const fromFoyer = fam.responsables.slice(0, 4).map((r) => ({
        firstName: r.prenom,
        lastName: r.nom,
        email: r.email || "",
        phone: r.telephone || "",
      }));
      const nomEnfant = fam.enfants[0]?.nom || fam.responsables[0]?.nom || "";
      return {
        ...f,
        foyerId: fam.foyerId,
        parents: fromFoyer.length ? fromFoyer : f.parents,
        nom: f.nom.trim() ? f.nom : nomEnfant,
      };
    });
  }

  useEffect(() => {
    const nextClasse = searchParams.get("classe")?.trim() || "";
    const nextQ = searchParams.get("q")?.trim() || "";
    const nextSite = searchParams.get("site")?.trim() || "";
    const nextStatus = searchParams.get("status")?.trim() || "inscrit";
    const nextTab = searchParams.get("tab");
    setClasseFilter(nextClasse);
    setQ(nextQ);
    setSiteFilter(nextSite);
    setStatusFilter(nextStatus);
    if (nextTab === "preinscriptions" || nextTab === "acces" || nextTab === "dossiers") {
      setTab(nextTab);
    }
  }, [searchParams]);

  useEffect(() => {
    if (tab === "preinscriptions" && !canManagePreinscriptions) setTab("dossiers");
    if (tab === "acces" && (!canViewFullHub || !canOpenDetail)) setTab("dossiers");
  }, [tab, canManagePreinscriptions, canViewFullHub, canOpenDetail]);

  const listQueryString = useMemo(() => {
    const p = new URLSearchParams();
    if (q.trim()) p.set("q", q.trim());
    if (classeFilter) p.set("classe", classeFilter);
    if (siteFilter) p.set("site", siteFilter);
    if (statusFilter) p.set("status", statusFilter);
    if (tab !== "dossiers") p.set("tab", tab);
    const s = p.toString();
    return s ? `?${s}` : "";
  }, [q, classeFilter, siteFilter, statusFilter, tab]);

  useEffect(() => {
    if (!metaReady) return;
    const target = `/eleves/dossiers${listQueryString}`;
    const current = `${window.location.pathname}${window.location.search}`;
    if (current !== target) {
      router.replace(target, { scroll: false });
    }
  }, [listQueryString, metaReady, router]);

  const dossierHref = useCallback(
    (eleveId: string) => {
      const retour = listQueryString || "";
      if (!retour) return `/eleves/dossier/${eleveId}`;
      return `/eleves/dossier/${eleveId}?retour=${encodeURIComponent(retour)}`;
    },
    [listQueryString],
  );

  const loadMeta = useCallback(async () => {
    const res = await fetch("/api/eleves/dossiers/list?meta=1", { cache: "no-store" });
    if (!res.ok) return;
    const j = (await res.json()) as {
      canViewFullHub: boolean;
      canManagePreinscriptions?: boolean;
      canOpenDetail?: boolean;
      profScoped: boolean;
      sites: SiteOption[];
      siteLabelById?: Record<string, string>;
      classOptions?: ClassOption[];
      message?: string;
    };
    setCanViewFullHub(Boolean(j.canViewFullHub));
    setCanManagePreinscriptions(Boolean(j.canManagePreinscriptions));
    setCanOpenDetail(j.canOpenDetail !== false);
    setProfScoped(Boolean(j.profScoped));
    setSites(j.sites || []);
    setSiteLabelById(j.siteLabelById || {});
    setClassOptions(j.classOptions || []);
    if (j.message) setListMessage(j.message);
    setMetaReady(true);
  }, []);

  const loadDossiers = useCallback(async () => {
    setListLoading(true);
    const res = await fetch("/api/eleves/dossiers/list", { cache: "no-store" });
    if (!res.ok) {
      const j = (await res.json().catch(() => ({}))) as { error?: string };
      throw new Error(j.error || `Erreur ${res.status}`);
    }
    const j = (await res.json()) as {
      eleves: EleveRow[];
      canViewFullHub: boolean;
      canManagePreinscriptions?: boolean;
      canOpenDetail?: boolean;
      profScoped: boolean;
      assignedClasses: string[];
      sites: SiteOption[];
      siteLabelById?: Record<string, string>;
      classOptions?: ClassOption[];
      message?: string;
    };
    setEleves(j.eleves || []);
    setCanViewFullHub(Boolean(j.canViewFullHub));
    setCanManagePreinscriptions(Boolean(j.canManagePreinscriptions));
    setCanOpenDetail(j.canOpenDetail !== false);
    setProfScoped(Boolean(j.profScoped));
    setSites(j.sites || []);
    setSiteLabelById(j.siteLabelById || {});
    setClassOptions(j.classOptions || []);
    setListMessage(j.message ?? null);
    setMetaReady(true);
    setListLoading(false);
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        setError(null);
        await Promise.all([loadMeta(), loadDossiers()]);
      } catch (e) {
        setError(e instanceof Error ? e.message : "Erreur chargement");
        setMetaReady(true);
        setListLoading(false);
      }
    })();
  }, [loadDossiers, loadMeta]);

  useEffect(() => {
    if (!canManagePreinscriptions && !(canViewFullHub && canOpenDetail)) return;
    void (async () => {
      try {
        const fetches: Promise<Response>[] = [];
        if (canManagePreinscriptions) {
          fetches.push(fetch("/api/eleves/preinscriptions?status=pending"));
        }
        if (canViewFullHub && canOpenDetail) {
          fetches.push(fetch("/api/eleves/document-access-requests?status=pending"));
        }
        const results = await Promise.all(fetches);
        let idx = 0;
        if (canManagePreinscriptions) {
          const pr = results[idx++]!;
          if (pr.ok) {
            const j = (await pr.json()) as { preinscriptions: Preinsc[] };
            setPreinsc(j.preinscriptions || []);
          }
        }
        if (canViewFullHub && canOpenDetail) {
          const ar = results[idx++]!;
          if (ar.ok) {
            const j = (await ar.json()) as { requests: AccessReq[]; canDecide: boolean };
            setAccessReqs(j.requests || []);
            setCanDecideAccess(Boolean(j.canDecide));
          }
        }
      } catch {
        /* onglets admin secondaires */
      }
    })();
  }, [canManagePreinscriptions, canViewFullHub, canOpenDetail]);

  async function decideAccess(
    id: string,
    decision: "approved" | "rejected",
    durationDays?: number,
  ) {
    setBusy(true);
    setError(null);
    try {
      const res = await fetch("/api/eleves/document-access-requests", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id, decision, durationDays }),
      });
      const j = (await res.json().catch(() => ({}))) as { error?: string };
      if (!res.ok) throw new Error(j.error || "Échec");
      setAccessReqs((prev) => prev.filter((r) => r.id !== id));
    } catch (e) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  const hasActiveSearch = Boolean(
    q.trim() ||
      classeFilter ||
      siteFilter ||
      (statusFilter && statusFilter !== "inscrit"),
  );

  const filtered = useMemo(() => {
    if (!hasActiveSearch) return [];
    const needle = q.trim().toLowerCase();
    return eleves.filter((e) => {
      if (siteFilter && e.siteId !== siteFilter) return false;
      if (classeFilter && !schoolClassesMatch(e.classe, classeFilter)) return false;
      if (statusFilter && statusFilter !== "all" && e.status !== statusFilter) return false;
      if (!needle) return true;
      return personMatchesSearchQuery(
        {
          nom: e.nom,
          prenom: e.prenom,
          extras: [e.classe, e.classeLabel, e.ine, e.siteLabel],
        },
        needle,
      );
    });
  }, [eleves, q, siteFilter, classeFilter, statusFilter, hasActiveSearch]);

  const classOptionsForSite = useMemo(() => {
    if (!siteFilter) return classOptions;
    return classOptions.filter((c) => !c.siteId || c.siteId === siteFilter);
  }, [classOptions, siteFilter]);

  const preFiltered = useMemo(() => {
    if (!preSiteFilter) return preinsc;
    return preinsc.filter((p) => p.siteId === preSiteFilter);
  }, [preinsc, preSiteFilter]);

  const preSites = useMemo(() => {
    const ids = new Set<string>();
    for (const p of preinsc) if (p.siteId) ids.add(p.siteId);
    return [...ids].sort((a, b) => {
      const la = siteLabelById[a] || a;
      const lb = siteLabelById[b] || b;
      return la.localeCompare(lb, "fr", { sensitivity: "base" });
    });
  }, [preinsc, siteLabelById]);

  const statusLabel = (status: string): string => {
    const hit = STATUS_OPTIONS.find((o) => o.value === status);
    return hit?.label || status;
  };

  function clearSearch() {
    setQ("");
    setSiteFilter("");
    setClasseFilter("");
    setStatusFilter("inscrit");
  }

  async function decide(id: string, action: "accept" | "reject") {
    const res = await fetch("/api/eleves/preinscriptions", {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id, action }),
    });
    const j = (await res.json().catch(() => ({}))) as { error?: string; eleve?: { id: string } };
    if (!res.ok) {
      setError(j.error || "Échec");
      return;
    }
    setPreinsc((prev) => prev.filter((p) => p.id !== id));
    if (action === "accept" && j.eleve?.id) {
      router.push(dossierHref(j.eleve.id));
    }
  }

  function updateParentSlot(index: number, patch: Partial<CreateParentSlot>) {
    setCreateForm((f) => ({
      ...f,
      parents: f.parents.map((p, i) => (i === index ? { ...p, ...patch } : p)),
    }));
  }

  function addParentSlot() {
    setCreateForm((f) => {
      if (f.parents.length >= 4) return f;
      return { ...f, parents: [...f.parents, emptyParentSlot()] };
    });
  }

  function removeParentSlot(index: number) {
    setCreateForm((f) => {
      if (f.parents.length <= 1 || index === 0) return f;
      return { ...f, parents: f.parents.filter((_, i) => i !== index) };
    });
  }

  async function createDossier(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setCreateBusy(true);
    setCreateUploadProgress(null);
    try {
      const parents = createForm.parents
        .map((p) => ({
          firstName: p.firstName.trim() || null,
          lastName: p.lastName.trim() || null,
          email: p.email.trim() || null,
          phone: p.phone.trim() || null,
        }))
        .filter((p) => p.firstName || p.lastName || p.email || p.phone);

      const res = await fetch("/api/eleves/create", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          prenom: createForm.prenom,
          nom: createForm.nom,
          parents,
          classe: createForm.classe || null,
          siteId: createForm.siteId || null,
          foyerId: createForm.foyerId || null,
        }),
      });
      const j = (await res.json().catch(() => ({}))) as {
        error?: string;
        eleve?: { id: string };
        inscriptionDocsUrl?: string;
      };
      if (!res.ok || !j.eleve?.id) {
        setError(j.error || "Création impossible.");
        return;
      }

      const pending = createPendingFiles;
      if (pending.length > 0) {
        setCreateUploadProgress(`Dépôt des pièces (0/${pending.length})…`);
        const uploadResults = await uploadInscriptionDocuments({
          eleveId: j.eleve.id,
          files: pending,
          onProgress: (done, total, current) => {
            if (done >= total) {
              setCreateUploadProgress("Finalisation…");
              return;
            }
            setCreateUploadProgress(`Pièce ${done + 1}/${total} — ${current} (OCR…)`);
          },
        });
        const failed = uploadResults.filter((r) => !r.ok);
        if (failed.length > 0) {
          setError(
            `Dossier créé, mais ${failed.length} pièce(s) en échec : ${failed
              .slice(0, 2)
              .map((r) => r.error || r.fileName)
              .join(" · ")}. Vous pouvez les rajouter sur la page documents.`,
          );
        }
      }

      setShowCreate(false);
      setCreatePendingFiles([]);
      setCreateForm({
        prenom: "",
        nom: "",
        parents: [emptyParentSlot(), emptyParentSlot()],
        classe: "",
        siteId: "",
        foyerId: "",
      });
      setFamillesConnues([]);
      setFamillesEcartees([]);
      // Les nouveaux dossiers sont `preinscrit` : le filtre défaut « Scolarisé »
      // les masque. On force le filtre dans l’URL de retour pour le retrouver.
      const retour = "?status=preinscrit";
      setStatusFilter("preinscrit");
      await loadDossiers();
      const base =
        j.inscriptionDocsUrl || `/eleves/dossier/${j.eleve.id}`;
      const sep = base.includes("?") ? "&" : "?";
      router.push(`${base}${sep}retour=${encodeURIComponent(retour)}`);
    } catch {
      setError("Erreur réseau — réessayez.");
    } finally {
      setCreateBusy(false);
      setCreateUploadProgress(null);
    }
  }

  return (
    <ModulePageShell maxWidthClass="max-w-5xl">
      <ModulePageHeader
        title="Dossiers élèves"
        description={
          profScoped
            ? "Recherchez un élève de vos classes — fiche pédagogique uniquement."
            : canManagePreinscriptions
              ? "Recherchez un élève, ou gérez les préinscriptions."
              : "Recherchez un élève dans le référentiel."
        }
        actions={
          canManagePreinscriptions ? (
            <div className="flex flex-wrap items-center gap-3">
              <button
                type="button"
                onClick={() => {
                  setShowCreate((v) => !v);
                  setCreatePendingFiles([]);
                }}
                className="rounded-xl bg-sky-700 px-3 py-2 text-sm font-bold text-white hover:bg-sky-800"
              >
                {showCreate ? "Fermer" : "Créer un dossier"}
              </button>
              <Link href="/preinscription" className="text-sm font-bold text-indigo-600 hover:underline">
                Formulaire public
              </Link>
              <Link href="/eleves/dossiers/foyers" className="text-sm font-bold text-indigo-600 hover:underline">
                Foyers
              </Link>
              <Link
                href="/eleves/dossiers/foyers/import"
                className="text-sm font-bold text-indigo-600 hover:underline"
              >
                Importer les foyers
              </Link>
            </div>
          ) : null
        }
      />

      <div className="mb-4 flex flex-wrap gap-2">
        <button
          type="button"
          onClick={() => setTab("dossiers")}
          className={`rounded-xl px-4 py-2 text-sm font-bold border ${
            tab === "dossiers" ? "bg-slate-900 text-white" : "bg-white border-slate-200"
          }`}
        >
          {hasActiveSearch ? `Dossiers (${filtered.length})` : "Dossiers"}
        </button>
        {canManagePreinscriptions ? (
          <button
            type="button"
            onClick={() => setTab("preinscriptions")}
            className={`rounded-xl px-4 py-2 text-sm font-bold border ${
              tab === "preinscriptions" ? "bg-slate-900 text-white" : "bg-white border-slate-200"
            }`}
          >
            Préinscriptions ({preFiltered.length})
          </button>
        ) : null}
        {canViewFullHub && canOpenDetail ? (
          <button
            type="button"
            onClick={() => setTab("acces")}
            className={`rounded-xl px-4 py-2 text-sm font-bold border ${
              tab === "acces" ? "bg-slate-900 text-white" : "bg-white border-slate-200"
            }`}
          >
            Accès documents ({accessReqs.length})
          </button>
        ) : null}
      </div>

      {error ? <p className="mb-3 text-sm text-red-600">{error}</p> : null}
      {listMessage ? <p className="mb-3 text-sm text-amber-700">{listMessage}</p> : null}

      {showCreate && canManagePreinscriptions ? (
        <form
          onSubmit={(e) => void createDossier(e)}
          className="mb-6 rounded-3xl border border-sky-200 bg-sky-50/60 p-5 shadow-sm sm:p-6"
        >
          <h2 className="text-sm font-bold uppercase tracking-wide text-sky-800">
            Nouveau dossier préinscrit
          </h2>
          <p className="mt-1 text-sm text-slate-600">
            Commencez par l’e-mail d’un parent : si la famille a déjà un enfant chez nous, elle est
            reconnue et vous pouvez la reprendre (parents remplis, même foyer). Chaque e-mail sert
            ensuite à prendre un RDV d’inscription. Vous pouvez déjà déposer les pièces ici : l’IA
            reconnaît le type et ajoute le nom de l’élève au titre.
          </p>
          <div className="mt-4 space-y-4">
            <p className="text-sm font-semibold text-slate-800">1. Parents / personnes du foyer</p>
            {createForm.parents.map((parent, index) => (
              <div
                key={index}
                className="rounded-2xl border border-sky-100 bg-white/80 p-4"
              >
                <div className="mb-3 flex items-center justify-between gap-2">
                  <p className="text-sm font-bold text-sky-900">
                    Parent / responsable {index + 1}
                    {index === 0 ? (
                      <span className="ml-2 font-normal text-slate-500">
                        {createForm.foyerId
                          ? "(repris du foyer)"
                          : "(e-mail, prénom, nom et téléphone requis)"}
                      </span>
                    ) : null}
                  </p>
                  {index > 0 && createForm.parents.length > 1 ? (
                    <button
                      type="button"
                      onClick={() => removeParentSlot(index)}
                      className="text-xs font-semibold text-slate-500 hover:text-red-600"
                    >
                      Retirer
                    </button>
                  ) : null}
                </div>
                <div className="grid gap-3 sm:grid-cols-2">
                  <label className="block text-sm">
                    <span className="font-semibold text-slate-800">E-mail</span>
                    <input
                      required={index === 0}
                      type="email"
                      className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                      value={parent.email}
                      onChange={(e) => updateParentSlot(index, { email: e.target.value })}
                      onBlur={() => void chercherFamille(createForm.parents)}
                      placeholder={index === 0 ? "requis" : "si connu"}
                    />
                  </label>
                  <label className="block text-sm">
                    <span className="font-semibold text-slate-800">Prénom</span>
                    <input
                      className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                      required={!createForm.foyerId && (index === 0 || parent.email.trim() !== "")}
                      value={parent.firstName}
                      onChange={(e) => updateParentSlot(index, { firstName: e.target.value })}
                      placeholder={index === 0 || parent.email.trim() ? "requis" : "si connu"}
                    />
                  </label>
                  <label className="block text-sm">
                    <span className="font-semibold text-slate-800">Nom</span>
                    <input
                      className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                      required={!createForm.foyerId && (index === 0 || parent.email.trim() !== "")}
                      value={parent.lastName}
                      onChange={(e) => updateParentSlot(index, { lastName: e.target.value })}
                      placeholder={index === 0 || parent.email.trim() ? "requis" : "si connu"}
                    />
                  </label>
                  <label className="block text-sm">
                    <span className="font-semibold text-slate-800">Téléphone</span>
                    <input
                      type="tel"
                      required={!createForm.foyerId && index === 0}
                      placeholder={index === 0 ? "requis" : "si connu"}
                      className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                      value={parent.phone}
                      onChange={(e) => updateParentSlot(index, { phone: e.target.value })}
                    />
                  </label>
                </div>
              </div>
            ))}
            {createForm.parents.length < 4 ? (
              <button
                type="button"
                onClick={addParentSlot}
                className="rounded-xl border border-dashed border-sky-300 bg-white px-4 py-2 text-sm font-semibold text-sky-800 hover:bg-sky-50"
              >
                + Ajouter une personne du foyer
              </button>
            ) : null}
          </div>

          <FamilleConnueCard
            familles={famillesConnues.filter((fam) => !famillesEcartees.includes(fam.foyerId))}
            choisie={famillesConnues.find((fam) => fam.foyerId === createForm.foyerId) || null}
            onChoisir={choisirFamille}
            onEcarter={(id) => setFamillesEcartees((prev) => [...prev, id])}
            onAnnuler={() => setCreateForm((f) => ({ ...f, foyerId: "" }))}
          />

          <p className="mt-5 text-sm font-semibold text-slate-800">2. Élève</p>
          <div className="mt-2 grid gap-3 sm:grid-cols-2">
            <label className="block text-sm">
              <span className="font-semibold text-slate-800">Prénom élève</span>
              <input
                required
                className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                value={createForm.prenom}
                onChange={(e) => setCreateForm((f) => ({ ...f, prenom: e.target.value }))}
              />
            </label>
            <label className="block text-sm">
              <span className="font-semibold text-slate-800">Nom élève</span>
              <input
                required
                className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                value={createForm.nom}
                onChange={(e) => setCreateForm((f) => ({ ...f, nom: e.target.value }))}
              />
            </label>
            <label className="block text-sm">
              <span className="font-semibold text-slate-800">Niveau / classe visé</span>
              <input
                className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                placeholder="Ex. Seconde, 6e…"
                value={createForm.classe}
                onChange={(e) => setCreateForm((f) => ({ ...f, classe: e.target.value }))}
              />
            </label>
            {sites.length > 0 ? (
              <label className="block text-sm">
                <span className="font-semibold text-slate-800">Site</span>
                <select
                  className="mt-1 w-full rounded-xl border border-slate-200 bg-white px-3 py-2"
                  value={createForm.siteId}
                  onChange={(e) => setCreateForm((f) => ({ ...f, siteId: e.target.value }))}
                >
                  <option value="">—</option>
                  {sites.map((s) => (
                    <option key={s.siteId} value={s.siteId}>
                      {s.label || s.siteId}
                    </option>
                  ))}
                </select>
              </label>
            ) : null}
          </div>

          <div className="mt-5">
            <p className="mb-2 text-sm font-semibold text-slate-800">
              Pièces d’inscription (optionnel)
            </p>
            <InscriptionDocsDropZone
              busy={createBusy}
              progressLabel={createUploadProgress}
              hint={
                createForm.prenom.trim() && createForm.nom.trim()
                  ? `Seront nommées pour ${createForm.prenom.trim()} ${createForm.nom.trim().toUpperCase()}`
                  : "Les fichiers seront analysés à la création du dossier"
              }
              onFiles={(files) => {
                setCreatePendingFiles((prev) => [...prev, ...files]);
              }}
            />
            {createPendingFiles.length > 0 ? (
              <ul className="mt-3 space-y-1 text-sm text-slate-700">
                {createPendingFiles.map((f, idx) => (
                  <li
                    key={`${f.name}-${f.size}-${idx}`}
                    className="flex items-center justify-between gap-2"
                  >
                    <span className="truncate">{f.name}</span>
                    <button
                      type="button"
                      disabled={createBusy}
                      className="shrink-0 text-xs font-semibold text-red-600 hover:underline disabled:opacity-50"
                      onClick={() =>
                        setCreatePendingFiles((prev) => prev.filter((_, i) => i !== idx))
                      }
                    >
                      Retirer
                    </button>
                  </li>
                ))}
              </ul>
            ) : null}
          </div>

          <button
            type="submit"
            disabled={createBusy}
            className="mt-4 rounded-xl bg-sky-700 px-4 py-2.5 text-sm font-bold text-white hover:bg-sky-800 disabled:opacity-50"
          >
            {createBusy
              ? createUploadProgress || "Création…"
              : createPendingFiles.length > 0
                ? `Créer le dossier (${createPendingFiles.length} pièce${createPendingFiles.length > 1 ? "s" : ""})`
                : "Créer le dossier"}
          </button>
        </form>
      ) : null}

      {tab === "dossiers" ? (
        <div className="space-y-4">
          <div className="rounded-3xl border border-slate-200/80 bg-gradient-to-br from-white via-white to-slate-50 p-5 shadow-sm sm:p-6">
            <label htmlFor="dossier-search" className="mb-2 block text-sm font-bold text-slate-800">
              Rechercher un élève
            </label>
            <input
              id="dossier-search"
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Nom, prénom, classe, INE…"
              autoComplete="off"
              className="w-full rounded-2xl border border-slate-200 bg-white px-5 py-4 text-base text-slate-900 shadow-inner outline-none transition focus:border-indigo-300 focus:ring-2 focus:ring-indigo-100"
            />
            <div className="mt-3 flex flex-wrap items-center gap-2">
              {canViewFullHub ? (
                <>
                  <select
                    value={siteFilter}
                    onChange={(e) => {
                      setSiteFilter(e.target.value);
                      setClasseFilter("");
                    }}
                    className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm"
                    aria-label="Établissement"
                  >
                    <option value="">Tous les établissements</option>
                    {sites.map((s) => (
                      <option key={s.siteId} value={s.siteId}>
                        {s.label || s.siteId}
                      </option>
                    ))}
                  </select>
                  <select
                    value={statusFilter}
                    onChange={(e) => setStatusFilter(e.target.value)}
                    className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm"
                    aria-label="Statut"
                  >
                    {STATUS_OPTIONS.map((o) => (
                      <option key={o.value || "all"} value={o.value}>
                        {o.label}
                      </option>
                    ))}
                  </select>
                </>
              ) : null}
              <select
                value={classeFilter}
                onChange={(e) => setClasseFilter(e.target.value)}
                className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm"
                aria-label="Classe"
              >
                <option value="">{profScoped ? "Toutes mes classes" : "Toutes les classes"}</option>
                {classOptionsForSite.map((c) => (
                  <option key={c.value} value={c.value}>
                    {c.label}
                  </option>
                ))}
              </select>
              {canViewFullHub ? (
                <Link
                  href="/parametres?tab=classes"
                  className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold text-indigo-700 hover:bg-indigo-50"
                >
                  Ranger les classes
                </Link>
              ) : null}
              {hasActiveSearch ? (
                <button
                  type="button"
                  onClick={clearSearch}
                  className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-semibold text-slate-600 hover:bg-slate-50"
                >
                  Effacer
                </button>
              ) : null}
              {hasActiveSearch && metaReady ? (
                <span className="ml-auto text-xs font-semibold text-slate-500">
                  {filtered.length} résultat{filtered.length > 1 ? "s" : ""}
                </span>
              ) : null}
            </div>
          </div>

          {!metaReady ? (
            <p className="px-2 text-center text-sm text-slate-500">Chargement des établissements…</p>
          ) : !hasActiveSearch ? (
            <div className="rounded-3xl border border-dashed border-slate-200 bg-slate-50/80 px-6 py-12 text-center">
              <p className="text-base font-semibold text-slate-800">Affinez la recherche</p>
              <p className="mt-2 text-sm text-slate-500">
                Tapez un nom, choisissez un établissement ou une classe. Les dossiers créés
                manuellement sont en « Préinscription » — changez le statut ci-dessus pour les
                voir (le filtre « Scolarisé » ne les affiche pas). Les anciens élèves (sortis)
                sont exclus par défaut — choisissez « Ancien » ou « Tous statuts » pour les
                inclure.
              </p>
            </div>
          ) : listLoading ? (
            <p className="px-2 text-center text-sm text-slate-500">Chargement des dossiers…</p>
          ) : (
            <ul className="overflow-hidden rounded-3xl border border-slate-200/80 bg-white shadow-sm">
              {filtered.slice(0, 200).map((e) => {
                const initials = `${e.prenom.charAt(0)}${e.nom.charAt(0)}`.toUpperCase() || "?";
                const accompagnementDocs: EleveAccompagnementListDoc[] =
                  e.accompagnements?.length
                    ? e.accompagnements
                    : (
                        e.accompagnementKinds?.length
                          ? e.accompagnementKinds
                          : ([
                              ...(e.hasPap ? (["pap"] as const) : []),
                              ...(e.hasPai ? (["pai"] as const) : []),
                              ...(e.hasPps ? (["pps"] as const) : []),
                              ...(e.hasGevasco ? (["gevasco"] as const) : []),
                            ] as AccompagnementKind[])
                      ).map((kind) => ({
                        kind,
                        id: "",
                        canOpen: false,
                        fileUrl: null,
                      }));
                const rowMain = (
                  <>
                      {e.photoUrl ? (
                        <ElevePhotoLazy
                          eleveId={e.id}
                          photoUrl={e.photoUrl}
                          initials={initials}
                          className="h-12 w-12 shrink-0 rounded-2xl ring-1 ring-slate-200 sm:h-14 sm:w-14"
                          initialsClassName="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-gradient-to-br from-slate-600 to-slate-800 text-sm font-black tracking-wide text-white shadow-inner sm:h-14 sm:w-14 sm:text-base"
                        />
                      ) : (
                        <div
                          className="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-gradient-to-br from-slate-600 to-slate-800 text-sm font-black tracking-wide text-white shadow-inner sm:h-14 sm:w-14 sm:text-base"
                          aria-hidden
                        >
                          {initials}
                        </div>
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                          <p className="truncate text-base font-semibold text-slate-900">
                            {e.prenom} {e.nom}
                          </p>
                          {canViewFullHub && e.status ? (
                            <span className="rounded-full bg-slate-100 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wide text-slate-600">
                              {statusLabel(e.status)}
                            </span>
                          ) : null}
                        </div>
                        <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-sm text-slate-600">
                          <span className="font-medium text-slate-800">
                            {e.classeLabel || e.classe || "Classe non renseignée"}
                          </span>
                          {canViewFullHub && e.siteLabel ? (
                            <>
                              <span className="text-slate-300" aria-hidden>
                                ·
                              </span>
                              <span>{e.siteLabel}</span>
                            </>
                          ) : null}
                          {canViewFullHub && e.ine ? (
                            <>
                              <span className="text-slate-300" aria-hidden>
                                ·
                              </span>
                              <span className="font-mono text-xs text-slate-500">INE {e.ine}</span>
                            </>
                          ) : null}
                        </div>
                      </div>
                  </>
                );
                const badges = accompagnementDocs.length > 0 ? (
                  <div className="flex shrink-0 flex-wrap items-center justify-end gap-1">
                    {accompagnementDocs.map((acc) => {
                      const code = accompagnementKindDef(acc.kind).code;
                      const className =
                        "rounded-full bg-rose-600 px-2 py-0.5 text-[10px] font-black uppercase tracking-wide text-white transition hover:bg-rose-700";
                      if (acc.canOpen && acc.fileUrl) {
                        return (
                          <a
                            key={`${acc.kind}-${acc.id || code}`}
                            href={acc.fileUrl}
                            target="_blank"
                            rel="noopener noreferrer"
                            className={className}
                            title={`Ouvrir / télécharger le ${code}`}
                            onClick={(ev) => ev.stopPropagation()}
                          >
                            {code}
                          </a>
                        );
                      }
                      if (canOpenDetail) {
                        return (
                          <Link
                            key={`${acc.kind}-${acc.id || code}`}
                            href={dossierHref(e.id)}
                            className={className}
                            title={`Voir le dossier — ${code}`}
                            onClick={(ev) => ev.stopPropagation()}
                          >
                            {code}
                          </Link>
                        );
                      }
                      return (
                        <span
                          key={`${acc.kind}-${acc.id || code}`}
                          className={className}
                          title={code}
                        >
                          {code}
                        </span>
                      );
                    })}
                  </div>
                ) : null;
                return (
                  <li key={e.id} className="border-b border-slate-100 last:border-b-0">
                    {canOpenDetail ? (
                      <div className="group flex items-center gap-2 px-3 py-3 sm:gap-3 sm:px-4 sm:py-3.5">
                        <Link
                          href={dossierHref(e.id)}
                          className="flex min-w-0 flex-1 items-center gap-3 transition hover:opacity-90 sm:gap-4"
                        >
                          {rowMain}
                        </Link>
                        {badges}
                        <Link
                          href={dossierHref(e.id)}
                          className="shrink-0 text-slate-300 transition group-hover:translate-x-0.5 group-hover:text-indigo-600"
                          aria-label={`Ouvrir le dossier de ${e.prenom} ${e.nom}`}
                        >
                          →
                        </Link>
                      </div>
                    ) : (
                      <div
                        className="flex items-center gap-2 px-3 py-3 sm:gap-3 sm:px-4 sm:py-3.5"
                        title="Consultation liste uniquement — ouverture du dossier réservée à d’autres rôles"
                      >
                        <div className="flex min-w-0 flex-1 items-center gap-3 sm:gap-4">
                          {rowMain}
                        </div>
                        {badges}
                      </div>
                    )}
                  </li>
                );
              })}
              {filtered.length === 0 ? (
                <li className="px-4 py-8 text-center text-sm text-slate-500">
                  Aucun élève ne correspond à cette recherche.
                </li>
              ) : null}
              {filtered.length > 200 ? (
                <li className="px-4 py-3 text-center text-xs text-slate-400">
                  Affichage limité à 200 résultats — affinez la recherche.
                </li>
              ) : null}
            </ul>
          )}
        </div>
      ) : null}

      {tab === "preinscriptions" && canManagePreinscriptions ? (
        <>
          <div className="mb-4 flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => setPreSiteFilter("")}
              className={`rounded-lg px-3 py-1.5 text-xs font-bold border ${
                !preSiteFilter ? "bg-slate-900 text-white" : "bg-white"
              }`}
            >
              Tous les établissements
            </button>
            {preSites.map((s) => (
              <button
                key={s}
                type="button"
                onClick={() => setPreSiteFilter(s)}
                className={`rounded-lg px-3 py-1.5 text-xs font-bold border ${
                  preSiteFilter === s ? "bg-slate-900 text-white" : "bg-white"
                }`}
              >
                {siteLabelById[s] || s}
              </button>
            ))}
          </div>
          <ul className="space-y-2">
            {preFiltered.map((p) => (
              <li
                key={p.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200 bg-white px-4 py-3"
              >
                <div>
                  <p className="font-semibold">
                    {p.prenom} {p.nom}
                  </p>
                  <p className="text-xs text-slate-500">
                    {p.siteId ? siteLabelById[p.siteId] || p.siteId : "Établissement ?"} ·{" "}
                    {p.niveauVise || "niveau ?"}
                  </p>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => void decide(p.id, "accept")}
                    className="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-bold text-white"
                  >
                    Accepter
                  </button>
                  <button
                    type="button"
                    onClick={() => void decide(p.id, "reject")}
                    className="rounded-lg bg-slate-200 px-3 py-1.5 text-xs font-bold text-slate-700"
                  >
                    Refuser
                  </button>
                </div>
              </li>
            ))}
            {preFiltered.length === 0 ? (
              <p className="text-sm text-slate-500">Aucune préinscription en attente.</p>
            ) : null}
          </ul>
        </>
      ) : null}

      {tab === "acces" && canViewFullHub && canOpenDetail ? (
        <ul className="space-y-2">
          {accessReqs.length === 0 ? (
            <p className="rounded-3xl border border-slate-200 bg-white p-6 text-sm text-slate-500">
              Aucune demande d’accès en attente.
            </p>
          ) : (
            accessReqs.map((r) => (
              <li
                key={r.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200 bg-white px-4 py-3"
              >
                <div>
                  <p className="font-semibold text-slate-900">
                    {r.elevePrenom} {r.eleveNom}
                    {r.eleveClasse ? ` · ${r.eleveClasse}` : ""}
                  </p>
                  <p className="text-sm text-slate-700">{r.docTitle}</p>
                  <p className="text-xs text-slate-500">
                    {r.requesterName || r.requesterEmail
                      ? `Demandeur : ${r.requesterName || r.requesterEmail} · `
                      : ""}
                    {r.docTiroir || "tiroir"} · {documentAccessDurationLabel(r.durationDays)}
                    {r.note ? ` · ${r.note}` : ""}
                  </p>
                </div>
                <div className="flex flex-wrap gap-2 items-center">
                  {r.eleveId ? (
                    <Link
                      href={`/eleves/dossier/${encodeURIComponent(r.eleveId)}`}
                      className="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-bold text-slate-700"
                    >
                      Fiche
                    </Link>
                  ) : null}
                  {canDecideAccess ? (
                    <>
                      <select
                        id={`list-decide-duration-${r.id}`}
                        defaultValue={r.durationDays}
                        className="rounded-lg border border-slate-200 px-2 py-1.5 text-xs"
                        aria-label="Durée d’accès"
                      >
                        {DOCUMENT_ACCESS_DURATION_OPTIONS.map((o) => (
                          <option key={o.days} value={o.days}>
                            {o.label}
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => {
                          const sel = document.getElementById(
                            `list-decide-duration-${r.id}`,
                          ) as HTMLSelectElement | null;
                          void decideAccess(
                            r.id,
                            "approved",
                            sel ? Number(sel.value) : r.durationDays,
                          );
                        }}
                        className="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
                      >
                        Approuver
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void decideAccess(r.id, "rejected")}
                        className="rounded-lg bg-slate-200 px-3 py-1.5 text-xs font-bold text-slate-700 disabled:opacity-50"
                      >
                        Refuser
                      </button>
                    </>
                  ) : null}
                </div>
              </li>
            ))
          )}
        </ul>
      ) : null}
    </ModulePageShell>
  );
}

-- 7761 — Socle 51, lot PBA4 : attestation descriptive de CPGE (PBA-142). Le contenu est FIGÉ à la délivrance (un nouveau
-- téléchargement rend le même document) ; une nouvelle délivrance crée une version. Ajout seul. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cpge_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    version INTEGER NOT NULL CHECK (version >= 1),
    eleve_libelle TEXT NOT NULL,
    annee_libelle TEXT NOT NULL,
    unite_libelle TEXT NOT NULL,
    universite_libelle TEXT,
    matieres TEXT NOT NULL DEFAULT '',
    credits SMALLINT CHECK (credits BETWEEN 0 AND 60),
    credits_instance TEXT,
    delivree_le DATE NOT NULL,
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_attestation_version_uq UNIQUE (etablissement_id, eleve_id, annee_id, version)
);
DROP TRIGGER IF EXISTS ent_cpge_attestation_ajout_seul ON public.ent_cpge_attestation;
CREATE TRIGGER ent_cpge_attestation_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_attestation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cpge_attestation']);

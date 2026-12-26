-- 2449 — Socle 22, lot C5 : attestations (ASSN, ASSR 1 et 2, AER, PSC, Pix, types de l'établissement), `22_COMPETENCES.md`
-- §11, §13.4 (CC-37 à CC-41), §17.5 (CMP-180 à CMP-189), R-C15. Une attestation est un FAIT daté (statut, date, auteur), pas
-- un niveau de maîtrise : elle ne se déduit jamais d'un positionnement. Additive et rejouable ; RLS posée.
--
-- - `cmp_attestation_type` : types de l'établissement. Les types nationaux (`ref_cmp_attestation_type`) y sont repris à la
--   demande (`ref_type_id`) ; un type propre à l'établissement (D-022) n'a pas de `ref_type_id`.
-- - `cmp_attestation` : au plus une attestation active par élève et par type ; une correction ou un renouvellement la
--   modifie (version + 1), jamais une seconde ligne. Aucune suppression. « Dispensé » ne porte aucun motif (CC-39, socle 34).
-- - `cmp_attestation_historique` : une ligne par état successif, en ajout seul (CC-40 : consultation de l'ancien état).

CREATE TABLE IF NOT EXISTS public.cmp_attestation_type (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ref_type_id UUID REFERENCES public.ref_cmp_attestation_type (id) ON DELETE RESTRICT,
    code TEXT NOT NULL CHECK (code ~ '^[A-Za-z0-9._-]{1,40}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160 AND libelle !~ '[\r\n]'),
    duree_validite_mois SMALLINT CHECK (duree_validite_mois IS NULL OR duree_validite_mois BETWEEN 1 AND 240),
    archive_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_attestation_type_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_attestation_type_code_uq UNIQUE (etablissement_id, code)
);

CREATE TABLE IF NOT EXISTS public.cmp_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    type_id UUID NOT NULL,
    statut TEXT NOT NULL CHECK (statut IN ('obtenue', 'non_obtenue', 'dispense', 'annulee')),
    obtenue_le DATE,
    valable_au DATE,
    origine TEXT NOT NULL CHECK (origine IN ('saisie', 'import', 'ecole', 'reprise')),
    reference_externe TEXT CHECK (reference_externe IS NULL OR (char_length(reference_externe) BETWEEN 1 AND 80 AND reference_externe !~ '[\r\n]')),
    -- Socle 7 : document émis et pièce jointe, posés au lot d'émission ; aucune clé étrangère tant que ces tables n'existent pas.
    document_id UUID,
    piece_objet_id UUID,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_attestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_attestation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_attestation_type_fk FOREIGN KEY (etablissement_id, type_id)
        REFERENCES public.cmp_attestation_type (etablissement_id, id) ON DELETE RESTRICT,
    -- Une attestation obtenue porte sa date ; les autres statuts n'en portent pas (un fait, pas un jugement daté).
    CONSTRAINT cmp_attestation_date_ck CHECK (
        (statut = 'obtenue' AND obtenue_le IS NOT NULL)
        OR (statut IN ('non_obtenue', 'dispense') AND obtenue_le IS NULL AND valable_au IS NULL)
        OR statut = 'annulee'
    ),
    CONSTRAINT cmp_attestation_validite_ck CHECK (valable_au IS NULL OR obtenue_le IS NULL OR valable_au >= obtenue_le)
);
-- Au plus une attestation active (hors annulée) par élève et par type.
CREATE UNIQUE INDEX IF NOT EXISTS cmp_attestation_active_uq
    ON public.cmp_attestation (etablissement_id, eleve_id, type_id) WHERE statut <> 'annulee';
CREATE INDEX IF NOT EXISTS cmp_attestation_eleve_idx ON public.cmp_attestation (etablissement_id, eleve_id);
CREATE INDEX IF NOT EXISTS cmp_attestation_validite_idx
    ON public.cmp_attestation (etablissement_id, valable_au) WHERE statut = 'obtenue' AND valable_au IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.cmp_attestation_historique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    attestation_id UUID NOT NULL,
    version INTEGER NOT NULL,
    geste TEXT NOT NULL CHECK (geste IN ('saisie', 'correction', 'renouvellement', 'annulation')),
    statut TEXT NOT NULL,
    obtenue_le DATE,
    valable_au DATE,
    origine TEXT NOT NULL,
    reference_externe TEXT,
    motif TEXT CHECK (motif IS NULL OR (char_length(btrim(motif)) BETWEEN 1 AND 300 AND motif !~ '[\r\n]')),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_attestation_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_attestation_historique_version_uq UNIQUE (etablissement_id, attestation_id, version),
    CONSTRAINT cmp_attestation_historique_fk FOREIGN KEY (etablissement_id, attestation_id)
        REFERENCES public.cmp_attestation (etablissement_id, id) ON DELETE RESTRICT,
    -- Une correction, un renouvellement et une annulation s'expliquent (CC-40) ; la saisie initiale non.
    CONSTRAINT cmp_attestation_historique_motif_ck CHECK (geste = 'saisie' OR motif IS NOT NULL)
);

DROP TRIGGER IF EXISTS cmp_attestation_historique_garde ON public.cmp_attestation_historique;
CREATE TRIGGER cmp_attestation_historique_garde BEFORE UPDATE OR DELETE ON public.cmp_attestation_historique
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

-- Un type ne s'efface pas (l'archive le retire des propositions, les attestations déjà saisies restent lisibles) ; son code
-- et son rattachement national ne changent pas.
CREATE OR REPLACE FUNCTION public.cmp_attestation_type_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_attestation_type : un type d''attestation ne s''efface pas (archivez-le)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.code IS DISTINCT FROM OLD.code OR NEW.ref_type_id IS DISTINCT FROM OLD.ref_type_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_attestation_type : le code et l''origine d''un type ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.archive_le IS NOT NULL AND NEW.archive_le IS NULL THEN
        RAISE EXCEPTION 'cmp_attestation_type : un type archivé ne se rouvre pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_attestation_type_garde ON public.cmp_attestation_type;
CREATE TRIGGER cmp_attestation_type_garde BEFORE UPDATE OR DELETE ON public.cmp_attestation_type
    FOR EACH ROW EXECUTE FUNCTION public.cmp_attestation_type_garde();

-- Une attestation ne s'efface jamais ; l'élève, le type, la date de création ne changent pas ; une attestation annulée est
-- définitive (une nouvelle saisie crée une nouvelle ligne) ; chaque modification monte la version d'un cran.
CREATE OR REPLACE FUNCTION public.cmp_attestation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_attestation : une attestation ne s''efface pas (annulez-la avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.type_id IS DISTINCT FROM OLD.type_id
       OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_attestation : l''élève et le type d''une attestation ne changent pas (annulez et saisissez à nouveau)' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut = 'annulee' THEN
        RAISE EXCEPTION 'cmp_attestation : une attestation annulée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'cmp_attestation : la version monte d''un cran à chaque modification' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_attestation_garde ON public.cmp_attestation;
CREATE TRIGGER cmp_attestation_garde BEFORE UPDATE OR DELETE ON public.cmp_attestation
    FOR EACH ROW EXECUTE FUNCTION public.cmp_attestation_garde();

SELECT ent_rls_poser(ARRAY['cmp_attestation_type', 'cmp_attestation', 'cmp_attestation_historique']);

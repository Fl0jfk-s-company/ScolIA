-- 4001 — Socle 4, lot A3a : résidence de l'élève et exceptions de résidence (`04_ADMINISTRATIF.md` §8.7, R-A2, R-A4, ADM-26, ADM-78).
-- Le rythme d'une alternance est stocké en colonnes typées (D-036 : pas de JSON). Le « foyer du jour » est un calcul pur
-- (`domain_eleve::residence::foyer_du_jour`) ; la base garantit seulement les périodes (une seule résidence principale à une date)
-- et la cohérence des champs ; « soit une principale, soit des alternées » est contrôlé par le service, en transaction verrouillée.
CREATE TABLE IF NOT EXISTS public.ent_eleve_residence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('principale', 'alternee', 'secondaire', 'temporaire', 'internat_tiers', 'accueil')),
    -- Rythme (mode `alternee` seulement) : semaines (cycle de 2 à 8 semaines) ou jours (cycle de 2 à 56 jours) ou libre.
    rythme_type TEXT CHECK (rythme_type IS NULL OR rythme_type IN ('semaines', 'jours', 'libre')),
    rythme_cycle SMALLINT CHECK (rythme_cycle IS NULL OR rythme_cycle BETWEEN 2 AND 56),
    rythme_rang SMALLINT CHECK (rythme_rang IS NULL OR rythme_rang BETWEEN 0 AND 7),
    rythme_ref DATE,
    rythme_bascule TEXT CHECK (rythme_bascule IS NULL OR rythme_bascule IN ('lundi', 'vendredi_soir')),
    rythme_jours SMALLINT[],
    motif_temporaire TEXT CHECK (motif_temporaire IS NULL OR motif_temporaire IN ('hospitalisation_parent', 'hebergement_provisoire', 'autre')),
    du DATE NOT NULL,
    au DATE,
    fondement TEXT NOT NULL CHECK (fondement IN ('declaration', 'decision', 'accord_parents', 'import')),
    cree_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_eleve_residence_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_eleve_residence_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_eleve_residence_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE RESTRICT,
    -- Le rythme n'existe que pour l'alternance, et il est complet.
    CONSTRAINT ent_eleve_residence_rythme_chk CHECK (
        (mode = 'alternee') = (rythme_type IS NOT NULL)
        AND (rythme_type IS DISTINCT FROM 'semaines' OR (rythme_cycle IS NOT NULL AND rythme_rang IS NOT NULL AND rythme_cycle BETWEEN 2 AND 8 AND rythme_rang < rythme_cycle
              AND rythme_ref IS NOT NULL AND rythme_bascule IS NOT NULL AND rythme_jours IS NULL))
        AND (rythme_type IS DISTINCT FROM 'jours' OR (rythme_cycle IS NOT NULL AND rythme_ref IS NOT NULL
              AND rythme_jours IS NOT NULL AND cardinality(rythme_jours) BETWEEN 1 AND 56 AND rythme_rang IS NULL AND rythme_bascule IS NULL))
        AND (rythme_type IS DISTINCT FROM 'libre' OR (rythme_cycle IS NULL AND rythme_rang IS NULL AND rythme_ref IS NULL
              AND rythme_bascule IS NULL AND rythme_jours IS NULL))
    ),
    -- R-A4 : une résidence temporaire a une date de fin et un motif codé.
    CONSTRAINT ent_eleve_residence_temporaire_chk CHECK ((mode = 'temporaire') = (motif_temporaire IS NOT NULL)
        AND (mode <> 'temporaire' OR au IS NOT NULL)),
    CONSTRAINT ent_eleve_residence_etab_id_uq UNIQUE (etablissement_id, id)
);
-- Une seule résidence principale à une date pour un élève.
ALTER TABLE public.ent_eleve_residence DROP CONSTRAINT IF EXISTS ent_eleve_residence_principale_excl;
ALTER TABLE public.ent_eleve_residence ADD CONSTRAINT ent_eleve_residence_principale_excl EXCLUDE USING gist (
    etablissement_id WITH =, eleve_id WITH =, daterange(du, au, '[]') WITH &&) WHERE (mode = 'principale');
CREATE INDEX IF NOT EXISTS ent_eleve_residence_eleve_idx ON public.ent_eleve_residence (etablissement_id, eleve_id, du);
CREATE INDEX IF NOT EXISTS ent_eleve_residence_foyer_idx ON public.ent_eleve_residence (etablissement_id, foyer_id) WHERE au IS NULL;

-- R-A2 : exception de résidence (échange ponctuel de garde) ; le foyer du jour lit d'abord les exceptions actives.
CREATE TABLE IF NOT EXISTS public.ent_eleve_residence_exception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    declare_par_personne_id UUID,
    declare_par_user_id UUID,
    statut TEXT NOT NULL DEFAULT 'active' CHECK (statut IN ('active', 'contestee', 'annulee')),
    contestee_par_personne_id UUID,
    contestee_le TIMESTAMPTZ,
    annulee_le TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_eleve_residence_exception_periode_chk CHECK (au >= du AND au - du <= 90),
    CONSTRAINT ent_eleve_residence_exception_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_eleve_residence_exception_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_eleve_residence_exception_declarante_fk FOREIGN KEY (etablissement_id, declare_par_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_eleve_residence_exception_contest_chk CHECK ((statut = 'contestee') = (contestee_le IS NOT NULL))
);
-- Pas deux exceptions non annulées qui se chevauchent pour un même élève.
ALTER TABLE public.ent_eleve_residence_exception DROP CONSTRAINT IF EXISTS ent_eleve_residence_exception_excl;
ALTER TABLE public.ent_eleve_residence_exception ADD CONSTRAINT ent_eleve_residence_exception_excl EXCLUDE USING gist (
    etablissement_id WITH =, eleve_id WITH =, daterange(du, au, '[]') WITH &&) WHERE (statut <> 'annulee');

SELECT ent_rls_poser(ARRAY['ent_eleve_residence', 'ent_eleve_residence_exception']);

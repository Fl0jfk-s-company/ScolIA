-- Socle 41 (internat), lot I9a « Argent : nuits du mois » — migration 2833.
-- Réf. : docs/socles/41_INTERNAT.md §16, §19 (INT-233), §20 (R-IT35), §24 ; D-034 (mode suivi).
--
-- Contenu :
--   1. `ent_internat_nuit_mois` : quantités d'un interne pour un mois (nuits dues, servies, exceptionnelles), en AJOUT
--      SEUL et versionnées : un recalcul qui change une valeur ajoute la version suivante, l'historique reste ;
--   2. `ent_internat_nuit_non_servie` : nuits non servies d'une version, par cause CODÉE (jamais le motif : R-IT35).
--
-- Des quantités, jamais un montant (règle du socle 24, §11). Aucune donnée de santé ni motif d'exclusion : les causes
-- sont regroupées (la décision de l'établissement, l'exclusion et la santé tombent dans `decision_etablissement`).
-- Aucune colonne JSON (D-036). Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_internat_nuit_mois (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    -- Premier jour du mois couvert.
    mois DATE NOT NULL CHECK (extract(day FROM mois) = 1),
    version INTEGER NOT NULL CHECK (version >= 1),
    dues SMALLINT NOT NULL CHECK (dues BETWEEN 0 AND 31),
    servies SMALLINT NOT NULL CHECK (servies BETWEEN 0 AND 31),
    exceptionnelles SMALLINT NOT NULL CHECK (exceptionnelles BETWEEN 0 AND 31),
    -- Dernière nuit prise en compte (le mois en cours se calcule jusqu'à la veille).
    jusqu_a DATE NOT NULL,
    calcule_le TIMESTAMPTZ NOT NULL,
    calcule_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_nuit_mois_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_nuit_mois_version_uq UNIQUE (etablissement_id, eleve_id, mois, version),
    CONSTRAINT ent_internat_nuit_mois_eleve_cfk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_internat_nuit_mois_servies_chk CHECK (servies <= dues + exceptionnelles)
);
CREATE INDEX IF NOT EXISTS ent_internat_nuit_mois_mois_idx
    ON public.ent_internat_nuit_mois (etablissement_id, mois, eleve_id, version DESC);

CREATE TABLE IF NOT EXISTS public.ent_internat_nuit_non_servie (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nuit_mois_id UUID NOT NULL,
    cause TEXT NOT NULL CHECK (cause IN (
        'fermeture', 'stage', 'sejour_scolaire', 'absence_famille', 'decision_etablissement', 'autre')),
    nombre SMALLINT NOT NULL CHECK (nombre BETWEEN 1 AND 31),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, nuit_mois_id, cause),
    CONSTRAINT ent_internat_nuit_non_servie_mois_cfk FOREIGN KEY (etablissement_id, nuit_mois_id)
        REFERENCES public.ent_internat_nuit_mois (etablissement_id, id)
);

-- Ajout seul : ni modification ni suppression (l'historique des versions transmises au 24 reste).
DROP TRIGGER IF EXISTS ent_internat_nuit_mois_ajout_seul ON public.ent_internat_nuit_mois;
CREATE TRIGGER ent_internat_nuit_mois_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_internat_nuit_mois
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_i2_ajout_seul();
DROP TRIGGER IF EXISTS ent_internat_nuit_non_servie_ajout_seul ON public.ent_internat_nuit_non_servie;
CREATE TRIGGER ent_internat_nuit_non_servie_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_internat_nuit_non_servie
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_i2_ajout_seul();

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_internat_nuit_mois', 'ent_internat_nuit_non_servie']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT '
                       'EXECUTE FUNCTION public.ent_internat_sans_truncate()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_internat_nuit_mois', 'ent_internat_nuit_non_servie']);

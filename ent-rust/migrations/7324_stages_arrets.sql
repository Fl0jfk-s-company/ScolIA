-- 7324 — Socle 39, lot ST3 : suspension, interruption et rupture d'un stage (STG-262 à STG-264, `39_STAGES.md` §13.4).
-- L'appel se lit dans ces dates : un jour couvert par un arrêt n'est plus un jour « en stage ».
-- `au` est le dernier jour couvert (NULL : arrêt en cours, ou rupture). Motifs codés, jamais de donnée de santé.

CREATE TABLE IF NOT EXISTS public.ent_stage_arret (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('suspension', 'interruption', 'rupture')),
    du DATE NOT NULL,
    au DATE,
    motif_code TEXT NOT NULL CHECK (motif_code ~ '^[a-z][a-z_]{1,39}$'),
    etat_avant TEXT NOT NULL,
    decide_par UUID NOT NULL,
    repris_par UUID,
    repris_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_arret_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_arret_dates_chk CHECK (au IS NULL OR au >= du - 1),
    CONSTRAINT ent_stage_arret_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_arret_stage_idx ON public.ent_stage_arret (etablissement_id, stage_id, du);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_arret_ouvert_uq
    ON public.ent_stage_arret (etablissement_id, stage_id) WHERE au IS NULL AND type <> 'rupture';
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_arret_rupture_uq
    ON public.ent_stage_arret (etablissement_id, stage_id) WHERE type = 'rupture';

-- Après une rupture, l'élève doit pouvoir retrouver un stage sur les jours qui restaient (rattrapage).
ALTER TABLE public.ent_stage DROP CONSTRAINT IF EXISTS ent_stage_chevauchement_excl;
ALTER TABLE public.ent_stage ADD CONSTRAINT ent_stage_chevauchement_excl
    EXCLUDE USING gist (etablissement_id WITH =, eleve_id WITH =, daterange(du, au, '[]') WITH &&)
    WHERE (etat NOT IN ('recherche', 'annule', 'rompu') AND du IS NOT NULL);

SELECT ent_rls_poser(ARRAY['ent_stage_arret']);

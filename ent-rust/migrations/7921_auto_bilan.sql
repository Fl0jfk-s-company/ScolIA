-- Socle 31, lot AU10 : bilans des règles au-delà de 30 jours. Les comptes par mois survivent à la purge du journal nominatif
-- (400 jours) ; le destinataire d'une tâche peut la dire inutile ou demander la révision de la règle, avec un motif codé.

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_bilan (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    regle_id UUID NOT NULL,
    mois DATE NOT NULL CHECK (extract(day FROM mois) = 1),
    effets INTEGER NOT NULL DEFAULT 0,
    faites INTEGER NOT NULL DEFAULT 0,
    non_pertinentes INTEGER NOT NULL DEFAULT 0,
    revisions INTEGER NOT NULL DEFAULT 0,
    calcule_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, regle_id, mois),
    CONSTRAINT ent_auto_regle_bilan_regle_fk FOREIGN KEY (etablissement_id, regle_id)
        REFERENCES public.ent_auto_regle (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_retour (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    execution_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('non_pertinente', 'revision')),
    motif TEXT NOT NULL CHECK (motif IN ('deja_traite', 'donnee_fausse', 'pas_concerne', 'trop_frequent', 'autre')),
    par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_retour_uq UNIQUE (etablissement_id, execution_id, par, nature),
    CONSTRAINT ent_auto_regle_retour_exec_fk FOREIGN KEY (etablissement_id, execution_id)
        REFERENCES public.ent_auto_regle_execution (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_auto_regle_bilan', 'ent_auto_regle_retour']);

-- Le journal reste en ajout seul ; seule la purge à échéance peut effacer (réglage posé par la transaction de purge).
CREATE OR REPLACE FUNCTION public.ent_auto_regle_execution_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.auto_journal_purge', true) = 'on' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'journal des règles : une exécution enregistrée ne se modifie pas' USING ERRCODE = '23514';
END;
$$;

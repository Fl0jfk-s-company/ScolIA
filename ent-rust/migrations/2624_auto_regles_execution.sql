-- Socle 31, lot AU3a : journal d'exécution des règles (ajout seul). Aucun texte libre ni nom : résultat codé, faits lus
-- (code et valeur), effets produits (type et identifiant). L'idempotence « une fois par cible et par période » est une
-- contrainte d'unicité : un rejeu ne produit rien de plus.

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_execution (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    cible_id UUID NOT NULL,
    periode_cle TEXT NOT NULL CHECK (length(periode_cle) BETWEEN 4 AND 12),
    declencheur_code TEXT NOT NULL CHECK (declencheur_code ~ '^[a-z][a-z0-9_.]{2,63}$'),
    resultat TEXT NOT NULL CHECK (resultat IN ('conditions_non_remplies', 'hors_population', 'hors_fenetre', 'deja_fait_periode', 'plafond', 'gel', 'effets_produits', 'effet_saute', 'observation', 'erreur')),
    pourquoi TEXT NOT NULL CHECK (length(pourquoi) <= 600),
    correlation_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_execution_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_auto_regle_execution_version_fk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES public.ent_auto_regle_version (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_auto_regle_execution_idem_uq
    ON public.ent_auto_regle_execution (etablissement_id, version_id, cible_id, periode_cle) WHERE resultat = 'effets_produits';
CREATE INDEX IF NOT EXISTS ent_auto_regle_execution_jour_idx
    ON public.ent_auto_regle_execution (etablissement_id, version_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_execution_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    execution_id UUID NOT NULL,
    fait_code TEXT NOT NULL CHECK (fait_code ~ '^[a-z][a-z0-9_.]{2,63}$'),
    fenetre_jours SMALLINT,
    valeur TEXT NOT NULL CHECK (length(valeur) <= 40),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_execution_fait_fk FOREIGN KEY (etablissement_id, execution_id)
        REFERENCES public.ent_auto_regle_execution (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_execution_effet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    execution_id UUID NOT NULL,
    effet_code TEXT NOT NULL CHECK (effet_code IN ('tache.creer', 'information.interne', 'brouillon.preparer', 'suivi.ajouter', 'rappel.planifier')),
    objet_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_execution_effet_fk FOREIGN KEY (etablissement_id, execution_id)
        REFERENCES public.ent_auto_regle_execution (etablissement_id, id)
);

-- Ajout seul : ni modification ni suppression d'une exécution enregistrée.
CREATE OR REPLACE FUNCTION public.ent_auto_regle_execution_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal des règles : une exécution enregistrée ne se modifie pas' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_auto_regle_execution_fige_trg ON public.ent_auto_regle_execution;
CREATE TRIGGER ent_auto_regle_execution_fige_trg BEFORE UPDATE OR DELETE ON public.ent_auto_regle_execution
    FOR EACH ROW EXECUTE FUNCTION public.ent_auto_regle_execution_fige();

SELECT public.ent_rls_poser(ARRAY['ent_auto_regle_execution', 'ent_auto_regle_execution_fait', 'ent_auto_regle_execution_effet']);

-- 7930 — Contrôle d'honorabilité des adultes au contact des élèves (loi relative à la protection des enfants, adoptée
-- le 17 décembre 2026 : avant la prise de fonctions puis au moins une fois par an ; décrets attendus, application au plus
-- tard au 1er septembre 2028). Couvre personnels, bénévoles, intervenants et accompagnateurs.
-- SEULS le statut, l'origine, la date et l'échéance sont enregistrés : jamais le contenu d'un casier, ni pièce, ni
-- commentaire. Vérifications en ajout seul (la dernière saisie fait foi). Lectures journalisées. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_hono_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    validite_mois SMALLINT NOT NULL DEFAULT 12 CHECK (validite_mois BETWEEN 1 AND 12),
    preavis_jours SMALLINT NOT NULL DEFAULT 45 CHECK (preavis_jours BETWEEN 0 AND 180),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par UUID
);

-- Adultes SANS compte (bénévole, parent accompagnateur, intervenant) : le strict nécessaire pour les nommer.
CREATE TABLE IF NOT EXISTS public.ent_hono_personne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 120),
    prenom TEXT NOT NULL CHECK (char_length(btrim(prenom)) BETWEEN 1 AND 120),
    categorie TEXT NOT NULL CHECK (categorie IN ('salarie', 'benevole', 'intervenant', 'accompagnateur', 'stagiaire')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_hono_personne_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_hono_verification (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID REFERENCES public.ent_user (id),
    personne_id UUID,
    statut TEXT NOT NULL CHECK (statut IN ('valide', 'non_valide')),
    origine TEXT NOT NULL CHECK (origine IN ('attestation', 'rectorat')),
    verifie_le DATE NOT NULL,
    echeance DATE NOT NULL,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_hono_verification_cible_chk CHECK ((user_id IS NULL) <> (personne_id IS NULL)),
    CONSTRAINT ent_hono_verification_periode_chk CHECK (echeance > verifie_le),
    CONSTRAINT ent_hono_verification_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_hono_personne (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_hono_verification_user_idx
    ON public.ent_hono_verification (etablissement_id, user_id, saisi_le DESC);
CREATE INDEX IF NOT EXISTS ent_hono_verification_personne_idx
    ON public.ent_hono_verification (etablissement_id, personne_id, saisi_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_hono_lecture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lu_par UUID NOT NULL,
    lu_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION public.ent_hono_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'contrôle d''honorabilité : écriture en ajout seul' USING ERRCODE = '23514';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_hono_verification', 'ent_hono_lecture']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW '
                       'EXECUTE FUNCTION public.ent_hono_ajout_seul()', t || '_ajout_seul', t);
    END LOOP;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_hono_reglage', 'ent_hono_personne', 'ent_hono_verification', 'ent_hono_lecture']);

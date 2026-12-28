-- Socle 14 (accueil, sorties et sûreté), lot AC6 « main courante de l'accueil » — migration 7830.
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md §3 bis (R-AC17 à R-AC22) ; note : docs/socles/migrations/7830.md.
--
-- `ent_accueil_mc_entree` : journal chronologique des faits à l'accueil. Ajout seul : une correction ou une suite de la
-- direction / du CPE est une NOUVELLE ligne qui désigne le fait. Seul changement permis : l'effacement du texte à la fin
-- de la durée de conservation. Les personnes sont désignées par leur rôle (codes), jamais par une donnée de santé.
-- `ent_accueil_mc_reglage` : réglages de l'établissement (ajout seul, la dernière ligne l'emporte). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_accueil_mc_entree (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL,
    -- Le fait corrigé ou suivi (NULL pour un fait).
    reference_id UUID,
    -- NULL pour une suite (qui n'a que son texte).
    categorie TEXT,
    survenu_le TIMESTAMPTZ NOT NULL,
    -- NULL seulement après la fin de conservation.
    texte TEXT,
    personnes TEXT[] NOT NULL DEFAULT '{}',
    transmis_a TEXT,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    anonymise_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_accueil_mc_entree_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_accueil_mc_entree_ref_fk FOREIGN KEY (etablissement_id, reference_id)
        REFERENCES public.ent_accueil_mc_entree (etablissement_id, id),
    CONSTRAINT ent_accueil_mc_entree_nature_chk CHECK (nature IN ('fait', 'correction', 'suite')),
    CONSTRAINT ent_accueil_mc_entree_ref_chk CHECK ((nature = 'fait') = (reference_id IS NULL)),
    CONSTRAINT ent_accueil_mc_entree_categorie_chk CHECK (
        (nature = 'suite' AND categorie IS NULL)
        OR (nature <> 'suite' AND categorie IS NOT NULL AND categorie IN (
            'incident', 'incivilite', 'intrusion', 'objet', 'technique', 'securite', 'famille', 'secours',
            'mouvement_eleve', 'autre'))),
    CONSTRAINT ent_accueil_mc_entree_personnes_chk CHECK (
        personnes <@ ARRAY['eleve', 'parent', 'personnel', 'visiteur', 'prestataire', 'secours', 'police', 'inconnu']::text[]),
    CONSTRAINT ent_accueil_mc_entree_transmis_chk CHECK (transmis_a IS NULL OR transmis_a IN ('direction', 'cpe')),
    CONSTRAINT ent_accueil_mc_entree_texte_chk CHECK (
        (anonymise_le IS NULL AND texte IS NOT NULL AND char_length(btrim(texte)) BETWEEN 1 AND 500)
        OR (anonymise_le IS NOT NULL AND texte IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_accueil_mc_entree_date_idx
    ON public.ent_accueil_mc_entree (etablissement_id, survenu_le DESC) WHERE nature = 'fait';
CREATE INDEX IF NOT EXISTS ent_accueil_mc_entree_ref_idx
    ON public.ent_accueil_mc_entree (etablissement_id, reference_id, saisi_le) WHERE reference_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_accueil_mc_reglage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conservation_mois SMALLINT NOT NULL CHECK (conservation_mois BETWEEN 1 AND 60),
    retro_heures SMALLINT NOT NULL CHECK (retro_heures BETWEEN 1 AND 168),
    categories_masquees TEXT[] NOT NULL DEFAULT '{}',
    par UUID NOT NULL REFERENCES public.ent_user (id),
    a TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS ent_accueil_mc_reglage_idx
    ON public.ent_accueil_mc_reglage (etablissement_id, cree_le DESC);

CREATE OR REPLACE FUNCTION public.ent_accueil_mc_entree_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_accueil_mc_entree : une entrée ne se supprime pas (ajout seul)' USING ERRCODE = '42501';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.nature, NEW.reference_id, NEW.categorie, NEW.survenu_le, NEW.personnes,
        NEW.transmis_a, NEW.saisi_par, NEW.saisi_le, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.nature, OLD.reference_id, OLD.categorie, OLD.survenu_le, OLD.personnes,
        OLD.transmis_a, OLD.saisi_par, OLD.saisi_le, OLD.cree_le)
       OR OLD.anonymise_le IS NOT NULL OR NEW.anonymise_le IS NULL OR NEW.texte IS NOT NULL THEN
        RAISE EXCEPTION 'ent_accueil_mc_entree : seul l''effacement en fin de conservation est permis'
            USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_accueil_mc_entree_garde ON public.ent_accueil_mc_entree;
CREATE TRIGGER ent_accueil_mc_entree_garde BEFORE UPDATE OR DELETE ON public.ent_accueil_mc_entree
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_mc_entree_garde();

DROP TRIGGER IF EXISTS ent_accueil_mc_reglage_ajout_seul ON public.ent_accueil_mc_reglage;
CREATE TRIGGER ent_accueil_mc_reglage_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_mc_reglage
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_accueil_mc_entree', 'ent_accueil_mc_reglage']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT '
                       'EXECUTE FUNCTION public.ent_accueil_ajout_seul()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

-- Le journal des lectures du registre couvre aussi l'historique de la main courante.
ALTER TABLE public.ent_accueil_lecture DROP CONSTRAINT IF EXISTS ent_accueil_lecture_objet_check;
ALTER TABLE public.ent_accueil_lecture ADD CONSTRAINT ent_accueil_lecture_objet_check
    CHECK (objet IN ('presents', 'registre', 'main_courante'));

SELECT public.ent_rls_poser(ARRAY['ent_accueil_mc_entree', 'ent_accueil_mc_reglage']);

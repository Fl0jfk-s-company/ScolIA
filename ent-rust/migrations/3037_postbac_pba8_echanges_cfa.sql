-- 3037 — Socle 51, lot PBA8 : échanges CFA ↔ UFA (modèle M1) : déclaration de l'échange, exports figés de l'assiduité en centre,
-- imports de contrats et d'assiduité en PROPOSITION, écarts jamais écrasés (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §20.7 ;
-- PBA-198, 210 à 214 ; R-PBA6, R-PBA7, R-PBA39, CPB-44). Numéro 3037 arbitré par la fiche de code (3036 réservé à PBA13/PBA14).
-- Le format du fichier du partenaire est celui d'un adaptateur d'échange (socle 9) : ici on ne garde que des lignes structurées.
-- Aucune colonne JSON ni tableau ; additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_echange (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cfa_libelle TEXT NOT NULL CHECK (char_length(btrim(cfa_libelle)) BETWEEN 1 AND 200),
    adaptateur_code TEXT NOT NULL CHECK (char_length(btrim(adaptateur_code)) BETWEEN 1 AND 40),
    frequence TEXT NOT NULL CHECK (frequence IN ('mensuelle', 'semestrielle', 'a_la_demande')),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_echange_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_echange_champ (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    echange_id UUID NOT NULL,
    champ TEXT NOT NULL CHECK (champ IN ('jours_centre_attendus', 'jours_absents', 'heures_realisees', 'etat_contrat', 'dates_contrat')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (echange_id, champ),
    CONSTRAINT ent_apprentissage_echange_champ_fk FOREIGN KEY (etablissement_id, echange_id)
        REFERENCES public.ent_apprentissage_echange (etablissement_id, id) ON DELETE RESTRICT
);

-- Export figé : l'en-tête et ses lignes ne se modifient plus (un nouvel export s'ajoute).
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_export (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    echange_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('assiduite')),
    periode_du DATE NOT NULL,
    periode_au DATE NOT NULL,
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 0),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    arrete_par_user_id UUID NOT NULL,
    arrete_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_export_periode_chk CHECK (periode_au >= periode_du),
    CONSTRAINT ent_apprentissage_export_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_export_echange_fk FOREIGN KEY (etablissement_id, echange_id)
        REFERENCES public.ent_apprentissage_echange (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_export_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    export_id UUID NOT NULL,
    contrat_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    reference_source TEXT,
    jours_centre_attendus INTEGER NOT NULL CHECK (jours_centre_attendus >= 0),
    jours_absents INTEGER NOT NULL CHECK (jours_absents >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_export_ligne_coherence_chk CHECK (jours_absents <= jours_centre_attendus),
    CONSTRAINT ent_apprentissage_export_ligne_export_fk FOREIGN KEY (etablissement_id, export_id)
        REFERENCES public.ent_apprentissage_export (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_export_ligne_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_export_ligne_idx ON public.ent_apprentissage_export_ligne (etablissement_id, export_id);

-- Import : fichier reçu du CFA, lignes en proposition tant qu'une personne ne les a pas validées ou rejetées.
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_import (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    echange_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('contrats', 'assiduite')),
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    recu_par_user_id UUID NOT NULL,
    CONSTRAINT ent_apprentissage_import_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_import_echange_fk FOREIGN KEY (etablissement_id, echange_id)
        REFERENCES public.ent_apprentissage_echange (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_import_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    import_id UUID NOT NULL,
    reference TEXT NOT NULL CHECK (char_length(btrim(reference)) BETWEEN 1 AND 120),
    -- Contrats : SIRET, diplôme, dates. Assiduité : mois (premier jour) et jours d'absence déclarés par le CFA.
    siret TEXT CHECK (siret IS NULL OR siret ~ '^[0-9]{14}$'),
    diplome_code TEXT CHECK (diplome_code IS NULL OR char_length(diplome_code) <= 40),
    debut DATE,
    fin DATE,
    mois DATE,
    jours_absents_cfa INTEGER CHECK (jours_absents_cfa IS NULL OR jours_absents_cfa >= 0),
    statut TEXT NOT NULL DEFAULT 'proposee' CHECK (statut IN ('proposee', 'validee', 'rejetee')),
    contrat_id UUID,
    traite_par_user_id UUID,
    traite_le TIMESTAMPTZ,
    CONSTRAINT ent_apprentissage_import_ligne_traitee_chk CHECK ((statut = 'proposee') = (traite_le IS NULL)),
    CONSTRAINT ent_apprentissage_import_ligne_import_fk FOREIGN KEY (etablissement_id, import_id)
        REFERENCES public.ent_apprentissage_import (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_import_ligne_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_import_ligne_idx ON public.ent_apprentissage_import_ligne (etablissement_id, import_id);

CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_echange_fige() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est figé (% interdit) : un nouvel export s''ajoute', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_export_fige ON public.ent_apprentissage_export;
CREATE TRIGGER ent_apprentissage_export_fige BEFORE UPDATE OR DELETE ON public.ent_apprentissage_export
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_echange_fige();
DROP TRIGGER IF EXISTS ent_apprentissage_export_ligne_fige ON public.ent_apprentissage_export_ligne;
CREATE TRIGGER ent_apprentissage_export_ligne_fige BEFORE UPDATE OR DELETE ON public.ent_apprentissage_export_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_echange_fige();
DROP TRIGGER IF EXISTS ent_apprentissage_export_ligne_sans_truncate ON public.ent_apprentissage_export_ligne;
CREATE TRIGGER ent_apprentissage_export_ligne_sans_truncate BEFORE TRUNCATE ON public.ent_apprentissage_export_ligne
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_apprentissage_echange_fige();

-- Une ligne importée ne change que par son traitement, une seule fois ; le contenu reçu ne se réécrit jamais.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_import_ligne_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une ligne importée ne se supprime pas';
    END IF;
    IF NEW.reference IS DISTINCT FROM OLD.reference OR NEW.siret IS DISTINCT FROM OLD.siret OR NEW.diplome_code IS DISTINCT FROM OLD.diplome_code
       OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin OR NEW.mois IS DISTINCT FROM OLD.mois
       OR NEW.jours_absents_cfa IS DISTINCT FROM OLD.jours_absents_cfa OR NEW.import_id IS DISTINCT FROM OLD.import_id THEN
        RAISE EXCEPTION 'ligne importée : le contenu reçu ne se réécrit pas';
    END IF;
    IF OLD.statut <> 'proposee' THEN
        RAISE EXCEPTION 'ligne importée déjà traitée';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_import_ligne_garde ON public.ent_apprentissage_import_ligne;
CREATE TRIGGER ent_apprentissage_import_ligne_garde BEFORE UPDATE OR DELETE ON public.ent_apprentissage_import_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_import_ligne_garde();

SELECT ent_rls_poser(ARRAY['ent_apprentissage_echange', 'ent_apprentissage_echange_champ', 'ent_apprentissage_export',
                           'ent_apprentissage_export_ligne', 'ent_apprentissage_import', 'ent_apprentissage_import_ligne']);

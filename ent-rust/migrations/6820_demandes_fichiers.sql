-- 6820 — Fichiers joints à une demande ou à une réponse (socle N1, mise en service du module).
--
-- Même choix que les pièces d'absences de personnel (socle 15) : type contrôlé par signature binaire, octets dans
-- `ent-object` (objet immuable, empreinte), aucun nom de fichier conservé, lecture par lien pré-signé court après
-- contrôle du droit. `ent_dem_piece` (références au socle 7) reste inchangée. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_dem_fichier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    message_id UUID,
    visibilite TEXT NOT NULL CHECK (visibilite IN ('demandeur', 'interne')),
    cle_objet TEXT NOT NULL,
    mime TEXT NOT NULL,
    taille BIGINT NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL,
    depose_par_personne_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_dem_fichier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_dem_fichier_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_dem_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_dem_fichier_message_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES public.ent_dem_message (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_dem_fichier_demande_idx ON public.ent_dem_fichier (etablissement_id, demande_id);
SELECT public.ent_rls_poser(ARRAY['ent_dem_fichier']);

-- La purge de conservation efface aussi le texte des échanges (la ligne reste : NJ-89). Même garde qu'en 3044,
-- avec ce seul cas en plus.
CREATE OR REPLACE FUNCTION ent_dem_message_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_dem_message : suppression interdite (NJ-89) ; un message se masque, il ne se supprime pas'
            USING ERRCODE = '23001';
    END IF;
    -- Purge de conservation (6820) : sous le réglage de purge, le texte seul est remplacé par une mention neutre.
    IF ent_dem_purge_en_cours() AND NEW.texte = 'Message effacé.' AND NOT NEW.texte_scelle
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.demande_id = OLD.demande_id
       AND NEW.auteur_personne_id = OLD.auteur_personne_id AND NEW.visibilite = OLD.visibilite
       AND NEW.genre = OLD.genre AND NEW.consultation_id IS NOT DISTINCT FROM OLD.consultation_id
       AND NEW.corrige_message_id IS NOT DISTINCT FROM OLD.corrige_message_id
       AND NEW.masque_le IS NOT DISTINCT FROM OLD.masque_le AND NEW.cree_le = OLD.cree_le THEN
        RETURN NEW;
    END IF;
    -- Requalification en nature confidentielle : un texte écrit en clair est SCELLÉ, rien d'autre ne change.
    IF ent_dem_requalif_en_cours() AND NOT OLD.texte_scelle AND NEW.texte_scelle
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.demande_id = OLD.demande_id
       AND NEW.auteur_personne_id = OLD.auteur_personne_id AND NEW.visibilite = OLD.visibilite
       AND NEW.genre = OLD.genre AND NEW.consultation_id IS NOT DISTINCT FROM OLD.consultation_id
       AND NEW.corrige_message_id IS NOT DISTINCT FROM OLD.corrige_message_id
       AND NEW.masque_le IS NOT DISTINCT FROM OLD.masque_le AND NEW.cree_le = OLD.cree_le THEN
        RETURN NEW;
    END IF;
    -- La seule autre écriture admise sur un message existant : poser `masque_le`, une fois.
    IF OLD.masque_le IS NULL AND NEW.masque_le IS NOT NULL
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.demande_id = OLD.demande_id
       AND NEW.auteur_personne_id = OLD.auteur_personne_id AND NEW.visibilite = OLD.visibilite
       AND NEW.genre = OLD.genre AND NEW.consultation_id IS NOT DISTINCT FROM OLD.consultation_id
       AND NEW.texte = OLD.texte AND NEW.texte_scelle = OLD.texte_scelle
       AND NEW.corrige_message_id IS NOT DISTINCT FROM OLD.corrige_message_id AND NEW.cree_le = OLD.cree_le THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'ent_dem_message : un message envoyé ne se modifie pas (§12.1) ; écrire un message de correction'
        USING ERRCODE = '23001';
END
$$;

-- Registre santé et sécurité : les mesures prises, saisies à part de l'échange et lisibles par tout le personnel.
CREATE TABLE IF NOT EXISTS public.ent_dem_sst_fiche (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    mesures TEXT NOT NULL CHECK (length(mesures) BETWEEN 1 AND 2000),
    saisies_par_user_id UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, demande_id),
    CONSTRAINT ent_dem_sst_fiche_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_dem_demande (etablissement_id, id) ON DELETE RESTRICT
);

-- Réglage du registre : nom de l'agent affiché à tout le personnel, et durée de conservation d'une fiche close.
CREATE TABLE IF NOT EXISTS public.ent_dem_sst_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom_visible BOOLEAN NOT NULL DEFAULT false,
    conservation_mois INTEGER NOT NULL DEFAULT 60 CHECK (conservation_mois BETWEEN 12 AND 240),
    maj_par_user_id UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['ent_dem_sst_fiche', 'ent_dem_sst_reglage']);

-- La purge efface aussi la question d'une consultation et la personne visée (mêmes gardes qu'en 3045, avec ce
-- seul cas en plus).
CREATE OR REPLACE FUNCTION ent_dem_consultation_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_dem_consultation : suppression interdite (NJ-89)' USING ERRCODE = '23001';
    END IF;
    -- Purge de conservation (6820) : la question seule est remplacée par une mention neutre.
    IF ent_dem_purge_en_cours() AND NEW.question = 'Question effacée.' AND NOT NEW.question_scellee
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.demande_id = OLD.demande_id
       AND NEW.consulte_agent_id IS NOT DISTINCT FROM OLD.consulte_agent_id
       AND NEW.consulte_file_id IS NOT DISTINCT FROM OLD.consulte_file_id
       AND NEW.partage_demande = OLD.partage_demande AND NEW.echeance = OLD.echeance
       AND NEW.demandee_par_personne_id = OLD.demandee_par_personne_id
       AND NEW.repondue_le IS NOT DISTINCT FROM OLD.repondue_le AND NEW.cree_le = OLD.cree_le THEN
        RETURN NEW;
    END IF;
    -- Requalification en nature confidentielle : la question écrite en clair est SCELLÉE, rien d'autre ne change.
    IF ent_dem_requalif_en_cours() AND NOT OLD.question_scellee AND NEW.question_scellee
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.demande_id = OLD.demande_id
       AND NEW.consulte_agent_id IS NOT DISTINCT FROM OLD.consulte_agent_id
       AND NEW.consulte_file_id IS NOT DISTINCT FROM OLD.consulte_file_id
       AND NEW.partage_demande = OLD.partage_demande AND NEW.echeance = OLD.echeance
       AND NEW.demandee_par_personne_id = OLD.demandee_par_personne_id
       AND NEW.repondue_le IS NOT DISTINCT FROM OLD.repondue_le AND NEW.cree_le = OLD.cree_le THEN
        RETURN NEW;
    END IF;
    IF OLD.repondue_le IS NULL AND NEW.repondue_le IS NOT NULL
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.demande_id = OLD.demande_id
       AND NEW.consulte_agent_id IS NOT DISTINCT FROM OLD.consulte_agent_id
       AND NEW.consulte_file_id IS NOT DISTINCT FROM OLD.consulte_file_id
       AND NEW.question = OLD.question AND NEW.question_scellee = OLD.question_scellee
       AND NEW.partage_demande = OLD.partage_demande AND NEW.echeance = OLD.echeance
       AND NEW.demandee_par_personne_id = OLD.demandee_par_personne_id AND NEW.cree_le = OLD.cree_le THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'ent_dem_consultation : une consultation ne se modifie pas' USING ERRCODE = '23001';
END
$$;

CREATE OR REPLACE FUNCTION ent_dem_personne_visee_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    -- Purge de conservation (6820) : la désignation part avec le contenu de la demande, et dans ce seul cas.
    IF TG_OP = 'DELETE' AND ent_dem_purge_en_cours() THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'ent_dem_personne_visee : ajout seul (R-DM47) ; une désignation ne se retire pas en silence'
        USING ERRCODE = '23001';
END
$$;

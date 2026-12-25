-- 2997 — Socle 49 (paie), lots RH17c et RH18c : déclarations DSN (état, anomalies, retours) et taux de prélèvement à la source reçus
-- (`docs/socles/49_PAIE.md` §34.6, §34.13, R-RH55, R-RH61). Le fichier lui-même est un objet chiffré hors base (`objet_id`) ; la base
-- ne garde que son empreinte, ses compteurs d'anomalies et son état. Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_dsn_declaration (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee INT NOT NULL CHECK (annee BETWEEN 2024 AND 2100),
    mois INT NOT NULL CHECK (mois BETWEEN 1 AND 12),
    -- Une mensuelle par employeur (SIRET), un signalement par salarié.
    employeur_id UUID,
    salarie_id UUID,
    nature TEXT NOT NULL CHECK (nature IN ('mensuelle', 'arret', 'reprise', 'fin_contrat')),
    type_declaration TEXT NOT NULL CHECK (type_declaration IN ('normale', 'neant', 'annule_remplace')),
    norme TEXT NOT NULL CHECK (norme IN ('P26V01', 'P27V01')),
    rang INT NOT NULL DEFAULT 0 CHECK (rang BETWEEN 0 AND 99),
    annule_remplace_id UUID,
    objet_id UUID,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    controle_bloquants INT NOT NULL CHECK (controle_bloquants >= 0),
    controle_non_bloquants INT NOT NULL CHECK (controle_non_bloquants >= 0),
    etat TEXT NOT NULL CHECK (etat IN ('generee', 'controlee', 'deposee', 'acceptee', 'rejetee', 'abandonnee')),
    environnement TEXT NOT NULL CHECK (environnement IN ('production', 'test_editeur')),
    generee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    generee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    deposee_le DATE,
    deposee_par_user_id UUID REFERENCES public.ent_user (id),
    CONSTRAINT ent_dsn_declaration_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_dsn_declaration_remplace_fk FOREIGN KEY (etablissement_id, annule_remplace_id)
        REFERENCES public.ent_dsn_declaration (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_dsn_declaration_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_dsn_declaration_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_dsn_declaration_salarie_chk CHECK ((nature = 'mensuelle') = (salarie_id IS NULL)),
    CONSTRAINT ent_dsn_declaration_remplace_chk CHECK ((type_declaration = 'annule_remplace') = (annule_remplace_id IS NOT NULL)),
    CONSTRAINT ent_dsn_declaration_rang_chk CHECK ((type_declaration = 'annule_remplace') = (rang > 0)),
    -- R-RH55 : jamais déposée ni acceptée avec une anomalie bloquante ; un dépôt porte sa date et son auteur
    CONSTRAINT ent_dsn_declaration_bloquants_chk CHECK (controle_bloquants = 0 OR etat IN ('generee', 'rejetee', 'abandonnee')),
    CONSTRAINT ent_dsn_declaration_depot_chk CHECK (
        (etat IN ('generee', 'controlee', 'abandonnee')) = (deposee_le IS NULL AND deposee_par_user_id IS NULL))
);

-- Une seule déclaration vivante par mois, nature, rang, environnement, employeur et salarié : l'annule et remplace prend le rang
-- suivant ; une DSN fautive jamais déposée est « abandonnee » quand on la refait.
CREATE UNIQUE INDEX IF NOT EXISTS ent_dsn_declaration_rang_uq ON public.ent_dsn_declaration
    (etablissement_id, annee, mois, nature, rang, environnement, employeur_id, salarie_id) NULLS NOT DISTINCT
    WHERE etat <> 'abandonnee';

-- Machine d'états : generee → controlee → deposee → acceptee | rejetee, ou generee → abandonnee ; aucun retour en arrière, aucun saut.
CREATE OR REPLACE FUNCTION public.ent_trg_dsn_declaration_etat() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une déclaration DSN ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
        (OLD.etat = 'controlee' AND NEW.etat = 'deposee')
        OR (OLD.etat = 'deposee' AND NEW.etat IN ('acceptee', 'rejetee'))
        OR (OLD.etat = 'generee' AND NEW.etat = 'abandonnee')) THEN
        RAISE EXCEPTION 'transition d''état de DSN interdite (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    IF NEW.empreinte IS DISTINCT FROM OLD.empreinte OR NEW.annee IS DISTINCT FROM OLD.annee OR NEW.mois IS DISTINCT FROM OLD.mois
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.employeur_id IS DISTINCT FROM OLD.employeur_id
       OR NEW.salarie_id IS DISTINCT FROM OLD.salarie_id OR NEW.rang IS DISTINCT FROM OLD.rang
       OR NEW.controle_bloquants IS DISTINCT FROM OLD.controle_bloquants THEN
        RAISE EXCEPTION 'le contenu d''une DSN ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_dsn_declaration_etat ON public.ent_dsn_declaration;
CREATE TRIGGER ent_dsn_declaration_etat BEFORE UPDATE OR DELETE ON public.ent_dsn_declaration
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_dsn_declaration_etat();

-- Anomalies du contrôle local : jamais la valeur fautive (E14). Une non bloquante se motive avant le dépôt.
CREATE TABLE IF NOT EXISTS public.ent_dsn_anomalie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    declaration_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[A-Z0-9_]{3,60}$'),
    gravite TEXT NOT NULL CHECK (gravite IN ('bloquante', 'non_bloquante')),
    rubrique TEXT NOT NULL CHECK (char_length(rubrique) BETWEEN 1 AND 20),
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 3 AND 300),
    motive_par_user_id UUID REFERENCES public.ent_user (id),
    CONSTRAINT ent_dsn_anomalie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_dsn_anomalie_declaration_fk FOREIGN KEY (etablissement_id, declaration_id)
        REFERENCES public.ent_dsn_declaration (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_dsn_anomalie_motif_chk CHECK ((motif IS NULL) = (motive_par_user_id IS NULL)),
    CONSTRAINT ent_dsn_anomalie_motif_grave_chk CHECK (gravite = 'non_bloquante' OR motif IS NULL)
);
CREATE INDEX IF NOT EXISTS ent_dsn_anomalie_decl_idx ON public.ent_dsn_anomalie (etablissement_id, declaration_id);

-- Retours reçus (ajout seul) : accusé, bilan, CRM nominatif, CRM de cotisations.
CREATE TABLE IF NOT EXISTS public.ent_dsn_retour (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    declaration_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('accuse', 'bilan', 'crm_nominatif', 'crm_cotisations')),
    recu_le DATE NOT NULL,
    nb_anomalies INT NOT NULL DEFAULT 0 CHECK (nb_anomalies >= 0),
    objet_id UUID,
    importe_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    importe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_dsn_retour_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_dsn_retour_declaration_fk FOREIGN KEY (etablissement_id, declaration_id)
        REFERENCES public.ent_dsn_declaration (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_dsn_retour_ajout_seul ON public.ent_dsn_retour;
CREATE TRIGGER ent_dsn_retour_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_dsn_retour
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_dsn_retour_sans_truncate ON public.ent_dsn_retour;
CREATE TRIGGER ent_dsn_retour_sans_truncate BEFORE TRUNCATE ON public.ent_dsn_retour
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

-- Taux de prélèvement à la source reçus (CRM nominatif) : donnée fiscale d'une personne, jamais lue hors du calcul de paie.
CREATE TABLE IF NOT EXISTS public.ent_paie_taux_pas (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    taux_centiemes INT NOT NULL CHECK (taux_centiemes BETWEEN 0 AND 10000),
    date_effet DATE NOT NULL,
    retour_id UUID NOT NULL,
    CONSTRAINT ent_paie_taux_pas_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_taux_pas_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_taux_pas_retour_fk FOREIGN KEY (etablissement_id, retour_id)
        REFERENCES public.ent_dsn_retour (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_taux_pas_uq UNIQUE (etablissement_id, salarie_id, date_effet)
);
DROP TRIGGER IF EXISTS ent_paie_taux_pas_ajout_seul ON public.ent_paie_taux_pas;
CREATE TRIGGER ent_paie_taux_pas_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_paie_taux_pas
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_paie_taux_pas_sans_truncate ON public.ent_paie_taux_pas;
CREATE TRIGGER ent_paie_taux_pas_sans_truncate BEFORE TRUNCATE ON public.ent_paie_taux_pas
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_dsn_declaration', 'ent_dsn_anomalie', 'ent_dsn_retour', 'ent_paie_taux_pas']);

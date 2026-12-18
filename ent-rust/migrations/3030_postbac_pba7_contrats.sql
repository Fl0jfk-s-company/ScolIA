-- 3030 — Socle 51, lot PBA7 : contrat d'apprentissage en copie de lecture (modèle M1), faits datés en ajout seul, maîtres
-- d'apprentissage sans compte, liens nominatifs révocables et leur journal d'accès (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §12, §14.1,
-- §25 ; PBA-190, 193, 194, 195, 196, 199, 201, 202 ; R-PBA6, R-PBA7, R-PBA8, R-PBA9, R-PBA16, R-PBA18). Le rattachement à l'unité
-- (`unite_id`) viendra avec PBA2 ; aucune colonne JSON ni tableau. Additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_contrat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('cfa_externe', 'scolia')),
    reference_source TEXT CHECK (reference_source IS NULL OR char_length(reference_source) <= 120),
    employeur_entreprise_id UUID NOT NULL,
    siret_execution TEXT NOT NULL CHECK (siret_execution ~ '^[0-9]{14}$'),
    diplome_code TEXT NOT NULL CHECK (char_length(btrim(diplome_code)) BETWEEN 1 AND 40),
    rncp_code TEXT CHECK (rncp_code IS NULL OR char_length(rncp_code) <= 20),
    opco_code TEXT CHECK (opco_code IS NULL OR char_length(opco_code) <= 40),
    debut DATE NOT NULL,
    fin DATE NOT NULL,
    debut_formation DATE,
    numero_depot TEXT CHECK (numero_depot IS NULL OR char_length(btrim(numero_depot)) BETWEEN 1 AND 60),
    etat TEXT NOT NULL CHECK (etat IN ('projet', 'signe', 'transmis_opco', 'depose', 'refuse_depot', 'en_cours', 'rompu_essai', 'rompu', 'termine')),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_contrat_dates_chk CHECK (fin > debut),
    CONSTRAINT ent_apprentissage_contrat_formation_chk CHECK (debut_formation IS NULL OR debut_formation >= debut - 90),
    CONSTRAINT ent_apprentissage_contrat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_contrat_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_contrat_employeur_fk FOREIGN KEY (etablissement_id, employeur_entreprise_id)
        REFERENCES public.ent_entreprise (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_contrat_eleve_idx ON public.ent_apprentissage_contrat (etablissement_id, eleve_id, debut);
-- Un numéro de dépôt n'est attribué qu'à un seul contrat de l'établissement.
CREATE UNIQUE INDEX IF NOT EXISTS ent_apprentissage_contrat_depot_uq
    ON public.ent_apprentissage_contrat (etablissement_id, numero_depot) WHERE numero_depot IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_contrat_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    a TIMESTAMPTZ NOT NULL DEFAULT now(),
    nature TEXT NOT NULL CHECK (nature IN ('enregistrement', 'signature', 'transmission', 'depot', 'refus', 'debut', 'avenant', 'rupture', 'fin', 'resynchronisation')),
    date_effet DATE NOT NULL,
    motif_code TEXT CHECK (motif_code IS NULL OR char_length(motif_code) <= 40),
    objet_id UUID,
    acteur_user_id UUID,
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 500),
    etat_apres TEXT NOT NULL,
    CONSTRAINT ent_apprentissage_contrat_fait_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_contrat_fait_idx ON public.ent_apprentissage_contrat_fait (etablissement_id, contrat_id, a);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_maitre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_maitre_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_apprentissage_maitre_uq UNIQUE (etablissement_id, contrat_id, personne_id, du),
    CONSTRAINT ent_apprentissage_maitre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_maitre_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_maitre_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    empreinte_jeton TEXT NOT NULL CHECK (empreinte_jeton ~ '^[0-9a-f]{64}$'),
    expire_le TIMESTAMPTZ NOT NULL,
    revoque_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_lien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_lien_empreinte_uq UNIQUE (etablissement_id, empreinte_jeton),
    CONSTRAINT ent_apprentissage_lien_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_lien_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_lien_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lien_id UUID NOT NULL,
    a TIMESTAMPTZ NOT NULL DEFAULT now(),
    objet_consulte TEXT NOT NULL CHECK (objet_consulte IN ('contrat', 'calendrier')),
    CONSTRAINT ent_apprentissage_lien_acces_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_apprentissage_lien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_lien_acces_idx ON public.ent_apprentissage_lien_acces (etablissement_id, lien_id, a);

-- Les faits et les accès sont en ajout seul.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_apprentissage_contrat_fait_ajout_seul ON public.ent_apprentissage_contrat_fait;
CREATE TRIGGER ent_apprentissage_contrat_fait_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_apprentissage_contrat_fait
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_ajout_seul();
DROP TRIGGER IF EXISTS ent_apprentissage_contrat_fait_sans_truncate ON public.ent_apprentissage_contrat_fait;
CREATE TRIGGER ent_apprentissage_contrat_fait_sans_truncate BEFORE TRUNCATE ON public.ent_apprentissage_contrat_fait
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_apprentissage_ajout_seul();
DROP TRIGGER IF EXISTS ent_apprentissage_lien_acces_ajout_seul ON public.ent_apprentissage_lien_acces;
CREATE TRIGGER ent_apprentissage_lien_acces_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_apprentissage_lien_acces
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_ajout_seul();
DROP TRIGGER IF EXISTS ent_apprentissage_lien_acces_sans_truncate ON public.ent_apprentissage_lien_acces;
CREATE TRIGGER ent_apprentissage_lien_acces_sans_truncate BEFORE TRUNCATE ON public.ent_apprentissage_lien_acces
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_apprentissage_ajout_seul();

-- Le contrat ne se supprime pas, et son identité (élève, source, début) ne se réécrit pas (R-PBA6). Un contrat terminé ou rompu est
-- clos : seules ses données descriptives (référence, OPCO, numéro de dépôt) peuvent encore être complétées.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_contrat_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'un contrat d''apprentissage ne se supprime pas';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.source IS DISTINCT FROM OLD.source
       OR NEW.debut IS DISTINCT FROM OLD.debut THEN
        RAISE EXCEPTION 'contrat d''apprentissage : élève, source et début ne se réécrivent pas';
    END IF;
    IF OLD.etat IN ('rompu', 'rompu_essai', 'termine') AND (NEW.etat IS DISTINCT FROM OLD.etat OR NEW.fin IS DISTINCT FROM OLD.fin
       OR NEW.employeur_entreprise_id IS DISTINCT FROM OLD.employeur_entreprise_id) THEN
        RAISE EXCEPTION 'contrat d''apprentissage clos : état, fin et employeur figés';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_apprentissage_contrat_garde ON public.ent_apprentissage_contrat;
CREATE TRIGGER ent_apprentissage_contrat_garde BEFORE UPDATE OR DELETE ON public.ent_apprentissage_contrat
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_contrat_garde();

SELECT ent_rls_poser(ARRAY['ent_apprentissage_contrat', 'ent_apprentissage_contrat_fait', 'ent_apprentissage_maitre',
                           'ent_apprentissage_lien', 'ent_apprentissage_lien_acces']);

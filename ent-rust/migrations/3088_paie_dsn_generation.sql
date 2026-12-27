-- Socle 49 (paie), RH17 : génération de la DSN par le serveur. Saisies propres à la DSN, fichier conservé (scellé),
-- anomalies avec leur libellé, journal des téléchargements. Aucun code de norme n'est posé ici : ils se saisissent.

CREATE TABLE IF NOT EXISTS public.ent_dsn_employeur (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    emetteur_siret TEXT NOT NULL DEFAULT '' CHECK (char_length(emetteur_siret) <= 20),
    emetteur_raison_sociale TEXT NOT NULL DEFAULT '' CHECK (char_length(emetteur_raison_sociale) <= 80),
    voie TEXT NOT NULL DEFAULT '' CHECK (char_length(voie) <= 120),
    code_postal TEXT NOT NULL DEFAULT '' CHECK (char_length(code_postal) <= 5),
    localite TEXT NOT NULL DEFAULT '' CHECK (char_length(localite) <= 80),
    contact_civilite TEXT NOT NULL DEFAULT '' CHECK (char_length(contact_civilite) <= 2),
    contact_nom TEXT NOT NULL DEFAULT '' CHECK (char_length(contact_nom) <= 80),
    contact_courriel TEXT NOT NULL DEFAULT '' CHECK (char_length(contact_courriel) <= 100),
    siege_nic TEXT NOT NULL DEFAULT '' CHECK (char_length(siege_nic) <= 5),
    code_apen TEXT NOT NULL DEFAULT '' CHECK (char_length(code_apen) <= 6),
    champ_declaration TEXT NOT NULL DEFAULT '' CHECK (char_length(champ_declaration) <= 2),
    pas_type_taux TEXT NOT NULL DEFAULT '' CHECK (char_length(pas_type_taux) <= 2),
    regime_maladie TEXT NOT NULL DEFAULT '' CHECK (char_length(regime_maladie) <= 3),
    regime_vieillesse TEXT NOT NULL DEFAULT '' CHECK (char_length(regime_vieillesse) <= 3),
    urssaf TEXT NOT NULL DEFAULT '' CHECK (char_length(urssaf) <= 14),
    retraite TEXT NOT NULL DEFAULT '' CHECK (char_length(retraite) <= 14),
    prevoyance TEXT NOT NULL DEFAULT '' CHECK (char_length(prevoyance) <= 14),
    mutuelle TEXT NOT NULL DEFAULT '' CHECK (char_length(mutuelle) <= 14),
    modifie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, employeur_id),
    CONSTRAINT ent_dsn_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_dsn_code (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    rubrique TEXT NOT NULL CHECK (rubrique ~ '^[a-z][a-z0-9_]{2,59}$'),
    code TEXT NOT NULL CHECK (code ~ '^[0-9]{3}$'),
    famille TEXT NOT NULL CHECK (famille IN ('urssaf', 'retraite', 'prevoyance', 'mutuelle')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, employeur_id, rubrique),
    CONSTRAINT ent_dsn_code_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_dsn_salarie (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    sexe TEXT NOT NULL DEFAULT '' CHECK (sexe IN ('', '01', '02')),
    date_naissance DATE,
    lieu_naissance TEXT NOT NULL DEFAULT '' CHECK (char_length(lieu_naissance) <= 30),
    voie TEXT NOT NULL DEFAULT '' CHECK (char_length(voie) <= 120),
    code_postal TEXT NOT NULL DEFAULT '' CHECK (char_length(code_postal) <= 5),
    localite TEXT NOT NULL DEFAULT '' CHECK (char_length(localite) <= 80),
    nature_contrat TEXT NOT NULL DEFAULT '' CHECK (char_length(nature_contrat) <= 2),
    statut_conventionnel TEXT NOT NULL DEFAULT '' CHECK (char_length(statut_conventionnel) <= 2),
    statut_retraite TEXT NOT NULL DEFAULT '' CHECK (char_length(statut_retraite) <= 2),
    pcs TEXT NOT NULL DEFAULT '' CHECK (char_length(pcs) <= 6),
    libelle_emploi TEXT NOT NULL DEFAULT '' CHECK (char_length(libelle_emploi) <= 120),
    modifie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, salarie_id),
    CONSTRAINT ent_dsn_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);

-- Fichier produit, scellé (`enc:v1:`) : il porte des NIR et des salaires.
CREATE TABLE IF NOT EXISTS public.ent_dsn_fichier (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    declaration_id UUID NOT NULL,
    contenu_chiffre TEXT NOT NULL CHECK (contenu_chiffre LIKE 'enc:v1:%'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, declaration_id),
    CONSTRAINT ent_dsn_fichier_fk FOREIGN KEY (etablissement_id, declaration_id)
        REFERENCES public.ent_dsn_declaration (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_dsn_telechargement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    declaration_id UUID NOT NULL,
    acteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_dsn_telechargement_fk FOREIGN KEY (etablissement_id, declaration_id)
        REFERENCES public.ent_dsn_declaration (etablissement_id, id) ON DELETE RESTRICT
);

ALTER TABLE public.ent_dsn_anomalie ADD COLUMN IF NOT EXISTS message TEXT CHECK (message IS NULL OR char_length(message) <= 500);
-- Date du fait d'un signalement : deux arrêts du même mois sont deux déclarations.
ALTER TABLE public.ent_dsn_declaration ADD COLUMN IF NOT EXISTS fait_le DATE;
DROP INDEX IF EXISTS public.ent_dsn_declaration_rang_uq;
CREATE UNIQUE INDEX IF NOT EXISTS ent_dsn_declaration_fait_uq ON public.ent_dsn_declaration
    (etablissement_id, annee, mois, nature, rang, environnement, employeur_id, salarie_id, fait_le) NULLS NOT DISTINCT
    WHERE etat NOT IN ('abandonnee', 'rejetee');

-- Une DSN contrôlée mais jamais déposée se régénère après correction : elle devient « abandonnee ».
CREATE OR REPLACE FUNCTION public.ent_trg_dsn_declaration_etat() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une déclaration DSN ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
        (OLD.etat = 'controlee' AND NEW.etat IN ('deposee', 'abandonnee'))
        OR (OLD.etat = 'deposee' AND NEW.etat IN ('acceptee', 'rejetee'))
        OR (OLD.etat = 'generee' AND NEW.etat = 'abandonnee')) THEN
        RAISE EXCEPTION 'transition d''état de DSN interdite (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    IF NEW.empreinte IS DISTINCT FROM OLD.empreinte OR NEW.annee IS DISTINCT FROM OLD.annee OR NEW.mois IS DISTINCT FROM OLD.mois
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.employeur_id IS DISTINCT FROM OLD.employeur_id
       OR NEW.salarie_id IS DISTINCT FROM OLD.salarie_id OR NEW.rang IS DISTINCT FROM OLD.rang
       OR NEW.fait_le IS DISTINCT FROM OLD.fait_le
       OR NEW.controle_bloquants IS DISTINCT FROM OLD.controle_bloquants THEN
        RAISE EXCEPTION 'le contenu d''une DSN ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_dsn_fichier', 'ent_dsn_telechargement'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_sans_truncate', t);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_dsn_employeur', 'ent_dsn_code', 'ent_dsn_salarie', 'ent_dsn_fichier', 'ent_dsn_telechargement']);

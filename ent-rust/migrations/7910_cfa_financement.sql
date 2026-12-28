-- 7910 — Socle 51, lots PBA11 (financement OPCO, modèle M2), PBA6 (récapitulatif d'assiduité à l'employeur) et PBA12 (registre des
-- réclamations). `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §13, §15, §16 ; R-PBA12, R-PBA13, R-PBA30 à R-PBA33, R-PBA41.
-- Aucun montant réglementaire n'est codé : les barèmes (NPEC) sont saisis par l'établissement et versionnés. Le financement ne porte
-- que sur les contrats de source `scolia` (M2) : en M1 le CFA finance. Aucune colonne JSON ni tableau. Additive et rejouable.
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS public.ent_opco_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    minutes_par_jour INTEGER NOT NULL DEFAULT 420 CHECK (minutes_par_jour BETWEEN 60 AND 720),
    pct_1 SMALLINT NOT NULL DEFAULT 40 CHECK (pct_1 BETWEEN 0 AND 100),
    pct_2 SMALLINT NOT NULL DEFAULT 30 CHECK (pct_2 BETWEEN 0 AND 100),
    pct_3 SMALLINT NOT NULL DEFAULT 20 CHECK (pct_3 BETWEEN 0 AND 100),
    pct_4 SMALLINT NOT NULL DEFAULT 10 CHECK (pct_4 BETWEEN 0 AND 100),
    mois_2 SMALLINT NOT NULL DEFAULT 6 CHECK (mois_2 BETWEEN 0 AND 11),
    mois_3 SMALLINT NOT NULL DEFAULT 9 CHECK (mois_3 BETWEEN 0 AND 11),
    delai_recap_heures INTEGER NOT NULL DEFAULT 24 CHECK (delai_recap_heures BETWEEN 0 AND 168),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_opco_reglage_pct_chk CHECK (pct_1 + pct_2 + pct_3 + pct_4 = 100),
    CONSTRAINT ent_opco_reglage_mois_chk CHECK (mois_2 <= mois_3)
);

CREATE TABLE IF NOT EXISTS public.ent_npec_bareme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    diplome_code TEXT NOT NULL CHECK (char_length(btrim(diplome_code)) BETWEEN 1 AND 40),
    branche_code TEXT NOT NULL DEFAULT '' CHECK (char_length(branche_code) <= 40),
    montant_annuel_centimes BIGINT NOT NULL CHECK (montant_annuel_centimes BETWEEN 1 AND 100000000),
    du DATE NOT NULL,
    au DATE,
    reference TEXT CHECK (reference IS NULL OR char_length(reference) <= 200),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_npec_bareme_bornes_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_npec_bareme_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_npec_bareme_sans_chevauchement EXCLUDE USING gist
        (etablissement_id WITH =, diplome_code WITH =, branche_code WITH =, daterange(du, au, '[]') WITH &&)
);

CREATE TABLE IF NOT EXISTS public.ent_opco_prise_en_charge (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    bareme_id UUID NOT NULL,
    montant_annuel_centimes BIGINT NOT NULL CHECK (montant_annuel_centimes > 0),
    -- Fin de contrat retenue au dernier calcul, et contrat rompu à ce moment : un changement impose un nouveau calcul.
    fin_calculee DATE NOT NULL,
    rompu_calcule BOOLEAN NOT NULL DEFAULT false,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_opco_pec_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_opco_pec_contrat_uq UNIQUE (etablissement_id, contrat_id),
    CONSTRAINT ent_opco_pec_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_opco_pec_bareme_fk FOREIGN KEY (etablissement_id, bareme_id)
        REFERENCES public.ent_npec_bareme (etablissement_id, id) ON DELETE RESTRICT
);

-- Échéances : rang 1 à 4 (40/30/20/10 par année d'exécution), 0 = avoir, 5 = participation de l'employeur (montant saisi).
CREATE TABLE IF NOT EXISTS public.ent_opco_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prise_en_charge_id UUID NOT NULL,
    annee SMALLINT NOT NULL CHECK (annee BETWEEN 1 AND 6),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 0 AND 5),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0),
    exigible_le DATE NOT NULL,
    annulee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_opco_echeance_signe_chk CHECK ((rang = 0) = (montant_centimes < 0)),
    CONSTRAINT ent_opco_echeance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_opco_echeance_pec_fk FOREIGN KEY (etablissement_id, prise_en_charge_id)
        REFERENCES public.ent_opco_prise_en_charge (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_opco_echeance_idx ON public.ent_opco_echeance (etablissement_id, prise_en_charge_id, annee, rang);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_certificat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    jours_centre INTEGER NOT NULL CHECK (jours_centre >= 0),
    minutes_prevues BIGINT NOT NULL CHECK (minutes_prevues >= 0),
    minutes_realisees BIGINT NOT NULL CHECK (minutes_realisees >= 0),
    signe_par_user_id UUID NOT NULL,
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_certificat_bornes_chk CHECK (au >= du AND minutes_realisees <= minutes_prevues),
    CONSTRAINT ent_apprentissage_certificat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_certificat_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_opco_facture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    echeance_id UUID NOT NULL,
    annee_civile SMALLINT NOT NULL,
    numero INTEGER NOT NULL CHECK (numero > 0),
    destinataire TEXT NOT NULL CHECK (destinataire IN ('opco', 'employeur')),
    montant_centimes BIGINT NOT NULL,
    emise_le DATE NOT NULL,
    certificat_id UUID,
    -- Figés à l'émission : un PDF ne change pas quand le contrat est rompu ensuite.
    periode_du DATE NOT NULL,
    periode_au DATE NOT NULL,
    employeur_nom TEXT NOT NULL,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_opco_facture_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_opco_facture_echeance_uq UNIQUE (etablissement_id, echeance_id),
    CONSTRAINT ent_opco_facture_numero_uq UNIQUE (etablissement_id, annee_civile, numero),
    CONSTRAINT ent_opco_facture_echeance_fk FOREIGN KEY (etablissement_id, echeance_id)
        REFERENCES public.ent_opco_echeance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_opco_facture_certificat_fk FOREIGN KEY (etablissement_id, certificat_id)
        REFERENCES public.ent_apprentissage_certificat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_opco_facture_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('encaissement', 'encaissement_annule', 'rejet', 'rejet_traite')),
    le DATE NOT NULL,
    montant_centimes BIGINT CHECK (montant_centimes IS NULL OR montant_centimes > 0),
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_opco_facture_suivi_forme_chk CHECK ((nature IN ('encaissement', 'encaissement_annule')) = (montant_centimes IS NOT NULL)),
    CONSTRAINT ent_opco_facture_suivi_motif_chk CHECK (nature NOT IN ('rejet', 'encaissement_annule') OR motif IS NOT NULL),
    CONSTRAINT ent_opco_facture_suivi_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_opco_facture (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_opco_facture_suivi_idx ON public.ent_opco_facture_suivi (etablissement_id, facture_id, cree_le);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_recap (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    prepare_par_user_id UUID NOT NULL,
    prepare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_par_user_id UUID,
    valide_le TIMESTAMPTZ,
    signalement TEXT CHECK (signalement IS NULL OR char_length(signalement) <= 500),
    signale_le TIMESTAMPTZ,
    -- Un récapitulatif validé reste figé : une correction de l'appel donne une version suivante de la même semaine.
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    CONSTRAINT ent_apprentissage_recap_bornes_chk CHECK (au >= du),
    CONSTRAINT ent_apprentissage_recap_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_recap_semaine_uq UNIQUE (etablissement_id, contrat_id, du, version),
    CONSTRAINT ent_apprentissage_recap_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

-- Aucun motif : l'employeur ne reçoit que présent/absent et justifié ou non (R-PBA12).
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_recap_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    recap_id UUID NOT NULL,
    jour DATE NOT NULL,
    periode TEXT NOT NULL CHECK (periode IN ('matin', 'apres_midi')),
    minutes_manquees INTEGER NOT NULL CHECK (minutes_manquees >= 0),
    justifiee BOOLEAN NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_recap_ligne_uq UNIQUE (etablissement_id, recap_id, jour, periode),
    CONSTRAINT ent_apprentissage_recap_ligne_fk FOREIGN KEY (etablissement_id, recap_id)
        REFERENCES public.ent_apprentissage_recap (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cfa_reclamation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    recue_le DATE NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('apprenti', 'employeur', 'famille', 'autre')),
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 1000),
    traitement TEXT CHECK (traitement IS NULL OR char_length(traitement) <= 2000),
    close_le DATE,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cfa_reclamation_close_chk CHECK (close_le IS NULL OR (traitement IS NOT NULL AND close_le >= recue_le))
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_maintien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    date_examen DATE,
    fin_constatee DATE,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_maintien_contrat_uq UNIQUE (etablissement_id, contrat_id),
    CONSTRAINT ent_apprentissage_maintien_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

-- Tiers comptable d'un débiteur du CFA (`opco`, ou `entreprise:<uuid>`) : un tiers ne se retrouve jamais par son nom.
CREATE TABLE IF NOT EXISTS public.ent_cfa_cg_tiers (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    cle TEXT NOT NULL CHECK (char_length(cle) BETWEEN 1 AND 60),
    tiers_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, entite_id, cle),
    CONSTRAINT ent_cfa_cg_tiers_fk FOREIGN KEY (etablissement_id, tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT
);

ALTER TABLE public.ent_apprentissage_lien_acces DROP CONSTRAINT IF EXISTS ent_apprentissage_lien_acces_objet_consulte_check;
ALTER TABLE public.ent_apprentissage_lien_acces ADD CONSTRAINT ent_apprentissage_lien_acces_objet_consulte_check
    CHECK (objet_consulte IN ('contrat', 'calendrier', 'livret', 'visites', 'entretiens', 'assiduite'));

-- Une facture émise, son suivi et un certificat signé ne se réécrivent ni ne se suppriment (R-PBA32).
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_opco_facture', 'ent_opco_facture_suivi', 'ent_apprentissage_certificat'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_apprentissage_ajout_seul()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

-- Un récapitulatif validé est figé, lignes comprises.
CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_recap_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.valide_le IS NOT NULL THEN
        RAISE EXCEPTION 'un récapitulatif à l''employeur ne se supprime pas et se fige à sa validation';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_recap_garde ON public.ent_apprentissage_recap;
CREATE TRIGGER ent_apprentissage_recap_garde BEFORE UPDATE OR DELETE ON public.ent_apprentissage_recap
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_recap_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_apprentissage_recap_ligne_garde() RETURNS trigger AS $$
DECLARE r UUID; e UUID;
BEGIN
    r := CASE WHEN TG_OP = 'INSERT' THEN NEW.recap_id ELSE OLD.recap_id END;
    e := CASE WHEN TG_OP = 'INSERT' THEN NEW.etablissement_id ELSE OLD.etablissement_id END;
    IF TG_OP = 'UPDATE' OR EXISTS (SELECT 1 FROM public.ent_apprentissage_recap WHERE etablissement_id = e AND id = r AND valide_le IS NOT NULL) THEN
        RAISE EXCEPTION 'les lignes d''un récapitulatif validé sont figées';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_apprentissage_recap_ligne_garde ON public.ent_apprentissage_recap_ligne;
CREATE TRIGGER ent_apprentissage_recap_ligne_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_apprentissage_recap_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_recap_ligne_garde();

SELECT ent_rls_poser(ARRAY['ent_opco_reglage', 'ent_npec_bareme', 'ent_opco_prise_en_charge', 'ent_opco_echeance', 'ent_opco_facture',
    'ent_opco_facture_suivi', 'ent_apprentissage_certificat', 'ent_apprentissage_recap', 'ent_apprentissage_recap_ligne', 'ent_cfa_reclamation',
    'ent_apprentissage_maintien', 'ent_cfa_cg_tiers']);

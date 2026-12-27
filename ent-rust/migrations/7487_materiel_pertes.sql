-- 7487 — Socle 44, lot RM6 : barèmes avec leur délibération ou décision, pertes et dégradations, décision humaine avant
-- tout montant, transmission à la facturation en mode suivi (R-RM37 : export, aucune facture émise), contestation.
-- Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_pertes_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contestation_jours SMALLINT NOT NULL DEFAULT 30 CHECK (contestation_jours BETWEEN 1 AND 180),
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- En ajout seul : un barème change par une nouvelle décision.
CREATE TABLE IF NOT EXISTS public.ent_materiel_pertes_bareme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN
        ('informatique', 'audiovisuel', 'manuel', 'cle', 'sport', 'laboratoire', 'mobilier', 'autre')),
    decision_type TEXT NOT NULL CHECK (decision_type IN ('deliberation_ca', 'decision_organisme')),
    reference TEXT NOT NULL CHECK (char_length(btrim(reference)) BETWEEN 1 AND 120),
    decision_le DATE NOT NULL,
    applicable_du DATE NOT NULL,
    pct_annee1 SMALLINT NOT NULL CHECK (pct_annee1 BETWEEN 0 AND 100),
    pct_annee2 SMALLINT NOT NULL CHECK (pct_annee2 BETWEEN 0 AND 100),
    pct_annee3 SMALLINT NOT NULL CHECK (pct_annee3 BETWEEN 0 AND 100),
    pct_annee4 SMALLINT NOT NULL CHECK (pct_annee4 BETWEEN 0 AND 100),
    pct_leger SMALLINT NOT NULL CHECK (pct_leger BETWEEN 0 AND 100),
    pct_moyen SMALLINT NOT NULL CHECK (pct_moyen BETWEEN 0 AND 100),
    pct_fort SMALLINT NOT NULL CHECK (pct_fort BETWEEN 0 AND 100),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_pertes_bareme_id_uq UNIQUE (etablissement_id, id)
);
DROP TRIGGER IF EXISTS ent_materiel_pertes_bareme_immuable ON public.ent_materiel_pertes_bareme;
CREATE TRIGGER ent_materiel_pertes_bareme_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_pertes_bareme
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_materiel_pertes_dossier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    pret_id UUID NOT NULL REFERENCES public.ent_materiel_pret (id) ON DELETE RESTRICT,
    bien_id UUID NOT NULL,
    eleve_id UUID,
    user_id UUID,
    nature TEXT NOT NULL CHECK (nature IN ('perte', 'vol', 'degradation')),
    gravite TEXT CHECK (gravite IS NULL OR gravite IN ('leger', 'moyen', 'fort')),
    description TEXT CHECK (description IS NULL OR char_length(description) <= 500),
    valeur_neuf_centimes BIGINT CHECK (valeur_neuf_centimes IS NULL OR valeur_neuf_centimes BETWEEN 1 AND 100000000),
    annee_service SMALLINT CHECK (annee_service IS NULL OR annee_service BETWEEN 1990 AND 2200),
    declare_par UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decision TEXT CHECK (decision IS NULL OR decision IN ('facturer', 'remise_gracieuse', 'recherche', 'retrouve')),
    montant_centimes BIGINT CHECK (montant_centimes IS NULL OR montant_centimes > 0),
    bareme_id UUID,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    transmis_le TIMESTAMPTZ,
    transmis_ref TEXT CHECK (transmis_ref IS NULL OR char_length(transmis_ref) <= 120),
    conteste_le TIMESTAMPTZ,
    conteste_par UUID,
    contestation TEXT CHECK (contestation IS NULL OR char_length(contestation) <= 1000),
    issue TEXT CHECK (issue IS NULL OR issue IN ('maintenue', 'reduite', 'annulee')),
    reponse TEXT CHECK (reponse IS NULL OR char_length(reponse) <= 1000),
    revue_par UUID,
    revue_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT ent_materiel_pertes_dossier_pret_uq UNIQUE (etablissement_id, pret_id),
    CONSTRAINT ent_materiel_pertes_dossier_decide_chk CHECK ((decision IS NULL) = (decide_par IS NULL)),
    -- R-RM16 : aucun montant sans décision humaine de facturer, avec son barème.
    CONSTRAINT ent_materiel_pertes_dossier_montant_chk CHECK (
        (montant_centimes IS NOT NULL) = (decision IS NOT DISTINCT FROM 'facturer')
        AND (montant_centimes IS NULL OR bareme_id IS NOT NULL)),
    CONSTRAINT ent_materiel_pertes_dossier_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_pertes_dossier_bareme_fk FOREIGN KEY (etablissement_id, bareme_id)
        REFERENCES public.ent_materiel_pertes_bareme (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_pertes_dossier_eleve_idx
    ON public.ent_materiel_pertes_dossier (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_materiel_pertes_reglage', 'ent_materiel_pertes_bareme', 'ent_materiel_pertes_dossier']);

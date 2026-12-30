-- 8106 — Socle 49 (paie), RH19 (RHP-304) : paiement des organismes (URSSAF, retraite, prévoyance, complémentaire santé,
-- prélèvement à la source). Le montant est lu aux bulletins du calcul VALIDÉ et figé. Prélèvement (télérèglement de la DSN) ou
-- virement : fichier pain.001 produit à la validation par une AUTRE personne, scellé, jamais envoyé à une banque. L'écriture part
-- en brouillard. Montants en centimes. Rejouable.

SELECT public.ent_rh_journal_autoriser('organisme_reglement_prepare,organisme_reglement_valide,organisme_fichier_telecharge,organisme_reglement_paye,organisme_reglement_annule,organisme_reglement_comptabilise');

CREATE TABLE IF NOT EXISTS public.ent_paie_organisme_reglement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    calcul_id UUID NOT NULL,
    famille TEXT NOT NULL CHECK (famille IN ('urssaf', 'retraite', 'prevoyance', 'mutuelle', 'pas')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    mode TEXT NOT NULL CHECK (mode IN ('prelevement', 'virement')),
    echeance DATE NOT NULL,
    beneficiaire TEXT NOT NULL CHECK (char_length(btrim(beneficiaire)) BETWEEN 2 AND 70),
    reference TEXT NOT NULL CHECK (char_length(btrim(reference)) BETWEEN 1 AND 35),
    iban_chiffre TEXT CHECK (iban_chiffre IS NULL OR iban_chiffre LIKE 'enc:v1:%'),
    iban_masque TEXT CHECK (iban_masque IS NULL OR char_length(iban_masque) <= 40),
    etat TEXT NOT NULL DEFAULT 'prepare' CHECK (etat IN ('prepare', 'valide', 'paye', 'annule')),
    prepare_par UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL,
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    fichier_chiffre TEXT,
    fichier_sha256 TEXT CHECK (fichier_sha256 IS NULL OR fichier_sha256 ~ '^[0-9a-f]{64}$'),
    telecharge_le TIMESTAMPTZ,
    paye_le DATE,
    paye_par UUID REFERENCES public.ent_user (id),
    ecriture_id UUID,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR char_length(annule_motif) BETWEEN 5 AND 300),
    CONSTRAINT ent_paie_organisme_reglement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_organisme_reglement_calcul_fk FOREIGN KEY (etablissement_id, calcul_id)
        REFERENCES public.ent_paie_calcul (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_organisme_reglement_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_organisme_reglement_deux_chk CHECK (valide_par IS NULL OR valide_par <> prepare_par),
    CONSTRAINT ent_paie_organisme_reglement_virement_chk CHECK (mode <> 'virement' OR iban_chiffre IS NOT NULL),
    CONSTRAINT ent_paie_organisme_reglement_paye_chk CHECK ((etat = 'paye') = (paye_le IS NOT NULL)),
    CONSTRAINT ent_paie_organisme_reglement_annule_chk CHECK ((etat = 'annule') = (annule_motif IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_paie_organisme_reglement_vivant_uq
    ON public.ent_paie_organisme_reglement (etablissement_id, calcul_id, famille) WHERE etat <> 'annule';

DROP TRIGGER IF EXISTS ent_paie_organisme_reglement_sans_suppression ON public.ent_paie_organisme_reglement;
CREATE TRIGGER ent_paie_organisme_reglement_sans_suppression BEFORE DELETE ON public.ent_paie_organisme_reglement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_paie_organisme_reglement']);

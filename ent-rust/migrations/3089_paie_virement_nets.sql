-- 3089 — Socle 49 (paie), lot RH19d : virement des salaires (fichier des nets à payer) et journal des taux nationaux.
--
-- * `ent_paie_virement_lot` : le lot préparé depuis un calcul VALIDÉ, validé par une autre personne ; le fichier pain.001 est
--   produit à la validation, scellé et relu à l'identique. Aucun envoi à une banque : le fichier se télécharge.
-- * `ent_paie_virement_ligne` : un bulletin par ligne, IBAN scellé tel que payé. Un bulletin n'est que dans UN lot vivant.
-- Montants en centimes. Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('virement_nets_prepare,virement_nets_valide,virement_nets_telecharge,virement_nets_remis,virement_nets_annule,virement_nets_comptabilise,parametre_national_saisi,parametre_national_valide,parametre_national_retire');

CREATE TABLE IF NOT EXISTS public.ent_paie_virement_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero TEXT NOT NULL CHECK (numero ~ '^PAIE-[0-9]{6}-[0-9a-f]{8}$'),
    calcul_id UUID NOT NULL,
    emetteur_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'prepare' CHECK (etat IN ('prepare', 'valide', 'remis', 'annule')),
    date_execution DATE NOT NULL,
    total_centimes BIGINT NOT NULL CHECK (total_centimes > 0),
    nb_paiements INTEGER NOT NULL CHECK (nb_paiements BETWEEN 1 AND 1000),
    prepare_par UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL,
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    fichier_chiffre TEXT,
    fichier_sha256 TEXT CHECK (fichier_sha256 IS NULL OR fichier_sha256 ~ '^[0-9a-f]{64}$'),
    telecharge_le TIMESTAMPTZ,
    remis_le TIMESTAMPTZ,
    ecriture_id UUID,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR char_length(annule_motif) BETWEEN 5 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_virement_lot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_virement_lot_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_paie_virement_lot_calcul_fk FOREIGN KEY (etablissement_id, calcul_id)
        REFERENCES public.ent_paie_calcul (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_virement_lot_emetteur_fk FOREIGN KEY (etablissement_id, emetteur_id)
        REFERENCES public.ent_cg_virement_emetteur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_virement_lot_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_virement_lot_deux_chk CHECK (valide_par IS NULL OR valide_par <> prepare_par),
    CONSTRAINT ent_paie_virement_lot_valide_chk CHECK (etat NOT IN ('valide', 'remis')
        OR (valide_par IS NOT NULL AND fichier_chiffre IS NOT NULL AND fichier_sha256 IS NOT NULL)),
    CONSTRAINT ent_paie_virement_lot_remis_chk CHECK ((etat = 'remis') = (remis_le IS NOT NULL)),
    CONSTRAINT ent_paie_virement_lot_annule_chk CHECK ((etat = 'annule') = (annule_motif IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_paie_virement_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    bulletin_id UUID NOT NULL,
    salarie_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang >= 1),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    iban_chiffre TEXT NOT NULL,
    iban_masque TEXT NOT NULL CHECK (char_length(iban_masque) BETWEEN 4 AND 40),
    end_to_end_id TEXT NOT NULL CHECK (char_length(end_to_end_id) BETWEEN 1 AND 35),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_virement_ligne_rang_uq UNIQUE (etablissement_id, lot_id, rang),
    CONSTRAINT ent_paie_virement_ligne_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_paie_virement_lot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_virement_ligne_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_virement_ligne_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);
-- Jamais deux fois le même bulletin : un seul lot vivant par bulletin.
CREATE UNIQUE INDEX IF NOT EXISTS ent_paie_virement_ligne_une_fois_uq
    ON public.ent_paie_virement_ligne (etablissement_id, bulletin_id) WHERE actif;

SELECT ent_rls_poser(ARRAY['ent_paie_virement_lot', 'ent_paie_virement_ligne']);

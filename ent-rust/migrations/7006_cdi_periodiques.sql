-- 7006 — Socle 45 (CDI), lot BIB5 : périodiques et bulletinage (`45_CDI.md` §8.5, CDI-238, CDI-239). Un abonnement porte
-- sur une notice de nature « periodique » ; il se renouvelle par décision, jamais tacitement. Les numéros attendus sont
-- posés à la souscription puis bulletinés un par un. Aucune donnée personnelle. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cdi_abonnement (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    notice_id         UUID NOT NULL,
    fournisseur       TEXT,
    du                DATE NOT NULL,
    au                DATE NOT NULL,
    periodicite       TEXT NOT NULL,
    cout_centimes     BIGINT,
    conservation_mois INTEGER NOT NULL DEFAULT 24,
    decision          TEXT,
    decide_le         DATE,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    CONSTRAINT ent_cdi_abonnement_periode_chk CHECK (au > du),
    CONSTRAINT ent_cdi_abonnement_periodicite_chk CHECK (periodicite IN (
        'hebdomadaire', 'bimensuel', 'mensuel', 'bimestriel', 'trimestriel', 'semestriel', 'annuel', 'irregulier')),
    CONSTRAINT ent_cdi_abonnement_fournisseur_chk CHECK (fournisseur IS NULL OR char_length(fournisseur) <= 200),
    CONSTRAINT ent_cdi_abonnement_cout_chk CHECK (cout_centimes IS NULL OR cout_centimes >= 0),
    CONSTRAINT ent_cdi_abonnement_conservation_chk CHECK (conservation_mois BETWEEN 1 AND 120),
    CONSTRAINT ent_cdi_abonnement_decision_chk CHECK (decision IS NULL OR decision IN ('renouvele', 'non_renouvele')),
    CONSTRAINT ent_cdi_abonnement_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_abonnement_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_cdi_abonnement_notice_idx ON public.ent_cdi_abonnement (etablissement_id, notice_id);

CREATE TABLE IF NOT EXISTS public.ent_cdi_numero (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    abonnement_id     UUID NOT NULL,
    libelle           TEXT NOT NULL,
    date_prevue       DATE NOT NULL,
    etat              TEXT NOT NULL DEFAULT 'attendu',
    recu_le           DATE,
    reclame_le        DATE,
    nb_reclamations   INTEGER NOT NULL DEFAULT 0,
    numero_notice_id  UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par       UUID,
    CONSTRAINT ent_cdi_numero_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_cdi_numero_etat_chk CHECK (etat IN ('attendu', 'recu', 'manquant', 'reclame')),
    CONSTRAINT ent_cdi_numero_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_numero_libelle_uniq UNIQUE (etablissement_id, abonnement_id, libelle),
    CONSTRAINT ent_cdi_numero_abonnement_fkey FOREIGN KEY (etablissement_id, abonnement_id)
        REFERENCES public.ent_cdi_abonnement (etablissement_id, id),
    CONSTRAINT ent_cdi_numero_notice_fkey FOREIGN KEY (etablissement_id, numero_notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_cdi_numero_etat_idx ON public.ent_cdi_numero (etablissement_id, etat, date_prevue);

SELECT ent_rls_poser(ARRAY['ent_cdi_abonnement', 'ent_cdi_numero']);

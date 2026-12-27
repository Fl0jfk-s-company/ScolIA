-- 7013 — Socle 45 (CDI), lot BIB11 : paniers de commande et réception (`45_CDI.md` §16, CDI-234, 237). Aucun lien avec la
-- comptabilité (socle 48) : ni engagement, ni facture. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cdi_commande (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    fournisseur       TEXT NOT NULL,
    libelle           TEXT NOT NULL,
    statut            TEXT NOT NULL DEFAULT 'panier',
    cree_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    commandee_le      TIMESTAMPTZ,
    annulee_le        TIMESTAMPTZ,
    CONSTRAINT ent_cdi_commande_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_commande_statut_chk CHECK (statut IN ('panier', 'commandee', 'annulee')),
    CONSTRAINT ent_cdi_commande_textes_chk CHECK (char_length(btrim(fournisseur)) BETWEEN 1 AND 200 AND char_length(btrim(libelle)) BETWEEN 1 AND 200)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_commande_ligne (
    id                      UUID PRIMARY KEY,
    etablissement_id        UUID NOT NULL,
    commande_id             UUID NOT NULL,
    notice_id               UUID,
    titre                   TEXT NOT NULL,
    isbn                    TEXT,
    quantite                INTEGER NOT NULL,
    quantite_recue          INTEGER NOT NULL DEFAULT 0,
    prix_unitaire_centimes  BIGINT,
    suggestion_id           UUID,
    cree_le                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_commande_ligne_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_commande_ligne_qte_chk CHECK (quantite BETWEEN 1 AND 200 AND quantite_recue BETWEEN 0 AND quantite),
    CONSTRAINT ent_cdi_commande_ligne_prix_chk CHECK (prix_unitaire_centimes IS NULL OR prix_unitaire_centimes BETWEEN 0 AND 100000000),
    CONSTRAINT ent_cdi_commande_ligne_commande_fkey FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cdi_commande (etablissement_id, id),
    CONSTRAINT ent_cdi_commande_ligne_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id),
    CONSTRAINT ent_cdi_commande_ligne_sugg_fkey FOREIGN KEY (etablissement_id, suggestion_id)
        REFERENCES public.ent_cdi_suggestion (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_reception (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    ligne_id          UUID NOT NULL,
    quantite          INTEGER NOT NULL CHECK (quantite > 0),
    localisation_id   UUID NOT NULL,
    recu_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_reception_ligne_fkey FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_cdi_commande_ligne (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_cdi_commande', 'ent_cdi_commande_ligne', 'ent_cdi_reception']);

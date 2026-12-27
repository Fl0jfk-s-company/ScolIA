-- 7008 — Socle 45 (CDI), lot BIB3 (reste) : relances et avis envoyés après confirmation (`45_CDI.md` §10.5, §23,
-- R-CDI3 bis). La trace ne porte ni destinataire ni titre. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cdi_avis_reglage (
    etablissement_id        UUID PRIMARY KEY,
    titre_parents_moins_15  BOOLEAN NOT NULL DEFAULT true,
    information_pp          BOOLEAN NOT NULL DEFAULT true,
    cree_le                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par             UUID
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_avis_envoi (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    sorte             TEXT NOT NULL,
    cle               TEXT NOT NULL,
    objet_id          UUID NOT NULL,
    destinataires     INTEGER NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    envoye_par        UUID,
    CONSTRAINT ent_cdi_avis_envoi_sorte_chk CHECK (sorte IN ('rappel', 'retard_famille', 'retard_pp', 'reservation', 'manuel_a_rendre')),
    CONSTRAINT ent_cdi_avis_envoi_cle_uniq UNIQUE (etablissement_id, cle)
);

SELECT ent_rls_poser(ARRAY['ent_cdi_avis_reglage', 'ent_cdi_avis_envoi']);

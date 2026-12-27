-- 7003 — Socle 45 (CDI), lot BIB5 (première tranche) : campagnes de récolement et leurs scans
-- (`45_CDI.md` §9, CDI-136 à CDI-139, R-CDI12 : aucun statut changé sans décision). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cdi_recolement (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    libelle           TEXT NOT NULL,
    localisation_id   UUID,
    ouvert_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouvert_par        UUID,
    clos_le           TIMESTAMPTZ,
    clos_par          UUID,
    CONSTRAINT ent_cdi_recolement_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_cdi_recolement_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_recolement_localisation_fkey FOREIGN KEY (etablissement_id, localisation_id)
        REFERENCES public.ent_cdi_localisation (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_recolement_scan (
    etablissement_id  UUID NOT NULL,
    recolement_id     UUID NOT NULL,
    code_barres       TEXT NOT NULL,
    scanne_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    scanne_par        UUID,
    PRIMARY KEY (etablissement_id, recolement_id, code_barres),
    CONSTRAINT ent_cdi_recolement_scan_code_chk CHECK (char_length(code_barres) BETWEEN 1 AND 40),
    CONSTRAINT ent_cdi_recolement_scan_fkey FOREIGN KEY (etablissement_id, recolement_id)
        REFERENCES public.ent_cdi_recolement (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_cdi_recolement', 'ent_cdi_recolement_scan']);

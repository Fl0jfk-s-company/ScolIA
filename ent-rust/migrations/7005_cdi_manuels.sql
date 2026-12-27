-- 7005 — Socle 45 (CDI), lot BIB8 (première tranche) : manuels scolaires (`45_CDI.md` §11, CDI-182, 183, 186, 188, 189).
-- Un titre de manuel est une notice rattachée à un niveau, et à un enseignement optionnel quand elle ne concerne pas tous
-- les élèves du niveau (D-022). L'élève est détaché de la remise dès qu'un retour est sain (R-CDI1). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_manuel_titre (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    notice_id         UUID NOT NULL,
    niveau            TEXT NOT NULL,
    offre_id          UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    retire_le         TIMESTAMPTZ,
    CONSTRAINT ent_manuel_titre_niveau_chk CHECK (char_length(btrim(niveau)) BETWEEN 1 AND 60),
    CONSTRAINT ent_manuel_titre_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_manuel_titre_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_manuel_titre_uniq ON public.ent_manuel_titre (etablissement_id, notice_id, niveau) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_manuel_remise (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    titre_id          UUID NOT NULL,
    exemplaire_id     UUID NOT NULL,
    eleve_id          UUID,
    etat_remise       TEXT NOT NULL,
    remis_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    remis_par         UUID,
    rendu_le          TIMESTAMPTZ,
    etat_retour       TEXT,
    suite             TEXT,
    classe_le         TIMESTAMPTZ,
    CONSTRAINT ent_manuel_remise_etats_chk CHECK (etat_remise IN ('neuf', 'bon', 'use', 'abime')
        AND (etat_retour IS NULL OR etat_retour IN ('neuf', 'bon', 'use', 'abime', 'hors_service'))),
    CONSTRAINT ent_manuel_remise_suite_chk CHECK (suite IS NULL OR suite IN ('degrade', 'non_rendu')),
    CONSTRAINT ent_manuel_remise_titre_fkey FOREIGN KEY (etablissement_id, titre_id)
        REFERENCES public.ent_manuel_titre (etablissement_id, id),
    CONSTRAINT ent_manuel_remise_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id)
);
-- Un exemplaire n'est entre les mains que d'un élève à la fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_manuel_remise_ouverte_uniq ON public.ent_manuel_remise (etablissement_id, exemplaire_id) WHERE rendu_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_manuel_remise_eleve_idx ON public.ent_manuel_remise (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_manuel_titre', 'ent_manuel_remise']);

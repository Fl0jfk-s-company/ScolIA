-- 7011 — Socle 45 (CDI), lot BIB10 : réglages du portail, sélections, avis d'élèves modérés, listes personnelles et
-- suggestions d'achat (`45_CDI.md` §14, §16). Additive et rejouable. L'auteur est le COMPTE (`ent_user`) : aucune de ces
-- tables ne porte `eleve_id`.

CREATE TABLE IF NOT EXISTS public.ent_cdi_portail_reglage (
    etablissement_id                  UUID PRIMARY KEY,
    avis_actifs                       BOOLEAN NOT NULL DEFAULT true,
    avis_anonymes                     BOOLEAN NOT NULL DEFAULT true,
    suggestions_eleves                BOOLEAN NOT NULL DEFAULT true,
    selections_personnels             BOOLEAN NOT NULL DEFAULT true,
    inscriptions_projets_personnels   BOOLEAN NOT NULL DEFAULT true,
    cree_le                           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le                        TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par                       UUID
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_selection (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    titre             TEXT NOT NULL,
    description       TEXT NOT NULL DEFAULT '',
    auteur_user_id    UUID NOT NULL,
    publiee_le        TIMESTAMPTZ,
    retiree_le        TIMESTAMPTZ,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_selection_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_selection_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cdi_selection_desc_chk CHECK (char_length(description) <= 1000)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_selection_notice (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    selection_id      UUID NOT NULL,
    notice_id         UUID NOT NULL,
    commentaire       TEXT NOT NULL DEFAULT '',
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_selection_notice_uniq UNIQUE (etablissement_id, selection_id, notice_id),
    CONSTRAINT ent_cdi_selection_notice_com_chk CHECK (char_length(commentaire) <= 300),
    CONSTRAINT ent_cdi_selection_notice_sel_fkey FOREIGN KEY (etablissement_id, selection_id)
        REFERENCES public.ent_cdi_selection (etablissement_id, id),
    CONSTRAINT ent_cdi_selection_notice_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_avis (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    notice_id         UUID NOT NULL,
    auteur_user_id    UUID NOT NULL,
    texte             TEXT NOT NULL,
    coup_de_coeur     BOOLEAN NOT NULL DEFAULT false,
    anonyme           BOOLEAN NOT NULL DEFAULT false,
    statut            TEXT NOT NULL DEFAULT 'en_attente',
    motif_refus       TEXT,
    modere_par        UUID,
    modere_le         TIMESTAMPTZ,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_avis_uniq UNIQUE (etablissement_id, notice_id, auteur_user_id),
    CONSTRAINT ent_cdi_avis_texte_chk CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    CONSTRAINT ent_cdi_avis_statut_chk CHECK (statut IN ('en_attente', 'publie', 'refuse')),
    CONSTRAINT ent_cdi_avis_refus_chk CHECK (statut <> 'refuse' OR motif_refus IS NOT NULL),
    CONSTRAINT ent_cdi_avis_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_cdi_avis_statut_idx ON public.ent_cdi_avis (etablissement_id, statut);

CREATE TABLE IF NOT EXISTS public.ent_cdi_liste (
    id                     UUID PRIMARY KEY,
    etablissement_id       UUID NOT NULL,
    proprietaire_user_id   UUID NOT NULL,
    titre                  TEXT NOT NULL,
    cree_le                TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_liste_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_liste_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 100)
);
CREATE INDEX IF NOT EXISTS ent_cdi_liste_prop_idx ON public.ent_cdi_liste (etablissement_id, proprietaire_user_id);

CREATE TABLE IF NOT EXISTS public.ent_cdi_liste_notice (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    liste_id          UUID NOT NULL,
    notice_id         UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_liste_notice_uniq UNIQUE (etablissement_id, liste_id, notice_id),
    CONSTRAINT ent_cdi_liste_notice_liste_fkey FOREIGN KEY (etablissement_id, liste_id)
        REFERENCES public.ent_cdi_liste (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_cdi_liste_notice_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_suggestion (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    auteur_user_id    UUID NOT NULL,
    titre             TEXT NOT NULL,
    auteur_ouvrage    TEXT NOT NULL DEFAULT '',
    isbn              TEXT,
    motif             TEXT NOT NULL DEFAULT '',
    statut            TEXT NOT NULL DEFAULT 'recue',
    reponse           TEXT,
    repondu_par       UUID,
    repondu_le        TIMESTAMPTZ,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_suggestion_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_suggestion_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cdi_suggestion_statut_chk CHECK (statut IN ('recue', 'retenue', 'commandee', 'refusee'))
);
CREATE INDEX IF NOT EXISTS ent_cdi_suggestion_etab_idx ON public.ent_cdi_suggestion (etablissement_id, statut);

SELECT ent_rls_poser(ARRAY['ent_cdi_portail_reglage', 'ent_cdi_selection', 'ent_cdi_selection_notice', 'ent_cdi_avis',
    'ent_cdi_liste', 'ent_cdi_liste_notice', 'ent_cdi_suggestion']);

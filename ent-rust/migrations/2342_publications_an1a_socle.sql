-- 2342 — Socle 17 (annonces), lot AN1a : brique `publications` (modèle de données du §27, première tranche).
--
-- Rubriques, trames (référence globale), publications, versions (ajout seul), critères d'audience (en tables, jamais
-- en JSON : D-036), destinataires (audience résolue, datée), lectures, journal des actes (ajout seul).
-- Écarts assumés avec le §27, repris aux lots suivants : l'auteur est le COMPTE (`auteur_user_id`, la personne D-020
-- arrive avec la validation quatre yeux, AN2) ; les destinataires sont des comptes (`user_id`), car notifications et
-- lectures sont indexées par compte ; les types de critère se limitent à établissement, niveau, classe, groupe
-- (les autres élargissent la contrainte aux lots concernés).
-- Les FK vers les comptes sont RESTRICT (la preuve d'information survit à la fermeture d'un compte, PD-11).
-- Règle 38 : en fin de tableau MIGRATIONS ; les fonctions portent leur `search_path`.

-- Cibles des références composites.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pub_classe_cible_uq ON public.ent_classe (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_pub_niveau_cible_uq ON public.ent_niveau (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_pub_groupe_cible_uq ON public.ent_groupe (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_pub_annee_cible_uq ON public.ent_annee_scolaire (etablissement_id, id);

CREATE TABLE IF NOT EXISTS public.ent_pub_rubrique (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    code             TEXT NOT NULL,
    libelle          TEXT NOT NULL,
    ordre            SMALLINT NOT NULL DEFAULT 0,
    actif            BOOLEAN NOT NULL DEFAULT true,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_rubrique_code_chk CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    CONSTRAINT ent_pub_rubrique_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 80),
    CONSTRAINT ent_pub_rubrique_etab_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT ent_pub_rubrique_etab_id_uq UNIQUE (etablissement_id, id)
);

-- Trames fournies par ScolIA (référence globale, jamais réécrite par une restauration d'établissement).
CREATE TABLE IF NOT EXISTS public.ent_pub_trame (
    code    TEXT PRIMARY KEY,
    nature  TEXT NOT NULL,
    libelle TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT ent_pub_trame_nature_chk CHECK (nature IN
        ('annonce', 'actualite', 'lettre', 'campagne', 'avis_organisation', 'note_service', 'representants', 'partenaire'))
);

INSERT INTO public.ent_pub_trame (code, nature, libelle) VALUES
    ('annonce_simple',      'annonce',           'Annonce simple'),
    ('actualite_standard',  'actualite',         'Actualité de l''établissement'),
    ('lettre_standard',     'lettre',            'Lettre aux familles'),
    ('campagne_standard',   'campagne',          'Campagne d''information'),
    ('avis_organisation',   'avis_organisation', 'Avis d''organisation'),
    ('note_service',        'note_service',      'Note de service'),
    ('representants',       'representants',     'Information des représentants'),
    ('partenaire',          'partenaire',        'Information d''un partenaire')
ON CONFLICT (code) DO NOTHING;

CREATE TABLE IF NOT EXISTS public.ent_pub_publication (
    id                          UUID PRIMARY KEY,
    etablissement_id            UUID NOT NULL,
    nature                      TEXT NOT NULL,
    rubrique_id                 UUID,
    trame_code                  TEXT NOT NULL REFERENCES public.ent_pub_trame (code),
    auteur_user_id              UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    service_code                TEXT,
    statut                      TEXT NOT NULL DEFAULT 'brouillon',
    public_vise                 TEXT NOT NULL,
    importance                  TEXT NOT NULL DEFAULT 'normale',
    information_due             BOOLEAN NOT NULL DEFAULT false,
    justification_importance    TEXT,
    prise_connaissance_requise  BOOLEAN NOT NULL DEFAULT false,
    prise_connaissance_echeance DATE,
    epinglee_jusqu_au           DATE,
    programmee_le               TIMESTAMPTZ,
    version_courante            INTEGER NOT NULL DEFAULT 1,
    langue_source               TEXT NOT NULL DEFAULT 'fr',
    publiee_le                  TIMESTAMPTZ,
    publiee_par_user_id         UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    retiree_le                  TIMESTAMPTZ,
    retiree_par_user_id         UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    retrait_motif               TEXT,
    annee_scolaire_id           UUID NOT NULL,
    cree_le                     TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_publication_nature_chk CHECK (nature IN
        ('annonce', 'actualite', 'lettre', 'campagne', 'avis_organisation', 'note_service', 'representants', 'partenaire')),
    CONSTRAINT ent_pub_publication_statut_chk CHECK (statut IN
        ('brouillon', 'soumise', 'validee', 'renvoyee', 'programmee', 'publiee', 'expiree', 'retiree', 'archivee')),
    CONSTRAINT ent_pub_publication_public_chk CHECK (public_vise IN
        ('responsables', 'eleves', 'responsables_et_eleves', 'personnels')),
    CONSTRAINT ent_pub_publication_importance_chk CHECK (importance IN ('normale', 'importante')),
    CONSTRAINT ent_pub_publication_justif_chk CHECK (
        (importance = 'normale' AND justification_importance IS NULL)
        OR (importance = 'importante'
            AND COALESCE(char_length(btrim(justification_importance)) BETWEEN 1 AND 300, false))),
    CONSTRAINT ent_pub_publication_retrait_chk CHECK (
        (statut = 'retiree') = (retiree_le IS NOT NULL AND retiree_par_user_id IS NOT NULL
                                AND COALESCE(char_length(btrim(retrait_motif)) BETWEEN 1 AND 300, false))),
    CONSTRAINT ent_pub_publication_version_chk CHECK (version_courante >= 1),
    CONSTRAINT ent_pub_publication_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pub_publication_rubrique_fk FOREIGN KEY (etablissement_id, rubrique_id)
        REFERENCES public.ent_pub_rubrique (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_publication_annee_fk FOREIGN KEY (etablissement_id, annee_scolaire_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS ent_pub_publication_statut_idx
    ON public.ent_pub_publication (etablissement_id, statut, publiee_le DESC);
CREATE INDEX IF NOT EXISTS ent_pub_publication_auteur_idx
    ON public.ent_pub_publication (etablissement_id, auteur_user_id, cree_le DESC);

-- Versions : ajout seul (ce qui a été dit, tel que dit).
CREATE TABLE IF NOT EXISTS public.ent_pub_version (
    id                 UUID PRIMARY KEY,
    etablissement_id   UUID NOT NULL,
    publication_id     UUID NOT NULL,
    numero             INTEGER NOT NULL,
    titre              TEXT NOT NULL,
    chapeau            TEXT,
    corps              TEXT NOT NULL,
    empreinte          TEXT NOT NULL,
    type_correction    TEXT,
    motif              TEXT,
    cree_par_user_id   UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    cree_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_version_numero_chk CHECK (numero >= 1),
    CONSTRAINT ent_pub_version_titre_chk CHECK (char_length(titre) BETWEEN 1 AND 120),
    CONSTRAINT ent_pub_version_chapeau_chk CHECK (chapeau IS NULL OR char_length(chapeau) <= 300),
    CONSTRAINT ent_pub_version_corps_chk CHECK (char_length(corps) BETWEEN 1 AND 8000),
    CONSTRAINT ent_pub_version_empreinte_chk CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    CONSTRAINT ent_pub_version_correction_chk CHECK (type_correction IS NULL OR type_correction IN ('forme', 'fond')),
    CONSTRAINT ent_pub_version_pub_numero_uq UNIQUE (etablissement_id, publication_id, numero),
    CONSTRAINT ent_pub_version_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT
);

-- Critères d'audience : en lignes typées, jamais en JSON ; exactement la colonne attendue par le type.
CREATE TABLE IF NOT EXISTS public.ent_pub_audience_critere (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    sens             TEXT NOT NULL,
    type             TEXT NOT NULL,
    niveau_id        UUID,
    classe_id        UUID,
    groupe_id        UUID,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_critere_sens_chk CHECK (sens IN ('inclure', 'exclure')),
    CONSTRAINT ent_pub_critere_type_chk CHECK (type IN ('etablissement', 'niveau', 'classe', 'groupe')),
    CONSTRAINT ent_pub_critere_colonne_chk CHECK (
        (type = 'etablissement' AND niveau_id IS NULL AND classe_id IS NULL AND groupe_id IS NULL)
        OR (type = 'niveau'  AND niveau_id  IS NOT NULL AND classe_id IS NULL AND groupe_id IS NULL)
        OR (type = 'classe'  AND classe_id  IS NOT NULL AND niveau_id IS NULL AND groupe_id IS NULL)
        OR (type = 'groupe'  AND groupe_id  IS NOT NULL AND niveau_id IS NULL AND classe_id IS NULL)),
    CONSTRAINT ent_pub_critere_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_pub_critere_niveau_fk FOREIGN KEY (etablissement_id, niveau_id)
        REFERENCES public.ent_niveau (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_critere_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_critere_groupe_fk FOREIGN KEY (etablissement_id, groupe_id)
        REFERENCES public.ent_groupe (etablissement_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS ent_pub_critere_pub_idx
    ON public.ent_pub_audience_critere (etablissement_id, publication_id);

-- Audience résolue à la publication : qui doit être informé, pour quel enfant, depuis quand.
CREATE TABLE IF NOT EXISTS public.ent_pub_destinataire (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    user_id          UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    eleve_id         UUID,
    entree           TEXT NOT NULL DEFAULT 'publication',
    ajoute_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le        TIMESTAMPTZ,
    motif_retrait    TEXT,
    CONSTRAINT ent_pub_destinataire_entree_chk CHECK (entree IN ('publication', 'arrivee')),
    CONSTRAINT ent_pub_destinataire_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_destinataire_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX IF NOT EXISTS ent_pub_destinataire_uq
    ON public.ent_pub_destinataire (etablissement_id, publication_id, user_id,
                                    COALESCE(eleve_id, '00000000-0000-0000-0000-000000000000'::uuid));
CREATE INDEX IF NOT EXISTS ent_pub_destinataire_user_idx
    ON public.ent_pub_destinataire (etablissement_id, user_id, ajoute_le DESC) WHERE retire_le IS NULL;

-- Lectures : un jour, jamais une heure (le suivi ne devient pas un pistage).
CREATE TABLE IF NOT EXISTS public.ent_pub_lecture (
    etablissement_id     UUID NOT NULL,
    publication_id       UUID NOT NULL,
    user_id              UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    lu_le                DATE NOT NULL,
    pris_connaissance_le TIMESTAMPTZ,
    version_numero       INTEGER,
    PRIMARY KEY (etablissement_id, publication_id, user_id),
    CONSTRAINT ent_pub_lecture_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT
);

-- Journal des actes : ajout seul, colonnes texte (pas de JSON).
CREATE TABLE IF NOT EXISTS public.ent_pub_journal (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    acte             TEXT NOT NULL,
    acteur_user_id   UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    motif            TEXT,
    le               TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_journal_acte_chk CHECK (acte IN
        ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue')),
    CONSTRAINT ent_pub_journal_motif_chk CHECK (motif IS NULL OR char_length(motif) <= 300),
    CONSTRAINT ent_pub_journal_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS ent_pub_journal_pub_idx
    ON public.ent_pub_journal (etablissement_id, publication_id, le);

CREATE OR REPLACE FUNCTION public.ent_trg_pub_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul', TG_TABLE_NAME USING ERRCODE = 'check_violation';
END
$$;

DROP TRIGGER IF EXISTS ent_pub_version_ajout_seul ON public.ent_pub_version;
CREATE TRIGGER ent_pub_version_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_pub_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pub_ajout_seul();

DROP TRIGGER IF EXISTS ent_pub_journal_ajout_seul ON public.ent_pub_journal;
CREATE TRIGGER ent_pub_journal_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_pub_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pub_ajout_seul();

-- Une publication déjà diffusée ne change plus de nature, d'auteur ni d'année (corrections par versions, AN2).
CREATE OR REPLACE FUNCTION public.ent_trg_pub_publication_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id
       OR NEW.annee_scolaire_id IS DISTINCT FROM OLD.annee_scolaire_id
       OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id THEN
        RAISE EXCEPTION 'publication : nature, auteur et année ne changent pas' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.statut IN ('retiree', 'archivee') AND NEW.statut IS DISTINCT FROM OLD.statut THEN
        RAISE EXCEPTION 'publication : une publication retirée ou archivée ne change plus d''état'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_pub_publication_garde ON public.ent_pub_publication;
CREATE TRIGGER ent_pub_publication_garde
    BEFORE UPDATE ON public.ent_pub_publication
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pub_publication_garde();

SELECT ent_rls_poser(ARRAY[
    'ent_pub_rubrique', 'ent_pub_publication', 'ent_pub_version', 'ent_pub_audience_critere',
    'ent_pub_destinataire', 'ent_pub_lecture', 'ent_pub_journal'
]);

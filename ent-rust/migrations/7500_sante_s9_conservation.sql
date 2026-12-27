-- 7500 — Socle 34 santé, lot S9 « Conservation, destruction, dossier de liaison » (`34_SANTE.md` §10.14, §18, §30.3 ;
-- SAN-290, SAN-291 ; R-S25, R-S44). Aucune donnée de soins (N-2) : le lot S5 reste exclu.
--
-- 1. `ent_san_conservation` : durées par catégorie et par établissement (ajout seul, la dernière ligne vaut). Les
--    valeurs par défaut sont dans le code (§18 de la conception) ; `mois` NULL = jamais proposé à la destruction.
-- 2. `ent_san_gel` : gel du dossier d'un élève (contentieux, enquête…) : rien n'est détruit tant qu'il est posé.
-- 3. `ent_san_destruction` : journal des destructions, ajout seul, identifiants opaques, **aucun contenu de santé** ;
--    sans clé étrangère vers l'élève (il survit aux données détruites).
-- 4. `ent_san_destruction_objet` : objets du magasin à effacer (pièces), marqués une fois effacés.
-- 5. `ent_san_liaison` : trace d'un dossier de liaison préparé avec accord (le contenu n'est jamais conservé).
--
-- 6. `ent_san_destruction_cible` : identifiants des lignes que la destruction vise ; seules celles-là peuvent partir.
--
-- **ASSOUPLISSEMENT DE GARDES EXISTANTES, VOLONTAIRE** : les déclencheurs qui interdisaient tout `DELETE` sur les
-- tables de santé ne l'interdisent plus **lorsque la même transaction a d'abord inscrit une ligne au journal des
-- destructions** pour la catégorie de la table (et, si la table porte `eleve_id`, pour cet élève) **et désigné la
-- ligne** (ou sa ligne mère) dans `ent_san_destruction_cible`. `UPDATE` reste
-- gardé à l'identique ; les fonctions de garde ne sont pas modifiées. Hors de ce cas, tout `DELETE` reste refusé.
-- Additive et rejouable ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_san_conservation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN ('mouvements', 'urgences', 'accidents', 'pai', 'consignes',
        'inaptitudes', 'vaccination', 'dossier', 'crises', 'acces')),
    mois INTEGER CHECK (mois IS NULL OR mois BETWEEN 0 AND 600),
    fixe_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS ent_san_conservation_idx ON public.ent_san_conservation (etablissement_id, categorie, cree_le DESC);
DROP TRIGGER IF EXISTS ent_san_conservation_ajout_seul_trg ON public.ent_san_conservation;
CREATE TRIGGER ent_san_conservation_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_conservation
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_san_gel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (motif IN ('contentieux', 'enquete', 'deces', 'demande_famille', 'autre')),
    pose_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_le TIMESTAMPTZ,
    leve_par UUID,
    CONSTRAINT ent_san_gel_levee_chk CHECK ((leve_le IS NULL) = (leve_par IS NULL)),
    CONSTRAINT ent_san_gel_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_san_gel_actif_uniq ON public.ent_san_gel (etablissement_id, eleve_id)
    WHERE leve_le IS NULL;

CREATE OR REPLACE FUNCTION public.ent_san_gel_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_san_gel : suppression interdite (levée seulement)' USING ERRCODE = '23514';
    END IF;
    IF OLD.leve_le IS NOT NULL
       OR (NEW.id, NEW.etablissement_id, NEW.eleve_id, NEW.motif, NEW.pose_par, NEW.cree_le)
          IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.eleve_id, OLD.motif, OLD.pose_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'ent_san_gel : seule la levée s''écrit, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_san_gel_garde_trg ON public.ent_san_gel;
CREATE TRIGGER ent_san_gel_garde_trg BEFORE UPDATE OR DELETE ON public.ent_san_gel
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_gel_garde();

CREATE TABLE IF NOT EXISTS public.ent_san_destruction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    categorie TEXT NOT NULL CHECK (categorie IN ('mouvements', 'urgences', 'accidents', 'pai', 'consignes',
        'inaptitudes', 'vaccination', 'dossier', 'crises', 'acces')),
    eleve_id UUID,
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes > 0),
    -- Plus récente des dates de départ du délai parmi les lignes détruites, et durée appliquée.
    reference_max DATE NOT NULL,
    duree_mois INTEGER NOT NULL CHECK (duree_mois >= 0),
    confirme_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    xact XID8 NOT NULL DEFAULT pg_current_xact_id()
);
CREATE INDEX IF NOT EXISTS ent_san_destruction_idx ON public.ent_san_destruction (etablissement_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_san_destruction_xact_idx ON public.ent_san_destruction (etablissement_id, xact);
DROP TRIGGER IF EXISTS ent_san_destruction_ajout_seul_trg ON public.ent_san_destruction;
CREATE TRIGGER ent_san_destruction_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_destruction
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

-- La transaction en cours est posée par la base (jamais choisie par l'écrivain) ; un dossier gelé n'est pas détruit.
CREATE OR REPLACE FUNCTION public.ent_san_destruction_controle() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    NEW.xact := pg_current_xact_id();
    IF NEW.eleve_id IS NOT NULL AND EXISTS (SELECT 1 FROM public.ent_san_gel g
            WHERE g.etablissement_id = NEW.etablissement_id AND g.eleve_id = NEW.eleve_id AND g.leve_le IS NULL) THEN
        RAISE EXCEPTION 'ent_san_destruction : dossier gelé' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_san_destruction_controle_trg ON public.ent_san_destruction;
CREATE TRIGGER ent_san_destruction_controle_trg BEFORE INSERT ON public.ent_san_destruction
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_destruction_controle();

CREATE UNIQUE INDEX IF NOT EXISTS ent_san_destruction_etab_id_uniq ON public.ent_san_destruction (etablissement_id, id);

-- Les lignes visées par une destruction : ajoutées dans la transaction qui écrit le journal, jamais après.
CREATE TABLE IF NOT EXISTS public.ent_san_destruction_cible (
    destruction_id UUID NOT NULL,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cible_id UUID NOT NULL,
    PRIMARY KEY (destruction_id, cible_id),
    CONSTRAINT ent_san_destruction_cible_fk FOREIGN KEY (etablissement_id, destruction_id)
        REFERENCES public.ent_san_destruction (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_destruction_cible_idx ON public.ent_san_destruction_cible (etablissement_id, cible_id);
DROP TRIGGER IF EXISTS ent_san_destruction_cible_ajout_seul_trg ON public.ent_san_destruction_cible;
CREATE TRIGGER ent_san_destruction_cible_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_destruction_cible
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

-- La ligne d'un dossier gelé n'est jamais désignée, quel que soit l'élève inscrit au journal.
CREATE OR REPLACE FUNCTION public.ent_san_destruction_cible_controle() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM public.ent_san_destruction d WHERE d.etablissement_id = NEW.etablissement_id
                    AND d.id = NEW.destruction_id AND d.xact = pg_current_xact_id()) THEN
        RAISE EXCEPTION 'ent_san_destruction_cible : la destruction est close' USING ERRCODE = '23514';
    END IF;
    IF EXISTS (
        SELECT 1 FROM public.ent_san_gel g
         WHERE g.etablissement_id = NEW.etablissement_id AND g.leve_le IS NULL AND g.eleve_id IN (
            SELECT eleve_id FROM public.ent_san_mouvement WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_accident WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_pai WHERE id = NEW.cible_id
            UNION ALL SELECT p.eleve_id FROM public.ent_san_pai_version v
                        JOIN public.ent_san_pai p ON p.id = v.pai_id WHERE v.id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_consigne WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_inaptitude WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_vaccination_admission WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_crise_cas WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_eviction WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_san_acces WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_infirmerie_passage WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_pai_version_instantane WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_pai WHERE id = NEW.cible_id
            UNION ALL SELECT eleve_id FROM public.ent_fiche_sante WHERE id = NEW.cible_id)) THEN
        RAISE EXCEPTION 'ent_san_destruction_cible : dossier gelé' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_san_destruction_cible_controle_trg ON public.ent_san_destruction_cible;
CREATE TRIGGER ent_san_destruction_cible_controle_trg BEFORE INSERT ON public.ent_san_destruction_cible
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_destruction_cible_controle();

CREATE TABLE IF NOT EXISTS public.ent_san_destruction_objet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    cle_objet TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    supprime_le TIMESTAMPTZ,
    CONSTRAINT ent_san_destruction_objet_cle_chk CHECK (cle_objet LIKE etablissement_id::text || '/%')
);
CREATE INDEX IF NOT EXISTS ent_san_destruction_objet_idx ON public.ent_san_destruction_objet (etablissement_id)
    WHERE supprime_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_san_liaison (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    accord_de TEXT NOT NULL CHECK (accord_de IN ('titulaire', 'eleve_majeur')),
    personne_id UUID,
    accord_le DATE NOT NULL,
    destinataire TEXT NOT NULL CHECK (destinataire IN ('famille', 'infirmiere')),
    prepare_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_san_liaison_personne_chk CHECK ((accord_de = 'titulaire') = (personne_id IS NOT NULL)),
    CONSTRAINT ent_san_liaison_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_san_liaison_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_liaison_eleve_idx ON public.ent_san_liaison (etablissement_id, eleve_id);
DROP TRIGGER IF EXISTS ent_san_liaison_ajout_seul_trg ON public.ent_san_liaison;
CREATE TRIGGER ent_san_liaison_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_liaison
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

-- ─────────────── Autorisation de suppression : la transaction qui a écrit le journal ───────────────
DROP FUNCTION IF EXISTS public.ent_san_destruction_ouverte(UUID, TEXT[], UUID) CASCADE;
CREATE OR REPLACE FUNCTION public.ent_san_destruction_ouverte(p_etab UUID, p_categories TEXT[], p_eleve UUID, p_cible UUID)
RETURNS BOOLEAN
LANGUAGE sql VOLATILE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_san_destruction d
                     JOIN public.ent_san_destruction_cible c
                       ON c.etablissement_id = d.etablissement_id AND c.destruction_id = d.id AND c.cible_id = p_cible
                    WHERE d.etablissement_id = p_etab AND d.xact = pg_current_xact_id()
                      AND d.categorie = ANY (p_categories) AND (p_eleve IS NULL OR d.eleve_id = p_eleve))
$$;

-- Chaque garde « BEFORE UPDATE OR DELETE » est scindée : UPDATE inchangé ; DELETE refusé par la même fonction, sauf
-- destruction inscrite au journal dans la transaction.
DO $$
DECLARE
    g RECORD;
BEGIN
    FOR g IN SELECT * FROM (VALUES
        ('ent_san_mouvement', 'ent_san_mouvement_garde_trg', 'ent_san_mouvement_garde', 'mouvements,urgences', true, 'id'),
        ('ent_san_mouvement_correction', 'ent_san_mouvement_correction_ajout_seul_trg', 'ent_san_ajout_seul', 'mouvements,urgences', false, 'mouvement_id'),
        ('ent_san_mouvement_mesure', 'ent_san_mouvement_mesure_ajout_seul_trg', 'ent_san_ajout_seul', 'mouvements,urgences', false, 'mouvement_id'),
        ('ent_san_appel_famille', 'ent_san_appel_famille_ajout_seul_trg', 'ent_san_ajout_seul', 'mouvements,urgences', false, 'mouvement_id'),
        ('ent_san_remise', 'ent_san_remise_ajout_seul_trg', 'ent_san_ajout_seul', 'mouvements,urgences', true, 'mouvement_id'),
        ('ent_san_presentation_refusee', 'ent_san_presentation_refusee_ajout_seul_trg', 'ent_san_ajout_seul', 'mouvements,urgences', false, 'mouvement_id'),
        ('ent_san_consigne', 'ent_san_consigne_garde_trg', 'ent_san_consigne_garde', 'consignes', true, 'id'),
        ('ent_san_consigne_audience', 'ent_san_consigne_audience_ajout_seul_trg', 'ent_san_ajout_seul', 'consignes', false, 'consigne_id'),
        ('ent_san_pai', 'ent_san_pai_garde_trg', 'ent_san_pai_garde', 'pai', true, 'id'),
        ('ent_san_pai_version', 'ent_san_pai_version_garde_trg', 'ent_san_pai_version_garde', 'pai', false, 'pai_id'),
        ('ent_san_pai_version_consigne', 'ent_san_pai_version_consigne_ajout_seul_trg', 'ent_san_ajout_seul', 'pai', false, 'version_id'),
        ('ent_san_pai_signature', 'ent_san_pai_signature_ajout_seul_trg', 'ent_san_ajout_seul', 'pai', false, 'version_id'),
        ('ent_san_pai_opposition', 'ent_san_pai_opposition_garde_trg', 'ent_san_pai_opposition_garde', 'pai', false, 'version_id'),
        ('ent_san_pai_ordonnance', 'ent_san_pai_ordonnance_ajout_seul_trg', 'ent_san_ajout_seul', 'pai', false, 'pai_id'),
        ('ent_san_pai_reconduction', 'ent_san_pai_reconduction_garde_trg', 'ent_san_pai_reconduction_garde', 'pai', false, 'pai_id'),
        ('ent_san_pai_formation', 'ent_san_pai_formation_garde_trg', 'ent_san_pai_formation_garde', 'pai', false, 'pai_id'),
        ('ent_san_inaptitude', 'ent_san_inaptitude_garde_trg', 'ent_san_inaptitude_garde', 'inaptitudes', true, 'id'),
        ('ent_san_vaccination_admission', 'ent_san_vaccination_admission_ajout_seul_trg', 'ent_san_ajout_seul', 'vaccination', true, 'id'),
        ('ent_san_accident', 'ent_san_accident_ajout_seul_trg', 'ent_san_ajout_seul', 'accidents', true, 'id'),
        ('ent_san_crise_cas', 'ent_san_crise_cas_garde_trg', 'ent_san_crise_cas_garde', 'crises', true, 'id'),
        ('ent_san_crise_contacts', 'ent_san_crise_contacts_ajout_seul_trg', 'ent_san_ajout_seul', 'crises', false, 'cas_id'),
        ('ent_san_eviction', 'ent_san_eviction_garde_trg', 'ent_san_eviction_garde', 'crises', true, 'id'),
        ('ent_san_acces', 'ent_san_acces_garde_trg', 'ent_san_acces_garde', 'acces', true, 'id'),
        ('ent_infirmerie_passage_correction', 'ent_infirmerie_passage_correction_ajout_seul',
            'ent_trg_infirmerie_passage_correction_ajout_seul', 'dossier', false, 'passage_id'),
        ('ent_pai_version_instantane', 'ent_pai_version_instantane_ajout_seul',
            'ent_trg_pai_version_instantane_ajout_seul', 'dossier', false, 'id')
    ) AS v(tab, nom, fonction, categories, par_eleve, cible)
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', g.nom, g.tab);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.%I()',
                       g.nom, g.tab, g.fonction);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', g.nom || '_suppr', g.tab);
        EXECUTE format('CREATE TRIGGER %I BEFORE DELETE ON public.%I FOR EACH ROW WHEN (NOT public.ent_san_destruction_ouverte('
                       || 'OLD.etablissement_id, %L::text[], %s, OLD.%I)) EXECUTE FUNCTION public.%I()',
                       g.nom || '_suppr', g.tab, '{' || g.categories || '}',
                       CASE WHEN g.par_eleve THEN 'OLD.eleve_id' ELSE 'NULL::uuid' END, g.cible, g.fonction);
    END LOOP;
END $$;

-- Journal des accès : catégories du lot.
ALTER TABLE public.ent_san_acces DROP CONSTRAINT IF EXISTS ent_san_acces_categorie_check;
ALTER TABLE public.ent_san_acces ADD CONSTRAINT ent_san_acces_categorie_check CHECK (categorie IN ('fiche', 'fiche_pdf',
    'pai', 'pai_piece', 'pai_organisation', 'pai_a_reviser', 'passages', 'fiche_urgence', 'fiche_urgence_complete',
    'journal', 'configuration', 'dossier_dpo', 'registre', 'registre_export', 'mouvements', 'consignes',
    'consignes_export', 'trousses', 'crise', 'evictions', 'crise_contacts', 'vaccination', 'conservation',
    'liaison')) NOT VALID;

SELECT public.ent_rls_poser(ARRAY['ent_san_conservation', 'ent_san_gel', 'ent_san_destruction',
    'ent_san_destruction_objet', 'ent_san_destruction_cible', 'ent_san_liaison']);

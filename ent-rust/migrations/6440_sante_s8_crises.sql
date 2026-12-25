-- 6440 — Socle 34 santé, lot S8 « Crises sanitaires et évictions » (`34_SANTE.md` §10.13, §14.13 ; SAN-280 à SAN-286 ;
-- CS-40 à CS-42). Réserve 6410–6489 du socle 34, au-dessus de 6434.
--
-- 1. `ent_san_crise` : situation sanitaire déclarée (épidémie, cas grave, canicule, intoxication alimentaire) ; ouverte
--    puis close une fois, avec un bilan agrégé figé (SAN-280, SAN-286). Une seule situation ouverte par nature.
-- 2. `ent_san_crise_cas` : un cas (élève) d'une situation, niveau de gravité, cas index ; seule la guérison s'écrit,
--    une fois (SAN-281). Jamais lu hors du cercle de soins : la direction ne voit que des décomptes.
-- 3. `ent_san_eviction` : éviction (arrêté de 1989) d'un élève, durée, retour conditionné à un certificat ou non ;
--    l'appel reçoit une dispense de présence **sans cause** (SAN-283, CS-42). Seul le retour s'écrit, une fois.
-- 4. `ent_san_crise_contacts` : trace d'un export de contacts demandé par l'ARS (référence, nombre, auteur) ; ajout
--    seul ; la liste elle-même n'est jamais conservée (SAN-282, CS-41).
-- 5. Journal des accès : catégories `crise`, `evictions`, `crise_contacts`.
-- Aucun texte libre médical : codes et décomptes seulement. Additive et rejouable ; fonctions à `search_path` fixé,
-- relations `public.` ; RLS par `ent_rls_poser`.

-- ─────────────────────────── 1. Situations sanitaires ───────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_san_crise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('epidemie', 'cas_grave', 'canicule', 'intoxication_alimentaire', 'autre')),
    debut DATE NOT NULL,
    ouverte_par UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    close_le TIMESTAMPTZ,
    close_par UUID,
    -- Bilan agrégé figé à la clôture (jamais un nom).
    bilan_cas INTEGER CHECK (bilan_cas IS NULL OR bilan_cas >= 0),
    bilan_graves INTEGER CHECK (bilan_graves IS NULL OR bilan_graves >= 0),
    bilan_evictions INTEGER CHECK (bilan_evictions IS NULL OR bilan_evictions >= 0),
    bilan_exports INTEGER CHECK (bilan_exports IS NULL OR bilan_exports >= 0),
    CONSTRAINT ent_san_crise_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_san_crise_clos_chk CHECK ((close_le IS NULL) = (close_par IS NULL)
        AND (close_le IS NULL) = (bilan_cas IS NULL) AND (close_le IS NULL) = (bilan_graves IS NULL)
        AND (close_le IS NULL) = (bilan_evictions IS NULL) AND (close_le IS NULL) = (bilan_exports IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_san_crise_ouverte_uniq ON public.ent_san_crise (etablissement_id, nature)
    WHERE close_le IS NULL;

CREATE OR REPLACE FUNCTION public.ent_san_crise_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_san_crise : suppression interdite (clôture seulement)' USING ERRCODE = '23514';
    END IF;
    IF OLD.close_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.debut IS DISTINCT FROM OLD.debut
       OR NEW.ouverte_par IS DISTINCT FROM OLD.ouverte_par OR NEW.ouverte_le IS DISTINCT FROM OLD.ouverte_le THEN
        RAISE EXCEPTION 'ent_san_crise : seule la clôture s''écrit, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_san_crise_garde_trg ON public.ent_san_crise;
CREATE TRIGGER ent_san_crise_garde_trg BEFORE UPDATE OR DELETE ON public.ent_san_crise
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_crise_garde();

-- ─────────────────────────── 2. Cas d'une situation ───────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_san_crise_cas (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    crise_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    debut DATE NOT NULL,
    niveau TEXT NOT NULL CHECK (niveau IN ('leger', 'modere', 'grave')),
    cas_index BOOLEAN NOT NULL DEFAULT false,
    enregistre_par UUID NOT NULL,
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    gueri_le DATE,
    gueri_par UUID,
    CONSTRAINT ent_san_crise_cas_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_san_crise_cas_uniq UNIQUE (etablissement_id, crise_id, eleve_id),
    CONSTRAINT ent_san_crise_cas_gueri_chk CHECK ((gueri_le IS NULL) = (gueri_par IS NULL)
        AND (gueri_le IS NULL OR gueri_le >= debut)),
    CONSTRAINT ent_san_crise_cas_crise_fk FOREIGN KEY (etablissement_id, crise_id)
        REFERENCES public.ent_san_crise (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_san_crise_cas_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_crise_cas_eleve_idx ON public.ent_san_crise_cas (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.ent_san_crise_cas_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_san_crise_cas : suppression interdite (guérison datée seulement)' USING ERRCODE = '23514';
    END IF;
    IF OLD.gueri_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.crise_id IS DISTINCT FROM OLD.crise_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.niveau IS DISTINCT FROM OLD.niveau
       OR NEW.cas_index IS DISTINCT FROM OLD.cas_index OR NEW.enregistre_par IS DISTINCT FROM OLD.enregistre_par
       OR NEW.enregistre_le IS DISTINCT FROM OLD.enregistre_le THEN
        RAISE EXCEPTION 'ent_san_crise_cas : seule la guérison s''écrit, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_san_crise_cas_garde_trg ON public.ent_san_crise_cas;
CREATE TRIGGER ent_san_crise_cas_garde_trg BEFORE UPDATE OR DELETE ON public.ent_san_crise_cas
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_crise_cas_garde();

-- ─────────────────────────── 3. Évictions ───────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_san_eviction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    crise_id UUID,
    -- Cause (liste fermée) : lue du cercle de soins seulement ; ni l'appel, ni la famille, ni la vie scolaire ne la voient.
    cause TEXT NOT NULL CHECK (cause IN ('gale', 'pediculose', 'varicelle', 'coqueluche', 'meningite', 'gastro_enterite',
        'rougeole', 'scarlatine', 'impetigo', 'teigne', 'grippe', 'autre')),
    debut DATE NOT NULL,
    fin_prevue DATE,
    certificat_requis BOOLEAN NOT NULL DEFAULT false,
    -- Situation publiée à l'appel (dispense de présence, sans cause) : référence souple, sans lien visible.
    situation_id UUID,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retour_le DATE,
    retour_par UUID,
    certificat_depose BOOLEAN,
    CONSTRAINT ent_san_eviction_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_san_eviction_dates_chk CHECK (fin_prevue IS NULL OR fin_prevue >= debut),
    CONSTRAINT ent_san_eviction_retour_chk CHECK ((retour_le IS NULL) = (retour_par IS NULL)
        AND (retour_le IS NULL) = (certificat_depose IS NULL)
        AND (retour_le IS NULL OR retour_le >= debut)
        AND (retour_le IS NULL OR NOT certificat_requis OR certificat_depose)),
    CONSTRAINT ent_san_eviction_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_san_eviction_crise_fk FOREIGN KEY (etablissement_id, crise_id)
        REFERENCES public.ent_san_crise (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule éviction ouverte par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_san_eviction_ouverte_uniq ON public.ent_san_eviction (etablissement_id, eleve_id)
    WHERE retour_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_san_eviction_crise_idx ON public.ent_san_eviction (etablissement_id, crise_id)
    WHERE crise_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_san_eviction_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_san_eviction : suppression interdite (retour daté seulement)' USING ERRCODE = '23514';
    END IF;
    IF OLD.retour_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.crise_id IS DISTINCT FROM OLD.crise_id
       OR NEW.cause IS DISTINCT FROM OLD.cause OR NEW.debut IS DISTINCT FROM OLD.debut
       OR NEW.certificat_requis IS DISTINCT FROM OLD.certificat_requis
       OR NEW.situation_id IS DISTINCT FROM OLD.situation_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_san_eviction : seuls la fin prévue et le retour s''écrivent, le retour une fois'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_san_eviction_garde_trg ON public.ent_san_eviction;
CREATE TRIGGER ent_san_eviction_garde_trg BEFORE UPDATE OR DELETE ON public.ent_san_eviction
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_eviction_garde();

-- ─────────────────────────── 4. Exports de contacts pour l'ARS ───────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_san_crise_contacts (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    crise_id UUID NOT NULL,
    cas_id UUID NOT NULL,
    -- Référence de la demande de l'ARS : texte court sans retour à la ligne.
    reference TEXT NOT NULL CHECK (length(btrim(reference)) BETWEEN 3 AND 60 AND reference !~ '[\r\n]'),
    fenetre_jours INTEGER NOT NULL CHECK (fenetre_jours BETWEEN 1 AND 30),
    nb_contacts INTEGER NOT NULL CHECK (nb_contacts >= 0),
    produit_par UUID NOT NULL,
    produit_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_san_crise_contacts_crise_fk FOREIGN KEY (etablissement_id, crise_id)
        REFERENCES public.ent_san_crise (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_san_crise_contacts_cas_fk FOREIGN KEY (etablissement_id, cas_id)
        REFERENCES public.ent_san_crise_cas (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_crise_contacts_idx ON public.ent_san_crise_contacts (etablissement_id, crise_id);
DROP TRIGGER IF EXISTS ent_san_crise_contacts_ajout_seul_trg ON public.ent_san_crise_contacts;
CREATE TRIGGER ent_san_crise_contacts_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_crise_contacts
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

-- ─────────────────────────── 5. Journal des accès : catégories du lot ───────────────────────────
ALTER TABLE public.ent_san_acces DROP CONSTRAINT IF EXISTS ent_san_acces_categorie_check;
ALTER TABLE public.ent_san_acces ADD CONSTRAINT ent_san_acces_categorie_check CHECK (categorie IN ('fiche', 'fiche_pdf',
    'pai', 'pai_piece', 'pai_organisation', 'pai_a_reviser', 'passages', 'fiche_urgence', 'fiche_urgence_complete',
    'journal', 'configuration', 'dossier_dpo', 'registre', 'registre_export', 'mouvements', 'consignes',
    'consignes_export', 'trousses', 'crise', 'evictions', 'crise_contacts')) NOT VALID;

SELECT public.ent_rls_poser(ARRAY['ent_san_crise', 'ent_san_crise_cas', 'ent_san_eviction', 'ent_san_crise_contacts']);

-- 2964 — Socle 48 (comptabilité), lot CG1 : écritures et leurs lignes, avec la garde d'immuabilité en base
-- (`48_COMPTABILITE.md` §9, R-CG8 à R-CG13, R-CG23 ; D-048). Une écriture naît en brouillard ; sa validation exige l'équilibre
-- (somme des débits = somme des crédits, au moins deux lignes), une période ouverte de l'exercice, une pièce (sauf à-nouveaux et
-- contrepassation), attribue un numéro continu et une empreinte chaînée ; une écriture validée ne change plus jamais (UPDATE et
-- DELETE refusés), sa seule évolution étant le lettrage de ses lignes. Montants en centimes (R-CG5). Aucune colonne JSON ni
-- tableau (D-036). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_ecriture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    journal_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillard' CHECK (etat IN ('brouillard', 'validee')),
    numero BIGINT CHECK (numero IS NULL OR numero >= 1),
    date_ecriture DATE NOT NULL,
    date_piece DATE,
    piece_ref TEXT CHECK (piece_ref IS NULL OR length(btrim(piece_ref)) BETWEEN 1 AND 120),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    -- Fait d'origine (R-CG1) : idempotence par (type, identifiant, version). Absent pour une opération diverse saisie.
    origine_type TEXT CHECK (origine_type IS NULL OR origine_type ~ '^[a-z0-9_]{3,60}$'),
    origine_id UUID,
    origine_version INT CHECK (origine_version IS NULL OR origine_version >= 1),
    schema_id UUID,
    saisie_manuelle BOOLEAN NOT NULL DEFAULT false,
    -- Contrepassation : pointe l'écriture corrigée (R-CG11).
    contrepasse_ecriture_id UUID,
    -- Mode parallèle de l'année de doublon (R-CG35).
    parallele BOOLEAN NOT NULL DEFAULT false,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_le TIMESTAMPTZ,
    valide_par_user_id UUID REFERENCES public.ent_user (id),
    empreinte TEXT CHECK (empreinte IS NULL OR empreinte ~ '^[0-9a-f]{64}$'),
    empreinte_precedente TEXT CHECK (empreinte_precedente IS NULL OR empreinte_precedente ~ '^[0-9a-f]{64}$'),
    CONSTRAINT ent_cg_ecriture_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_ecriture_numero_uq UNIQUE (etablissement_id, journal_id, exercice_id, numero),
    CONSTRAINT ent_cg_ecriture_origine_uq UNIQUE (etablissement_id, origine_type, origine_id, origine_version),
    CONSTRAINT ent_cg_ecriture_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_journal_fk FOREIGN KEY (etablissement_id, journal_id)
        REFERENCES public.ent_cg_journal (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_schema_fk FOREIGN KEY (etablissement_id, schema_id)
        REFERENCES public.ent_cg_schema (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_contrepasse_fk FOREIGN KEY (etablissement_id, contrepasse_ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_validee_chk CHECK (
        (etat = 'validee') = (numero IS NOT NULL AND valide_le IS NOT NULL AND valide_par_user_id IS NOT NULL AND empreinte IS NOT NULL)),
    CONSTRAINT ent_cg_ecriture_origine_chk CHECK (
        (origine_type IS NULL) = (origine_id IS NULL) AND (origine_type IS NULL) = (origine_version IS NULL)),
    -- Une écriture d'origine automatique n'est pas une saisie manuelle (R-CG9).
    CONSTRAINT ent_cg_ecriture_manuelle_chk CHECK (NOT saisie_manuelle OR origine_type IS NULL),
    CONSTRAINT ent_cg_ecriture_contrepasse_soi_chk CHECK (contrepasse_ecriture_id IS NULL OR contrepasse_ecriture_id <> id)
);
-- Une écriture ne se contrepasse qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_ecriture_contrepasse_uq ON public.ent_cg_ecriture (etablissement_id, contrepasse_ecriture_id)
    WHERE contrepasse_ecriture_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_cg_ecriture_journal_idx ON public.ent_cg_ecriture (etablissement_id, journal_id, exercice_id, numero);
CREATE INDEX IF NOT EXISTS ent_cg_ecriture_date_idx ON public.ent_cg_ecriture (etablissement_id, exercice_id, date_ecriture);

CREATE TABLE IF NOT EXISTS public.ent_cg_ecriture_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ecriture_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre >= 1),
    compte_id UUID NOT NULL,
    tiers_id UUID,
    libelle TEXT CHECK (libelle IS NULL OR length(btrim(libelle)) BETWEEN 1 AND 200),
    debit_centimes BIGINT NOT NULL DEFAULT 0 CHECK (debit_centimes >= 0),
    credit_centimes BIGINT NOT NULL DEFAULT 0 CHECK (credit_centimes >= 0),
    lettrage_code TEXT CHECK (lettrage_code IS NULL OR lettrage_code ~ '^[A-Z0-9]{1,12}$'),
    lettre_le TIMESTAMPTZ,
    echeance DATE,
    CONSTRAINT ent_cg_ecriture_ligne_ordre_uq UNIQUE (etablissement_id, ecriture_id, ordre),
    CONSTRAINT ent_cg_ecriture_ligne_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_ligne_tiers_fk FOREIGN KEY (etablissement_id, tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_ligne_sens_chk CHECK ((debit_centimes = 0 OR credit_centimes = 0) AND debit_centimes + credit_centimes > 0),
    CONSTRAINT ent_cg_ecriture_ligne_lettrage_chk CHECK ((lettrage_code IS NULL) = (lettre_le IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_ecriture_ligne_compte_idx ON public.ent_cg_ecriture_ligne (etablissement_id, compte_id);
CREATE INDEX IF NOT EXISTS ent_cg_ecriture_ligne_tiers_idx ON public.ent_cg_ecriture_ligne (etablissement_id, tiers_id) WHERE tiers_id IS NOT NULL;

-- ───────────────────────── Gardes de la ligne ─────────────────────────
-- À l'insertion : écriture en brouillard seulement ; compte actif de la même entité ; un compte collectif porte un tiers dont
-- c'est le compte ; un tiers « famille » n'est jamais sur une opération diverse saisie (R-CG12).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_ligne_insert() RETURNS trigger AS $$
DECLARE
    v_etat TEXT;
    v_manuelle BOOLEAN;
    v_entite UUID;
    v_compte RECORD;
    v_tiers RECORD;
BEGIN
    SELECT etat, saisie_manuelle, entite_id INTO v_etat, v_manuelle, v_entite
      FROM public.ent_cg_ecriture WHERE etablissement_id = NEW.etablissement_id AND id = NEW.ecriture_id;
    IF v_etat <> 'brouillard' THEN
        RAISE EXCEPTION 'écriture validée : aucune ligne ne s''ajoute';
    END IF;
    SELECT actif, nature, entite_id INTO v_compte FROM public.ent_cg_compte
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.compte_id;
    IF v_compte.entite_id <> v_entite THEN
        RAISE EXCEPTION 'ligne comptable : compte d''une autre entité';
    END IF;
    IF NOT v_compte.actif THEN
        RAISE EXCEPTION 'ligne comptable : compte inactif';
    END IF;
    IF NEW.tiers_id IS NULL AND v_compte.nature = 'tiers_collectif' THEN
        RAISE EXCEPTION 'ligne comptable : un compte collectif porte un tiers';
    END IF;
    IF NEW.tiers_id IS NOT NULL THEN
        SELECT entite_id, compte_collectif_id, type INTO v_tiers FROM public.ent_cg_tiers
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.tiers_id;
        IF v_tiers.entite_id <> v_entite OR v_tiers.compte_collectif_id <> NEW.compte_id THEN
            RAISE EXCEPTION 'ligne comptable : le tiers ne relève pas de ce compte';
        END IF;
        IF v_manuelle AND v_tiers.type = 'famille' THEN
            RAISE EXCEPTION 'opération diverse refusée sur un tiers famille (R-CG12 : avoir du socle 24 ou opération du socle 25)';
        END IF;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_ligne_insert ON public.ent_cg_ecriture_ligne;
CREATE TRIGGER ent_cg_ligne_insert BEFORE INSERT ON public.ent_cg_ecriture_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ligne_insert();

-- Modification et suppression : brouillard seulement ; sur une écriture validée, seul le lettrage évolue (CG9).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_ligne_fige() RETURNS trigger AS $$
DECLARE
    v_etat TEXT;
BEGIN
    SELECT etat INTO v_etat FROM public.ent_cg_ecriture WHERE etablissement_id = OLD.etablissement_id AND id = OLD.ecriture_id;
    IF v_etat = 'validee' THEN
        IF TG_OP = 'DELETE' THEN
            RAISE EXCEPTION 'écriture validée : ligne immuable (contrepasser)';
        END IF;
        IF NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.ecriture_id IS DISTINCT FROM OLD.ecriture_id
           OR NEW.ordre IS DISTINCT FROM OLD.ordre OR NEW.compte_id IS DISTINCT FROM OLD.compte_id
           OR NEW.tiers_id IS DISTINCT FROM OLD.tiers_id OR NEW.libelle IS DISTINCT FROM OLD.libelle
           OR NEW.debit_centimes IS DISTINCT FROM OLD.debit_centimes OR NEW.credit_centimes IS DISTINCT FROM OLD.credit_centimes
           OR NEW.echeance IS DISTINCT FROM OLD.echeance THEN
            RAISE EXCEPTION 'écriture validée : ligne immuable (contrepasser)';
        END IF;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_ligne_fige ON public.ent_cg_ecriture_ligne;
CREATE TRIGGER ent_cg_ligne_fige BEFORE UPDATE OR DELETE ON public.ent_cg_ecriture_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ligne_fige();

-- ───────────────────────── Gardes de l'écriture ─────────────────────────
CREATE OR REPLACE FUNCTION public.ent_trg_cg_ecriture_insert() RETURNS trigger AS $$
DECLARE
    v_ex RECORD;
    v_jr RECORD;
BEGIN
    IF NEW.etat <> 'brouillard' THEN
        RAISE EXCEPTION 'écriture comptable : elle naît en brouillard';
    END IF;
    SELECT entite_id, du, au, etat INTO v_ex FROM public.ent_cg_exercice WHERE etablissement_id = NEW.etablissement_id AND id = NEW.exercice_id;
    SELECT entite_id INTO v_jr FROM public.ent_cg_journal WHERE etablissement_id = NEW.etablissement_id AND id = NEW.journal_id;
    IF v_ex.entite_id <> NEW.entite_id OR v_jr.entite_id <> NEW.entite_id THEN
        RAISE EXCEPTION 'écriture comptable : exercice et journal de la même entité';
    END IF;
    IF NEW.date_ecriture < v_ex.du OR NEW.date_ecriture > v_ex.au THEN
        RAISE EXCEPTION 'écriture comptable : date hors de l''exercice';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_ecriture_insert ON public.ent_cg_ecriture;
CREATE TRIGGER ent_cg_ecriture_insert BEFORE INSERT ON public.ent_cg_ecriture
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ecriture_insert();

CREATE OR REPLACE FUNCTION public.ent_trg_cg_ecriture_maj() RETURNS trigger AS $$
DECLARE
    v_debit BIGINT;
    v_credit BIGINT;
    v_nb INT;
    v_ex_etat TEXT;
    v_periode_etat TEXT;
    v_jtype TEXT;
    v_famille BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat = 'validee' THEN
            RAISE EXCEPTION 'écriture validée : suppression interdite (contrepasser)';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.etat = 'validee' THEN
        RAISE EXCEPTION 'écriture validée : immuable (contrepasser)';
    END IF;
    -- Brouillard : l'identité et l'origine ne changent pas ; seul le recalcul (service) modifie date, libellé, pièce, lignes.
    IF NEW.etablissement_id <> OLD.etablissement_id OR NEW.entite_id <> OLD.entite_id OR NEW.exercice_id <> OLD.exercice_id
       OR NEW.journal_id <> OLD.journal_id OR NEW.origine_type IS DISTINCT FROM OLD.origine_type
       OR NEW.origine_id IS DISTINCT FROM OLD.origine_id OR NEW.origine_version IS DISTINCT FROM OLD.origine_version
       OR NEW.saisie_manuelle <> OLD.saisie_manuelle OR NEW.contrepasse_ecriture_id IS DISTINCT FROM OLD.contrepasse_ecriture_id THEN
        RAISE EXCEPTION 'écriture en brouillard : identité et origine immuables';
    END IF;
    IF NEW.etat = 'validee' THEN
        SELECT COALESCE(sum(debit_centimes), 0), COALESCE(sum(credit_centimes), 0), count(*) INTO v_debit, v_credit, v_nb
          FROM public.ent_cg_ecriture_ligne WHERE etablissement_id = NEW.etablissement_id AND ecriture_id = NEW.id;
        IF v_nb < 2 OR v_debit <> v_credit OR v_debit = 0 THEN
            RAISE EXCEPTION 'écriture déséquilibrée : débit %, crédit %, % lignes', v_debit, v_credit, v_nb;
        END IF;
        SELECT etat INTO v_ex_etat FROM public.ent_cg_exercice WHERE etablissement_id = NEW.etablissement_id AND id = NEW.exercice_id;
        IF v_ex_etat = 'clos' THEN
            RAISE EXCEPTION 'exercice clos : aucune écriture';
        END IF;
        SELECT etat INTO v_periode_etat FROM public.ent_cg_periode
         WHERE etablissement_id = NEW.etablissement_id AND exercice_id = NEW.exercice_id
           AND NEW.date_ecriture BETWEEN debut AND fin;
        IF v_periode_etat IS NULL OR v_periode_etat <> 'ouverte' THEN
            RAISE EXCEPTION 'période comptable close ou inexistante : aucune écriture (R-CG8)';
        END IF;
        SELECT type INTO v_jtype FROM public.ent_cg_journal WHERE etablissement_id = NEW.etablissement_id AND id = NEW.journal_id;
        -- R-CG13 : une pièce, sauf à-nouveaux et contrepassation (qui pointe l'écriture corrigée).
        IF NEW.piece_ref IS NULL AND v_jtype <> 'a_nouveaux' AND NEW.contrepasse_ecriture_id IS NULL THEN
            RAISE EXCEPTION 'écriture sans pièce refusée (R-CG13)';
        END IF;
        IF NEW.saisie_manuelle THEN
            SELECT EXISTS (SELECT 1 FROM public.ent_cg_ecriture_ligne l JOIN public.ent_cg_tiers t
                             ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id
                            WHERE l.etablissement_id = NEW.etablissement_id AND l.ecriture_id = NEW.id AND t.type = 'famille')
              INTO v_famille;
            IF v_famille THEN
                RAISE EXCEPTION 'opération diverse refusée sur un tiers famille (R-CG12)';
            END IF;
        END IF;
    ELSIF NEW.numero IS NOT NULL OR NEW.empreinte IS NOT NULL THEN
        RAISE EXCEPTION 'écriture en brouillard : pas de numéro ni d''empreinte';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_ecriture_maj ON public.ent_cg_ecriture;
CREATE TRIGGER ent_cg_ecriture_maj BEFORE UPDATE OR DELETE ON public.ent_cg_ecriture
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ecriture_maj();

SELECT ent_rls_poser(ARRAY['ent_cg_ecriture', 'ent_cg_ecriture_ligne']);

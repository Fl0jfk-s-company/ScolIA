-- 5500 — Socle 25 (paiements), lot P1a « caisses » (`25_PAIEMENTS.md` §8, §15.5, §21 ; PAY-158, PAY-159, PAY-161,
-- PAY-166 ; CF-61, CF-62 ; R-P18).
--
-- Une **caisse** est un lieu où l'on tient de l'argent liquide (une caisse par lieu, un voyage peut avoir la sienne,
-- temporaire). Elle s'utilise par **sessions** : ouverture (le fond est le comptage de la clôture précédente),
-- mouvements en ajout seul, clôture avec comptage par coupures, écart motivé, second comptage au-delà d'un seuil
-- (S-170, défaut 500 €). Un mouvement se corrige par **contre-passation**, jamais par modification ni suppression.
-- Les espèces d'un règlement entrent en caisse par un mouvement `encaissement` rattaché à ce règlement (un seul).
--
-- * Aucun JSON métier (D-036) : le comptage est un ensemble de lignes (coupure, quantité).
-- * Aucun `ON DELETE CASCADE` ; clés composites par établissement ; RLS par `ent_rls_poser`.
-- * Additive et rejouable ; fonctions à `search_path` fixé.

-- Clé composite d'appui pour rattacher un mouvement à un règlement du même établissement.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_reglement_etab_id_uq ON public.ent_fin_reglement (etablissement_id, id);

CREATE TABLE IF NOT EXISTS public.ent_fin_caisse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    lieu TEXT CHECK (lieu IS NULL OR length(btrim(lieu)) BETWEEN 1 AND 80),
    nature TEXT NOT NULL DEFAULT 'permanente' CHECK (nature IN ('permanente', 'temporaire')),
    etat TEXT NOT NULL DEFAULT 'active' CHECK (etat IN ('active', 'archivee')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    archivee_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_caisse_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_etat_chk CHECK ((etat = 'archivee') = (archivee_le IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_caisse_libelle_uq
    ON public.ent_fin_caisse (etablissement_id, lower(btrim(libelle))) WHERE etat = 'active';

CREATE TABLE IF NOT EXISTS public.ent_fin_caisse_session (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    caisse_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'ouverte' CHECK (statut IN ('ouverte', 'close')),
    fond_ouverture_centimes BIGINT NOT NULL CHECK (fond_ouverture_centimes >= 0),
    ouverte_par UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    close_par UUID,
    close_le TIMESTAMPTZ,
    theorique_centimes BIGINT,
    compte_centimes BIGINT CHECK (compte_centimes IS NULL OR compte_centimes >= 0),
    ecart_centimes BIGINT,
    motif_ecart TEXT CHECK (motif_ecart IS NULL OR length(btrim(motif_ecart)) BETWEEN 3 AND 300),
    double_comptage BOOLEAN,
    CONSTRAINT ent_fin_caisse_session_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_session_caisse_fk FOREIGN KEY (etablissement_id, caisse_id)
        REFERENCES public.ent_fin_caisse (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_session_etapes_chk CHECK (
        (statut = 'ouverte' AND close_le IS NULL AND close_par IS NULL AND theorique_centimes IS NULL
            AND compte_centimes IS NULL AND ecart_centimes IS NULL AND double_comptage IS NULL)
        OR (statut = 'close' AND close_le IS NOT NULL AND close_par IS NOT NULL AND theorique_centimes IS NOT NULL
            AND compte_centimes IS NOT NULL AND ecart_centimes IS NOT NULL AND double_comptage IS NOT NULL
            AND ecart_centimes = compte_centimes - theorique_centimes
            AND (ecart_centimes = 0 OR motif_ecart IS NOT NULL)))
);
-- Une seule session ouverte par caisse.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_caisse_session_ouverte_uq
    ON public.ent_fin_caisse_session (etablissement_id, caisse_id) WHERE statut = 'ouverte';
CREATE INDEX IF NOT EXISTS ent_fin_caisse_session_caisse_idx
    ON public.ent_fin_caisse_session (etablissement_id, caisse_id, ouverte_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_fin_caisse_mouvement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('encaissement', 'apport', 'retrait', 'remise_banque', 'contre_passation')),
    -- Signé : + entre en caisse, − en sort.
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0 AND abs(montant_centimes) <= 100000000),
    reglement_id UUID,
    contre_passe_id UUID,
    -- Numéro du bordereau de remise d'espèces (PAY-161).
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 40),
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 3 AND 300),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_caisse_mouvement_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_mouvement_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_fin_caisse_session (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_mouvement_reglement_fk FOREIGN KEY (etablissement_id, reglement_id)
        REFERENCES public.ent_fin_reglement (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_mouvement_contre_fk FOREIGN KEY (etablissement_id, contre_passe_id)
        REFERENCES public.ent_fin_caisse_mouvement (etablissement_id, id),
    CONSTRAINT ent_fin_caisse_mouvement_forme_chk CHECK (
        (nature = 'encaissement' AND montant_centimes > 0 AND reglement_id IS NOT NULL AND contre_passe_id IS NULL)
        OR (nature = 'apport' AND montant_centimes > 0 AND reglement_id IS NULL AND contre_passe_id IS NULL
            AND motif IS NOT NULL)
        OR (nature = 'retrait' AND montant_centimes < 0 AND reglement_id IS NULL AND contre_passe_id IS NULL
            AND motif IS NOT NULL)
        OR (nature = 'remise_banque' AND montant_centimes < 0 AND reglement_id IS NULL AND contre_passe_id IS NULL
            AND reference IS NOT NULL)
        OR (nature = 'contre_passation' AND contre_passe_id IS NOT NULL AND reglement_id IS NULL AND motif IS NOT NULL))
);
-- Un règlement n'entre en caisse qu'une fois ; un mouvement n'est contre-passé qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_caisse_mouvement_reglement_uq
    ON public.ent_fin_caisse_mouvement (etablissement_id, reglement_id) WHERE nature = 'encaissement';
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_caisse_mouvement_contre_uq
    ON public.ent_fin_caisse_mouvement (etablissement_id, contre_passe_id) WHERE contre_passe_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_fin_caisse_mouvement_session_idx
    ON public.ent_fin_caisse_mouvement (etablissement_id, session_id, cree_le, id);

-- Comptage de clôture : une ligne par coupure et par comptage (1 = premier, 2 = second).
CREATE TABLE IF NOT EXISTS public.ent_fin_caisse_comptage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    comptage SMALLINT NOT NULL CHECK (comptage IN (1, 2)),
    coupure_centimes INTEGER NOT NULL CHECK (coupure_centimes IN
        (1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000)),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 0 AND 100000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_caisse_comptage_uq UNIQUE (etablissement_id, session_id, comptage, coupure_centimes),
    CONSTRAINT ent_fin_caisse_comptage_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_fin_caisse_session (etablissement_id, id)
);

-- ── Gardes ──────────────────────────────────────────────────────────────────────────────────────
-- Caisse : seule l'archive s'écrit (une fois) ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_fin_caisse_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_caisse : une caisse ne se supprime pas, elle s''archive' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.etat <> 'active' THEN
            RAISE EXCEPTION 'ent_fin_caisse : une caisse naît active' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.libelle IS DISTINCT FROM OLD.libelle OR NEW.lieu IS DISTINCT FROM OLD.lieu
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.cree_par IS DISTINCT FROM OLD.cree_par
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le OR OLD.etat <> 'active' OR NEW.etat <> 'archivee' THEN
        RAISE EXCEPTION 'ent_fin_caisse : seule l''archive d''une caisse active s''écrit' USING ERRCODE = '23514';
    END IF;
    IF EXISTS (SELECT 1 FROM public.ent_fin_caisse_session s
                WHERE s.etablissement_id = OLD.etablissement_id AND s.caisse_id = OLD.id AND s.statut = 'ouverte') THEN
        RAISE EXCEPTION 'ent_fin_caisse : une session est ouverte, la clôturer d''abord' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_caisse_garde_trg ON public.ent_fin_caisse;
CREATE TRIGGER ent_fin_caisse_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_caisse
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_caisse_garde();

-- Session : naît ouverte ; une seule transition (ouverte → close) qui fige la clôture ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_fin_caisse_session_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_caisse_session : une session ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.statut <> 'ouverte' THEN
            RAISE EXCEPTION 'ent_fin_caisse_session : une session naît ouverte' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.caisse_id IS DISTINCT FROM OLD.caisse_id
       OR NEW.fond_ouverture_centimes IS DISTINCT FROM OLD.fond_ouverture_centimes
       OR NEW.ouverte_par IS DISTINCT FROM OLD.ouverte_par OR NEW.ouverte_le IS DISTINCT FROM OLD.ouverte_le
       OR OLD.statut <> 'ouverte' OR NEW.statut <> 'close' THEN
        RAISE EXCEPTION 'ent_fin_caisse_session : seule la clôture d''une session ouverte s''écrit' USING ERRCODE = '23514';
    END IF;
    -- La clôture fige le théorique (fond + mouvements) et le compté (premier comptage par coupures).
    IF NEW.theorique_centimes <> NEW.fond_ouverture_centimes + COALESCE((SELECT sum(m.montant_centimes)
            FROM public.ent_fin_caisse_mouvement m WHERE m.etablissement_id = NEW.etablissement_id AND m.session_id = NEW.id), 0)
       OR NEW.compte_centimes <> COALESCE((SELECT sum(c.coupure_centimes::bigint * c.quantite)
            FROM public.ent_fin_caisse_comptage c WHERE c.etablissement_id = NEW.etablissement_id AND c.session_id = NEW.id
              AND c.comptage = 1), 0) THEN
        RAISE EXCEPTION 'ent_fin_caisse_session : clôture incohérente avec les mouvements ou le comptage' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_caisse_session_garde_trg ON public.ent_fin_caisse_session;
CREATE TRIGGER ent_fin_caisse_session_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_caisse_session
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_caisse_session_garde();

-- Mouvement et comptage : ajout seul, et seulement dans une session ouverte ; une contre-passation annule exactement
-- le mouvement visé (même session, montant opposé, jamais une contre-passation).
CREATE OR REPLACE FUNCTION public.ent_fin_caisse_ajout_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_statut TEXT;
    v_orig RECORD;
    v_reg RECORD;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : ajout seul', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    SELECT statut INTO v_statut FROM public.ent_fin_caisse_session
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.session_id;
    IF v_statut IS DISTINCT FROM 'ouverte' THEN
        RAISE EXCEPTION '% : la session n''est pas ouverte', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_fin_caisse_mouvement' THEN
        -- NEW.nature n'existe pas sur les comptages : lue seulement ici, par `to_jsonb`.
        IF to_jsonb(NEW) ->> 'nature' = 'encaissement' THEN
            -- Seules des espèces, du montant exact du règlement, dans la limite de 1 000 € (R-P18), entrent en caisse.
            SELECT moyen, montant_centimes INTO v_reg FROM public.ent_fin_reglement
             WHERE etablissement_id = NEW.etablissement_id AND id = (to_jsonb(NEW) ->> 'reglement_id')::uuid;
            IF NOT FOUND OR v_reg.moyen <> 'especes' OR v_reg.montant_centimes > 100000
               OR (to_jsonb(NEW) ->> 'montant_centimes')::bigint <> v_reg.montant_centimes THEN
                RAISE EXCEPTION 'ent_fin_caisse_mouvement : encaissement incohérent avec son règlement' USING ERRCODE = '23514';
            END IF;
        END IF;
        IF to_jsonb(NEW) ->> 'nature' = 'contre_passation' THEN
            SELECT session_id, montant_centimes, nature INTO v_orig FROM public.ent_fin_caisse_mouvement
             WHERE etablissement_id = NEW.etablissement_id AND id = (to_jsonb(NEW) ->> 'contre_passe_id')::uuid;
            IF NOT FOUND OR v_orig.session_id <> NEW.session_id OR v_orig.nature = 'contre_passation'
               OR (to_jsonb(NEW) ->> 'montant_centimes')::bigint <> -v_orig.montant_centimes THEN
                RAISE EXCEPTION 'ent_fin_caisse_mouvement : contre-passation incohérente' USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_caisse_mouvement_garde_trg ON public.ent_fin_caisse_mouvement;
CREATE TRIGGER ent_fin_caisse_mouvement_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_caisse_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_caisse_ajout_garde();
DROP TRIGGER IF EXISTS ent_fin_caisse_comptage_garde_trg ON public.ent_fin_caisse_comptage;
CREATE TRIGGER ent_fin_caisse_comptage_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_caisse_comptage
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_caisse_ajout_garde();

SELECT public.ent_rls_poser(ARRAY[
    'ent_fin_caisse', 'ent_fin_caisse_session', 'ent_fin_caisse_mouvement', 'ent_fin_caisse_comptage'
]);

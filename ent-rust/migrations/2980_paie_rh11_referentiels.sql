-- 2980 — Socle 49 (paie), lot RH11 : référentiels datés et sourcés du calcul de la paie (`docs/socles/49_PAIE.md` §34.3 point 2,
-- §34.13 ; RHP-280 à RHP-282 ; R-RH51 à R-RH53).
--
-- * `ent_paie_parametre` : référentiel de PLATEFORME (national et convention collective), saisi une fois par ScolIA, commun à tous les
--   établissements (donc sans RLS, comme les autres référentiels globaux ; jamais lisible ni écrivable par une route utilisateur : appels
--   système, la lecture passant par le droit `rh.parametrer`). Un paramètre = une ligne `(code, clé)` valable du `du` au `au`, avec sa
--   source et deux personnes distinctes (saisie, validation). Une valeur validée ne se réécrit jamais : on publie une nouvelle version
--   (qui ferme la précédente, ou la remplace en cas de rétroactivité, CRH-64). Les bulletins gardent l'identifiant de la version utilisée.
-- * `ent_paie_param_employeur` : paramètres PROPRES à l'employeur (taux AT/MP notifié, versement mobilité, effectif, prévoyance,
--   mutuelle), mêmes règles, par établissement (RLS posée).
-- Valeurs en entiers (centimes, millionièmes, nombre) : jamais de flottant. Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_paie_parametre (
    id UUID PRIMARY KEY,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{2,59}$'),
    -- Dimension éventuelle (catégorie de la grille, tranche) ; chaîne vide quand le paramètre n'en a pas.
    cle TEXT NOT NULL DEFAULT '' CHECK (cle = '' OR cle ~ '^[a-z0-9][a-z0-9_.-]{0,59}$'),
    -- NULL = règle nationale ; '3218' = convention collective EPNL (D-048).
    idcc TEXT CHECK (idcc IS NULL OR idcc = '3218'),
    version INTEGER NOT NULL CHECK (version >= 1),
    valeur BIGINT NOT NULL CHECK (abs(valeur) <= 1000000000000),
    unite TEXT NOT NULL CHECK (unite IN ('centimes', 'millioniemes', 'nombre')),
    du DATE NOT NULL CHECK (du >= DATE '2000-01-01'),
    au DATE,
    -- Source obligatoire (R-RH52) : texte, BOSS, fiche URSSAF, accord de branche, avenant.
    source_texte TEXT NOT NULL CHECK (char_length(btrim(source_texte)) BETWEEN 5 AND 300),
    source_url TEXT CHECK (source_url IS NULL OR (source_url ~ '^https://[^[:space:]]{3,250}$')),
    etat TEXT NOT NULL DEFAULT 'saisi' CHECK (etat IN ('saisi', 'valide', 'remplace')),
    saisi_par TEXT NOT NULL CHECK (char_length(btrim(saisi_par)) BETWEEN 2 AND 120),
    saisi_le TIMESTAMPTZ NOT NULL,
    valide_par TEXT CHECK (valide_par IS NULL OR char_length(btrim(valide_par)) BETWEEN 2 AND 120),
    valide_le TIMESTAMPTZ,
    remplace_par_id UUID REFERENCES public.ent_paie_parametre (id),
    CONSTRAINT ent_paie_parametre_dates_chk CHECK (au IS NULL OR au >= du),
    -- Double validation (R-RH53) : deux personnes distinctes ; un paramètre validé ou remplacé a toujours été validé.
    CONSTRAINT ent_paie_parametre_validation_chk CHECK (
        (etat = 'saisi' AND valide_par IS NULL AND valide_le IS NULL AND remplace_par_id IS NULL)
        OR (etat = 'valide' AND valide_par IS NOT NULL AND valide_le IS NOT NULL AND lower(btrim(valide_par)) <> lower(btrim(saisi_par))
            AND remplace_par_id IS NULL)
        OR (etat = 'remplace' AND valide_par IS NOT NULL AND valide_le IS NOT NULL AND remplace_par_id IS NOT NULL)),
    CONSTRAINT ent_paie_parametre_version_uq UNIQUE (code, cle, idcc, version)
);
CREATE INDEX IF NOT EXISTS ent_paie_parametre_code_idx ON public.ent_paie_parametre (code, cle, du);

-- Deux valeurs validées d'un même paramètre ne se chevauchent jamais.
DO $$ BEGIN
    ALTER TABLE public.ent_paie_parametre ADD CONSTRAINT ent_paie_parametre_pas_de_chevauchement
        EXCLUDE USING gist (code WITH =, cle WITH =, (COALESCE(idcc, '')) WITH =, daterange(du, au, '[]') WITH &&)
        WHERE (etat = 'valide');
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

CREATE TABLE IF NOT EXISTS public.ent_paie_param_employeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{2,59}$'),
    cle TEXT NOT NULL DEFAULT '' CHECK (cle = '' OR cle ~ '^[a-z0-9][a-z0-9_.-]{0,59}$'),
    version INTEGER NOT NULL CHECK (version >= 1),
    valeur BIGINT NOT NULL CHECK (abs(valeur) <= 1000000000000),
    unite TEXT NOT NULL CHECK (unite IN ('centimes', 'millioniemes', 'nombre')),
    du DATE NOT NULL CHECK (du >= DATE '2000-01-01'),
    au DATE,
    source_texte TEXT NOT NULL CHECK (char_length(btrim(source_texte)) BETWEEN 5 AND 300),
    source_url TEXT CHECK (source_url IS NULL OR (source_url ~ '^https://[^[:space:]]{3,250}$')),
    etat TEXT NOT NULL DEFAULT 'saisi' CHECK (etat IN ('saisi', 'valide', 'remplace')),
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    remplace_par_id UUID,
    CONSTRAINT ent_paie_param_employeur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_param_employeur_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_param_employeur_remplace_fk FOREIGN KEY (etablissement_id, remplace_par_id)
        REFERENCES public.ent_paie_param_employeur (etablissement_id, id),
    CONSTRAINT ent_paie_param_employeur_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_paie_param_employeur_validation_chk CHECK (
        (etat = 'saisi' AND valide_par IS NULL AND valide_le IS NULL AND remplace_par_id IS NULL)
        OR (etat = 'valide' AND valide_par IS NOT NULL AND valide_le IS NOT NULL AND valide_par <> saisi_par
            AND remplace_par_id IS NULL)
        OR (etat = 'remplace' AND valide_par IS NOT NULL AND valide_le IS NOT NULL AND remplace_par_id IS NOT NULL)),
    CONSTRAINT ent_paie_param_employeur_version_uq UNIQUE (etablissement_id, employeur_id, code, cle, version)
);
CREATE INDEX IF NOT EXISTS ent_paie_param_employeur_code_idx
    ON public.ent_paie_param_employeur (etablissement_id, employeur_id, code, cle, du);
DO $$ BEGIN
    ALTER TABLE public.ent_paie_param_employeur ADD CONSTRAINT ent_paie_param_employeur_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, employeur_id WITH =, code WITH =, cle WITH =, daterange(du, au, '[]') WITH &&)
        WHERE (etat = 'valide');
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

-- Garde commune aux deux tables : le contenu d'une valeur ne change jamais. Seuls sont permis : la validation (saisi → valide, avec
-- ses deux champs), la fermeture d'une période validée (`au` posé ou raccourci, jamais allongé), le remplacement (valide → remplace),
-- et la suppression d'une valeur seulement saisie. Une valeur validée ou remplacée ne se supprime pas.
CREATE OR REPLACE FUNCTION public.ent_trg_paie_parametre_garde() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'TRUNCATE' THEN
        RAISE EXCEPTION 'référentiel de paie : troncature interdite' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat <> 'saisi' THEN
            RAISE EXCEPTION 'référentiel de paie : une valeur validée ne se supprime pas' USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.code IS DISTINCT FROM OLD.code OR NEW.cle IS DISTINCT FROM OLD.cle
       OR NEW.version IS DISTINCT FROM OLD.version OR NEW.valeur IS DISTINCT FROM OLD.valeur OR NEW.unite IS DISTINCT FROM OLD.unite
       OR NEW.du IS DISTINCT FROM OLD.du OR NEW.source_texte IS DISTINCT FROM OLD.source_texte
       OR NEW.source_url IS DISTINCT FROM OLD.source_url OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par
       OR NEW.saisi_le IS DISTINCT FROM OLD.saisi_le THEN
        RAISE EXCEPTION 'référentiel de paie : une valeur ne se modifie pas, on publie une nouvelle version' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'saisi' THEN
        IF NEW.etat <> 'valide' OR NEW.au IS DISTINCT FROM OLD.au THEN
            RAISE EXCEPTION 'référentiel de paie : une valeur saisie se valide ou se supprime' USING ERRCODE = '23514';
        END IF;
    ELSIF OLD.etat = 'valide' THEN
        IF NEW.etat = 'valide' THEN
            -- Fermeture : jamais d'allongement, jamais de changement de validation.
            IF NEW.valide_par IS DISTINCT FROM OLD.valide_par OR NEW.valide_le IS DISTINCT FROM OLD.valide_le
               OR NEW.remplace_par_id IS DISTINCT FROM OLD.remplace_par_id
               OR NEW.au IS NULL AND OLD.au IS NOT NULL OR NEW.au > OLD.au THEN
                RAISE EXCEPTION 'référentiel de paie : une période validée ne peut que se raccourcir' USING ERRCODE = '23514';
            END IF;
        ELSIF NEW.etat = 'remplace' THEN
            IF NEW.valide_par IS DISTINCT FROM OLD.valide_par OR NEW.valide_le IS DISTINCT FROM OLD.valide_le
               OR NEW.au IS DISTINCT FROM OLD.au THEN
                RAISE EXCEPTION 'référentiel de paie : remplacement sans autre changement' USING ERRCODE = '23514';
            END IF;
        ELSE
            RAISE EXCEPTION 'référentiel de paie : transition interdite' USING ERRCODE = '23514';
        END IF;
    ELSE
        RAISE EXCEPTION 'référentiel de paie : une valeur remplacée ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;

DROP TRIGGER IF EXISTS ent_paie_parametre_garde ON public.ent_paie_parametre;
CREATE TRIGGER ent_paie_parametre_garde BEFORE UPDATE OR DELETE ON public.ent_paie_parametre
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_paie_parametre_garde();
DROP TRIGGER IF EXISTS ent_paie_parametre_sans_truncate ON public.ent_paie_parametre;
CREATE TRIGGER ent_paie_parametre_sans_truncate BEFORE TRUNCATE ON public.ent_paie_parametre
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_paie_parametre_garde();
DROP TRIGGER IF EXISTS ent_paie_param_employeur_garde ON public.ent_paie_param_employeur;
CREATE TRIGGER ent_paie_param_employeur_garde BEFORE UPDATE OR DELETE ON public.ent_paie_param_employeur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_paie_parametre_garde();
DROP TRIGGER IF EXISTS ent_paie_param_employeur_sans_truncate ON public.ent_paie_param_employeur;
CREATE TRIGGER ent_paie_param_employeur_sans_truncate BEFORE TRUNCATE ON public.ent_paie_param_employeur
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_paie_parametre_garde();

SELECT ent_rls_poser(ARRAY['ent_paie_param_employeur']);

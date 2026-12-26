-- 6984 — Socle 49 (paie), réglage proposé du 22 décembre 2026 (RH22) : décompte des congés payés par employeur, en jours
-- **ouvrables** (défaut, code du travail L3141-3) ou **ouvrés**, jours fériés travaillés, et trace des changements de mode.
-- Additive et rejouable. Aucun mouvement de compteur n'est réécrit : rien ne change rétroactivement.

-- Mode dans lequel une règle d'acquisition `cp` est écrite. Les règles existantes d'au plus 2,2 jours par mois sont des
-- règles en jours ouvrés (25 par an) ; les autres sont en ouvrables.
ALTER TABLE public.ent_rh_regle_acquisition ADD COLUMN IF NOT EXISTS conges_mode TEXT;
UPDATE public.ent_rh_regle_acquisition
   SET conges_mode = CASE WHEN quantite_mensuelle_milli <= 2200 THEN 'ouvres' ELSE 'ouvrables' END
 WHERE conges_mode IS NULL;
ALTER TABLE public.ent_rh_regle_acquisition ALTER COLUMN conges_mode SET DEFAULT 'ouvrables';
ALTER TABLE public.ent_rh_regle_acquisition ALTER COLUMN conges_mode SET NOT NULL;

-- Un employeur déjà là dont la dernière règle `cp` donne 25 jours par an reste en jours ouvrés : ses soldes ne bougent pas.
-- Sans règle `cp` mais avec des mouvements `cp` (soldes saisis à la main, congés déjà comptés), il reste en ouvrés aussi :
-- c'est le décompte qu'il subissait.
ALTER TABLE public.ent_rh_employeur ADD COLUMN IF NOT EXISTS conges_mode TEXT;
UPDATE public.ent_rh_employeur e
   SET conges_mode = COALESCE((
        SELECT r.conges_mode FROM public.ent_rh_regle_acquisition r
          JOIN public.ent_rh_compteur_type t ON t.etablissement_id = r.etablissement_id AND t.id = r.type_id
         WHERE r.etablissement_id = e.etablissement_id AND t.code = 'cp'
         ORDER BY r.du DESC LIMIT 1),
        (SELECT 'ouvres' FROM public.ent_rh_compteur_mvt m
           JOIN public.ent_rh_compteur_type t ON t.etablissement_id = m.etablissement_id AND t.id = m.type_id
           JOIN public.ent_rh_salarie s ON s.etablissement_id = m.etablissement_id AND s.id = m.salarie_id
          WHERE s.etablissement_id = e.etablissement_id AND s.employeur_id = e.id AND t.code = 'cp'
          LIMIT 1),
        'ouvrables')
 WHERE e.conges_mode IS NULL;
ALTER TABLE public.ent_rh_employeur ALTER COLUMN conges_mode SET DEFAULT 'ouvrables';
ALTER TABLE public.ent_rh_employeur ALTER COLUMN conges_mode SET NOT NULL;

DO $$ BEGIN
    ALTER TABLE public.ent_rh_employeur ADD CONSTRAINT ent_rh_employeur_conges_mode_chk
        CHECK (conges_mode IN ('ouvrables', 'ouvres'));
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
DO $$ BEGIN
    ALTER TABLE public.ent_rh_regle_acquisition ADD CONSTRAINT ent_rh_regle_acq_conges_mode_chk
        CHECK (conges_mode IN ('ouvrables', 'ouvres'));
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

-- Jours fériés travaillés chez un employeur (les autres sont chômés). Un retrait se date, rien ne se supprime.
CREATE TABLE IF NOT EXISTS public.ent_rh_ferie_travaille (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    retire_par_user_id UUID REFERENCES public.ent_user (id),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_rh_ferie_travaille_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_ferie_travaille_uq
    ON public.ent_rh_ferie_travaille (etablissement_id, employeur_id, code) WHERE retire_le IS NULL;

-- Trace (ajout seul) des changements de mode.
CREATE TABLE IF NOT EXISTS public.ent_rh_conges_mode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    a_compter_du DATE NOT NULL CHECK (extract(month FROM a_compter_du) = 6 AND extract(day FROM a_compter_du) = 1),
    ancien TEXT NOT NULL CHECK (ancien IN ('ouvrables', 'ouvres')),
    nouveau TEXT NOT NULL CHECK (nouveau IN ('ouvrables', 'ouvres') AND nouveau <> ancien),
    soldes_convertis INTEGER NOT NULL CHECK (soldes_convertis >= 0),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_rh_conges_mode_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_rh_conges_mode_ajout_seul ON public.ent_rh_conges_mode;
CREATE TRIGGER ent_rh_conges_mode_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_conges_mode
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_rh_conges_mode_sans_truncate ON public.ent_rh_conges_mode;
CREATE TRIGGER ent_rh_conges_mode_sans_truncate BEFORE TRUNCATE ON public.ent_rh_conges_mode
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_rh_ferie_travaille', 'ent_rh_conges_mode']);

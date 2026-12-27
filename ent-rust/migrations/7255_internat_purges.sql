-- 7255 — Socle 41 (internat), INT-237 : purge selon les durées de conservation, décidée par une personne.
--
-- 1. `ent_internat_purge` : trace en ajout seul de chaque purge (catégorie, date limite, durée appliquée, nombre de lignes ;
--    jamais un nom ni un élève).
-- 2. Les gardes « ajout seul » de l'internat laissent passer la suppression dans la SEULE transaction qui pose
--    `ent.internat_purge = 'on'` (même procédé que `ent.absp_purge`, 2303). Hors purge, rien ne change, et une
--    MODIFICATION reste refusée même pendant la purge : une garde commune aux deux gestes est donc coupée en deux.
-- Additive et rejouable (E8) ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_internat_purge (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN (
        'appels', 'liaison', 'cas', 'evenements', 'absences_sorties', 'journal_lectures')),
    jusqu_au DATE NOT NULL,
    duree_mois INTEGER NOT NULL CHECK (duree_mois >= 0),
    nb_lignes BIGINT NOT NULL CHECK (nb_lignes >= 0),
    fait_par UUID NOT NULL REFERENCES public.ent_user (id),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_purge_etab_id_uq UNIQUE (etablissement_id, id)
);
DROP TRIGGER IF EXISTS ent_internat_purge_ajout_seul ON public.ent_internat_purge;
CREATE TRIGGER ent_internat_purge_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_internat_purge
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_i2_ajout_seul();
DROP TRIGGER IF EXISTS ent_internat_purge_sans_truncate ON public.ent_internat_purge;
CREATE TRIGGER ent_internat_purge_sans_truncate BEFORE TRUNCATE ON public.ent_internat_purge
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_internat_sans_truncate();

SELECT public.ent_rls_poser(ARRAY['ent_internat_purge']);

DO $$
DECLARE
    r RECORD;
    def TEXT;
    condition CONSTANT TEXT := 'WHEN (current_setting(''ent.internat_purge'', true) IS DISTINCT FROM ''on'') ';
BEGIN
    -- Déclencheurs de ligne, BEFORE, portant sur DELETE (tgtype : 1 = ligne, 2 = avant, 4 = ajout, 8 = suppression, 16 = modification).
    FOR r IN
        SELECT t.oid AS oid, t.tgname AS nom, c.relname AS table_nom, (t.tgtype & 20) <> 0 AS mixte
          FROM pg_trigger t
          JOIN pg_class c ON c.oid = t.tgrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
          JOIN pg_proc p ON p.oid = t.tgfoid
         WHERE n.nspname = 'public' AND NOT t.tgisinternal
           AND (t.tgtype & 11) = 11
           AND p.proname LIKE 'ent\_internat\_%'
           AND c.relname IN (
               'ent_internat_appel', 'ent_internat_appel_attendu', 'ent_internat_appel_rappel', 'ent_internat_transmission',
               'ent_internat_presence', 'ent_internat_presence_fait', 'ent_internat_cas', 'ent_internat_cas_etape',
               'ent_internat_liaison', 'ent_internat_liaison_fait', 'ent_internat_bilan_ligne',
               'ent_internat_evenement', 'ent_internat_evenement_participant', 'ent_internat_evenement_complement',
               'ent_internat_absence', 'ent_internat_sortie', 'ent_internat_i3_fait', 'ent_internat_lecture_sensible')
    LOOP
        def := pg_get_triggerdef(r.oid);
        -- Rejeu après une migration qui a recréé la garde commune : son ancienne moitié vient d'être supprimée.
        IF def IS NULL THEN
            CONTINUE;
        END IF;
        IF position('ent.internat_purge' IN def) > 0 OR position(' WHEN (' IN def) > 0 THEN
            CONTINUE;
        END IF;
        EXECUTE format('DROP TRIGGER %I ON public.%I', r.nom, r.table_nom);
        IF r.mixte THEN
            -- L'ajout et la modification gardent leur déclencheur, sans exception.
            EXECUTE replace(replace(def, ' BEFORE DELETE OR ', ' BEFORE '), ' OR DELETE', '');
        END IF;
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', left(r.nom, 59) || '_sup', r.table_nom);
        EXECUTE format('CREATE TRIGGER %I BEFORE DELETE ON public.%I FOR EACH ROW ', left(r.nom, 59) || '_sup', r.table_nom)
            || condition || substring(def FROM 'EXECUTE FUNCTION .*$');
    END LOOP;
END
$$;

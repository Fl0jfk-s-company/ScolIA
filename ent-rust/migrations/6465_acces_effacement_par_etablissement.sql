-- 6465 — Socle 27, réglage proposé du 22 décembre 2026 (TR35) : les traces d'accès d'un établissement s'effacent à SON
-- échéance, sans attendre la plus longue durée de tous (la purge par partition de 2546 reste pour les partitions échues
-- partout). Les traces restent en ajout seul par toute autre voie. Additive et rejouable.

-- Motif exigé par le service pour une durée de conservation de plus de 12 mois (CNIL, délibération 2021-122).
ALTER TABLE public.rgp_reglage_journal ADD COLUMN IF NOT EXISTS motif TEXT
    CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 10 AND 500);

-- Le registre des purges dit pour quel établissement (NULL : partition de plateforme). Un établissement ne lit que ses
-- lignes et celles de la plateforme.
ALTER TABLE public.acc_purge ADD COLUMN IF NOT EXISTS etablissement_id UUID;
DO $$ BEGIN
    -- Déjà posée : aucun verrou exclusif repris au rejeu.
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_policies
                    WHERE schemaname = 'public' AND tablename = 'acc_purge' AND policyname = 'acc_purge_etablissement') THEN
        ALTER TABLE public.acc_purge ENABLE ROW LEVEL SECURITY;
        ALTER TABLE public.acc_purge FORCE ROW LEVEL SECURITY;
        CREATE POLICY acc_purge_etablissement ON public.acc_purge FOR ALL
            USING (etablissement_id IS NULL OR etablissement_id = (SELECT public.ent_rls_etablissement())
                   OR ((SELECT public.ent_rls_etablissement()) IS NULL AND NOT (SELECT public.ent_rls_strict())))
            WITH CHECK (etablissement_id IS NULL OR etablissement_id = (SELECT public.ent_rls_etablissement())
                   OR ((SELECT public.ent_rls_etablissement()) IS NULL AND NOT (SELECT public.ent_rls_strict())));
    END IF;
END $$;

-- Laissez-passer d'un effacement, le temps de la transaction qui l'exécute : seul le propriétaire écrit ici, et la ligne
-- est retirée avant la fin de la fonction. Un réglage de session ne suffirait pas : tout rôle peut le poser.
CREATE TABLE IF NOT EXISTS public.acc_trace_effacement (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mois DATE NOT NULL,
    transaction_id TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, mois, transaction_id)
);
SELECT ent_rls_poser(ARRAY['acc_trace_effacement']);

DO $$
DECLARE
    g RECORD;
BEGIN
    REVOKE ALL ON public.acc_trace_effacement FROM PUBLIC;
    FOR g IN
        SELECT DISTINCT a.grantee
          FROM pg_catalog.pg_class c
          CROSS JOIN LATERAL pg_catalog.aclexplode(c.relacl) a
         WHERE c.oid = 'public.acc_trace_effacement'::pg_catalog.regclass
           AND a.grantee <> 0 AND a.grantee <> c.relowner AND a.privilege_type <> 'SELECT'
    LOOP
        EXECUTE pg_catalog.format('REVOKE INSERT, UPDATE, DELETE, TRUNCATE ON public.acc_trace_effacement FROM %I',
            pg_catalog.pg_get_userbyid(g.grantee));
    END LOOP;
END
$$;

-- Ajout seul des traces : un DELETE ne passe que sous l'identité du propriétaire (donc depuis la fonction ci-dessous)
-- ET avec le laissez-passer de la transaction courante pour cet établissement et ce mois.
CREATE OR REPLACE FUNCTION public.acc_trace_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE'
       AND current_user = (SELECT pg_catalog.pg_get_userbyid(c.relowner) FROM pg_catalog.pg_class c
                            WHERE c.oid = 'public.acc_trace_effacement'::pg_catalog.regclass)
    THEN
        IF EXISTS (SELECT 1 FROM public.acc_trace_effacement g
                    WHERE g.etablissement_id = OLD.etablissement_id
                      AND g.mois = date_trunc('month', OLD.le AT TIME ZONE 'UTC')::date
                      AND g.transaction_id = pg_current_xact_id()::text) THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '42501';
END;
$$;
CREATE OR REPLACE TRIGGER acc_trace_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.acc_trace
    FOR EACH ROW EXECUTE FUNCTION public.acc_trace_ajout_seul();

-- Durée retenue pour EFFACER : la plus longue valeur en vigueur dans les 30 derniers jours (réglage du jour et anciennes
-- valeurs du journal), jamais moins de 12 mois. Une baisse ne fait donc rien disparaître avant 30 jours. `now()` est
-- l'horloge de la base ; droits de l'appelant (RLS).
CREATE OR REPLACE FUNCTION public.acc_trace_duree_retenue(p_etab UUID) RETURNS INT
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT GREATEST(
        12,
        (SELECT r.acces_trace_mois::int FROM public.rgp_reglage r WHERE r.etablissement_id = p_etab),
        (SELECT max(j.ancienne_valeur::int) FROM public.rgp_reglage_journal j
          WHERE j.etablissement_id = p_etab AND j.reglage = 'acces_trace_mois'
            AND j.ancienne_valeur ~ '^[0-9]{1,4}$' AND j.le > now() - interval '30 days'))
$$;

-- Efface les traces d'UN établissement pour UN mois entier échu pour lui. Rend le nombre de lignes effacées, ou -1 si
-- l'effacement est reporté (demande de droit ou contrôle ouvert, mêmes conditions que la purge par partition).
-- L'échéance est relue dans le réglage ; `p_maintenant` ne peut que reculer l'horloge de la base, jamais l'avancer.
CREATE OR REPLACE FUNCTION public.acc_trace_effacer_mois(p_etab UUID, p_mois DATE, p_maintenant TIMESTAMPTZ)
RETURNS BIGINT
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_maintenant TIMESTAMPTZ := LEAST(COALESCE(p_maintenant, now()), now());
    v_duree INT;
    v_debut TIMESTAMPTZ;
    v_fin TIMESTAMPTZ;
    v_lignes BIGINT;
BEGIN
    IF p_etab IS NULL OR p_etab IS DISTINCT FROM public.ent_rls_etablissement() THEN
        RAISE EXCEPTION 'contexte d''établissement absent ou différent' USING ERRCODE = '42501';
    END IF;
    IF p_mois IS NULL OR p_mois <> date_trunc('month', p_mois::timestamp)::date THEN
        RAISE EXCEPTION 'mois invalide' USING ERRCODE = '22023';
    END IF;
    v_duree := public.acc_trace_duree_retenue(p_etab);
    v_debut := p_mois::timestamp AT TIME ZONE 'UTC';
    v_fin := (p_mois::timestamp + interval '1 month') AT TIME ZONE 'UTC';
    IF v_maintenant < ((p_mois::timestamp + make_interval(months => v_duree + 1)) AT TIME ZONE 'UTC') THEN
        RAISE EXCEPTION 'mois non échu pour cet établissement' USING ERRCODE = '22023';
    END IF;
    SELECT count(*) INTO v_lignes FROM public.acc_trace t
     WHERE t.etablissement_id = p_etab AND t.le >= v_debut AND t.le < v_fin;
    IF v_lignes = 0 THEN
        RETURN 0;
    END IF;
    IF EXISTS (
            SELECT 1 FROM public.rgp_demande dm
              CROSS JOIN LATERAL (
                    SELECT dm.sujet_type, dm.sujet_id WHERE dm.sujet_id IS NOT NULL
                    UNION
                    SELECT s0.sujet_type, s0.sujet_id FROM public.rgp_demande_sujet s0
                     WHERE s0.etablissement_id = dm.etablissement_id AND s0.demande_id = dm.id) s
             WHERE dm.etablissement_id = p_etab AND dm.etat NOT IN ('close', 'refusee')
               AND EXISTS (SELECT 1 FROM public.acc_trace t
                            WHERE t.etablissement_id = p_etab AND t.le >= v_debut AND t.le < v_fin
                              AND ((s.sujet_type = 'eleve' AND t.sujet_eleve_id = s.sujet_id)
                                OR (s.sujet_type <> 'eleve' AND t.sujet_personne_id = s.sujet_id))))
       OR EXISTS (
            SELECT 1 FROM public.acc_controle c
             WHERE c.etablissement_id = p_etab AND c.clos_le IS NULL AND c.echeance_le > v_maintenant
               AND EXISTS (SELECT 1 FROM public.acc_trace t
                            WHERE t.etablissement_id = p_etab AND t.le >= v_debut AND t.le < v_fin
                              AND t.acteur_compte_id = c.agent_compte_id))
    THEN
        -- Une ligne de registre par semaine, par établissement et par mois.
        IF NOT EXISTS (SELECT 1 FROM public.acc_purge a
                        WHERE a.etablissement_id = p_etab AND a.partition_mois = p_mois AND a.issue = 'differee'
                          AND a.le > now() - interval '7 days') THEN
            INSERT INTO public.acc_purge (id, etablissement_id, partition_mois, issue, lignes, motif, le)
            VALUES (gen_random_uuid(), p_etab, p_mois, 'differee', v_lignes,
                    'traces d''un sujet visé par une demande ouverte ou d''un agent sous contrôle', now());
        END IF;
        RETURN -1;
    END IF;
    INSERT INTO public.acc_trace_effacement (etablissement_id, mois, transaction_id)
    VALUES (p_etab, p_mois, pg_current_xact_id()::text);
    DELETE FROM public.acc_trace t
     WHERE t.etablissement_id = p_etab AND t.le >= v_debut AND t.le < v_fin;
    GET DIAGNOSTICS v_lignes = ROW_COUNT;
    DELETE FROM public.acc_trace_effacement g
     WHERE g.etablissement_id = p_etab AND g.mois = p_mois AND g.transaction_id = pg_current_xact_id()::text;
    IF v_lignes > 0 THEN
        INSERT INTO public.acc_purge (id, etablissement_id, partition_mois, issue, lignes, motif, le)
        VALUES (gen_random_uuid(), p_etab, p_mois, 'purgee', v_lignes,
                'échéance de conservation de l''établissement (S-541)', now());
    END IF;
    RETURN v_lignes;
END;
$$;

-- Purge par partition (2546), refermée : elle était ouverte à PUBLIC et croyait l'horloge de l'appelant. L'échéance est
-- désormais bornée par `now()` et le registre porte l'heure de la base. Mêmes signatures.
CREATE OR REPLACE FUNCTION public.acc_trace_purger_partition(p_mois DATE, p_maintenant TIMESTAMPTZ, p_lignes BIGINT, p_motif TEXT)
RETURNS BOOLEAN
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_nom TEXT;
BEGIN
    IF p_mois IS DISTINCT FROM date_trunc('month', p_mois::timestamp)::date THEN
        RAISE EXCEPTION 'mois de partition invalide' USING ERRCODE = '22023';
    END IF;
    -- Plancher : aucune partition n'est supprimée avant 12 mois après sa fin, quel que soit le réglage.
    IF LEAST(COALESCE(p_maintenant, now()), now()) < ((p_mois + interval '1 month') + interval '12 months') THEN
        RAISE EXCEPTION 'partition trop récente pour être purgée' USING ERRCODE = '22023';
    END IF;
    v_nom := 'acc_trace_' || to_char(p_mois, 'YYYYMM');
    IF to_regclass('public.' || v_nom) IS NULL THEN
        RETURN false;
    END IF;
    EXECUTE format('DROP TABLE public.%I', v_nom);
    INSERT INTO public.acc_purge (id, partition_mois, issue, lignes, motif, le)
    VALUES (gen_random_uuid(), p_mois, 'purgee', GREATEST(p_lignes, 0), left(p_motif, 200), now());
    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION public.acc_trace_noter_purge_differee(p_mois DATE, p_maintenant TIMESTAMPTZ, p_lignes BIGINT, p_motif TEXT)
RETURNS VOID
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
    INSERT INTO public.acc_purge (id, partition_mois, issue, lignes, motif, le)
    VALUES (gen_random_uuid(), p_mois, 'differee', GREATEST(p_lignes, 0), left(p_motif, 200), now())
$$;

-- Droit d'exécution : retiré à PUBLIC, donné aux seuls rôles qui écrivent déjà des traces.
DO $$
DECLARE
    g RECORD;
    f TEXT;
BEGIN
    FOREACH f IN ARRAY ARRAY[
        'public.acc_trace_effacer_mois(uuid, date, timestamptz)',
        'public.acc_trace_purger_partition(date, timestamptz, bigint, text)',
        'public.acc_trace_noter_purge_differee(date, timestamptz, bigint, text)']
    LOOP
        EXECUTE pg_catalog.format('REVOKE ALL ON FUNCTION %s FROM PUBLIC', f);
        FOR g IN
            SELECT DISTINCT a.grantee
              FROM pg_catalog.pg_class c
              CROSS JOIN LATERAL pg_catalog.aclexplode(c.relacl) a
             WHERE c.oid = 'public.acc_trace'::pg_catalog.regclass
               AND a.grantee <> 0 AND a.grantee <> c.relowner AND a.privilege_type = 'INSERT'
        LOOP
            EXECUTE pg_catalog.format('GRANT EXECUTE ON FUNCTION %s TO %I', f, pg_catalog.pg_get_userbyid(g.grantee));
        END LOOP;
    END LOOP;
END
$$;

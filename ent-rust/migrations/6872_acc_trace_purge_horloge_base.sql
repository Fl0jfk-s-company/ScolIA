-- Purge d'une partition de traces d'accès : le plancher de 12 mois se vérifie aussi avec l'horloge de la base, pas
-- seulement avec la date reçue en paramètre ; et la partition reste tant qu'un établissement qui y a des lignes les garde
-- encore (`acc_trace_mois_retenus`, donc aussi le délai de 30 jours après un raccourcissement : le service n'est plus le
-- seul à le tenir). Remplace la fonction de 2546 ; additive et rejouable.

CREATE OR REPLACE FUNCTION acc_trace_purger_partition(p_mois DATE, p_maintenant TIMESTAMPTZ, p_lignes BIGINT, p_motif TEXT)
RETURNS BOOLEAN
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_nom TEXT;
    v_etab UUID;
    v_avant TEXT := current_setting('app.etablissement_id', true);
    v_retenue BOOLEAN := false;
BEGIN
    IF p_mois IS DISTINCT FROM date_trunc('month', p_mois::timestamp)::date THEN
        RAISE EXCEPTION 'mois de partition invalide' USING ERRCODE = '22023';
    END IF;
    -- Plancher : aucune partition n'est supprimée avant 12 mois après sa fin, quel que soit le réglage.
    -- L'horloge de la base compte aussi : une date reçue avancée n'efface rien.
    IF LEAST(p_maintenant, now()) < ((p_mois + interval '1 month') + interval '12 months') THEN
        RAISE EXCEPTION 'partition trop récente pour être purgée' USING ERRCODE = '22023';
    END IF;
    v_nom := 'acc_trace_' || to_char(p_mois, 'YYYYMM');
    IF to_regclass('public.' || v_nom) IS NULL THEN
        RETURN false;
    END IF;
    -- Les traces et les réglages sont cloisonnés : chaque établissement est lu sous son propre identifiant.
    FOR v_etab IN SELECT id FROM public.ent_etablissement LOOP
        PERFORM set_config('app.etablissement_id', v_etab::text, true);
        v_retenue := (p_mois + interval '1 month')
                       > date_trunc('month', now() AT TIME ZONE 'UTC')
                         - make_interval(months => public.acc_trace_mois_retenus(v_etab))
            AND EXISTS (SELECT 1 FROM public.acc_trace t
                         WHERE t.etablissement_id = v_etab AND t.le >= p_mois::timestamp AT TIME ZONE 'UTC'
                           AND t.le < (p_mois + interval '1 month') AT TIME ZONE 'UTC');
        EXIT WHEN v_retenue;
    END LOOP;
    PERFORM set_config('app.etablissement_id', COALESCE(v_avant, ''), true);
    IF v_retenue THEN
        RETURN false;
    END IF;
    EXECUTE format('DROP TABLE public.%I', v_nom);
    INSERT INTO public.acc_purge (id, partition_mois, issue, lignes, motif, le)
    VALUES (gen_random_uuid(), p_mois, 'purgee', GREATEST(p_lignes, 0), left(p_motif, 200), p_maintenant);
    RETURN true;
END;
$$;

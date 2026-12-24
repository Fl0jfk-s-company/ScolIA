-- TR35 : la durée de conservation des traces d'accès s'applique à chaque établissement, et non la plus longue de tous.
-- Les partitions restent communes (elles tombent quand plus personne ne les garde) ; entre-temps, les lignes échues
-- d'un établissement qui garde moins longtemps s'effacent. La table reste en ajout seul : la base n'admet la
-- suppression que d'une trace plus ancienne que la durée de son établissement, jamais avant 12 mois révolus.
-- Additive et rejouable.

CREATE OR REPLACE FUNCTION acc_trace_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_mois INT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        SELECT acces_trace_mois INTO v_mois FROM public.rgp_reglage WHERE etablissement_id = OLD.etablissement_id;
        v_mois := GREATEST(COALESCE(v_mois, 12), 12);
        IF OLD.le < (date_trunc('month', now() AT TIME ZONE 'UTC') - make_interval(months => v_mois)) AT TIME ZONE 'UTC' THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '42501';
END;
$$;

CREATE OR REPLACE TRIGGER acc_trace_ajout_seul_trg BEFORE UPDATE OR DELETE ON acc_trace
    FOR EACH ROW EXECUTE FUNCTION acc_trace_ajout_seul();

-- Registre de ce qui a été effacé, comme pour une partition entière.
CREATE OR REPLACE FUNCTION acc_trace_noter_effacement(p_mois DATE, p_maintenant TIMESTAMPTZ, p_lignes BIGINT, p_motif TEXT)
RETURNS VOID
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
    INSERT INTO public.acc_purge (id, partition_mois, issue, lignes, motif, le)
    VALUES (gen_random_uuid(), p_mois, 'purgee', GREATEST(p_lignes, 0), left(p_motif, 200), p_maintenant)
$$;

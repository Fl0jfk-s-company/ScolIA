-- TR35 : la durée de conservation des traces d'accès s'applique à chaque établissement, et non la plus longue de tous.
-- Les partitions restent communes (elles tombent quand plus personne ne les garde) ; entre-temps, les lignes échues
-- d'un établissement qui garde moins longtemps s'effacent. La table reste en ajout seul : la base n'admet la
-- suppression que d'une trace plus ancienne que la durée de son établissement, jamais avant 12 mois révolus.
-- Une durée raccourcie ne prend effet qu'après 30 jours (on ne fait pas disparaître une trace gênante d'un geste).
-- Le registre dit quel établissement a effacé ou retenu. Additive et rejouable.

-- Durée retenue pour un établissement : la plus longue entre la durée réglée et celles qu'il a quittées depuis 30 jours
-- (`rgp_reglage_journal`, en ajout seul). Jamais moins de 12 mois. Le service et le déclencheur lisent cette règle.
CREATE OR REPLACE FUNCTION acc_trace_mois_retenus(p_etab UUID) RETURNS INT
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT GREATEST(
        12,
        COALESCE((SELECT r.acces_trace_mois FROM public.rgp_reglage r WHERE r.etablissement_id = p_etab), 12),
        COALESCE((SELECT max(j.ancienne_valeur::int) FROM public.rgp_reglage_journal j
                   WHERE j.etablissement_id = p_etab AND j.reglage = 'acces_trace_mois'
                     AND j.ancienne_valeur ~ '^[0-9]{1,3}$' AND j.le > now() - interval '30 days'), 12))
$$;

CREATE OR REPLACE FUNCTION acc_trace_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_mois INT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        -- `now()` de la base, jamais une date reçue : une horloge avancée par l'appelant n'efface rien.
        v_mois := public.acc_trace_mois_retenus(OLD.etablissement_id);
        IF OLD.le < (date_trunc('month', now() AT TIME ZONE 'UTC') - make_interval(months => v_mois)) AT TIME ZONE 'UTC' THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '42501';
END;
$$;

CREATE OR REPLACE TRIGGER acc_trace_ajout_seul_trg BEFORE UPDATE OR DELETE ON acc_trace
    FOR EACH ROW EXECUTE FUNCTION acc_trace_ajout_seul();

-- Registre : ce qu'un établissement a effacé (`purgee`) ou retient (`differee`). Vide pour une partition entière, commune à
-- tous. La colonne ne s'appelle pas `etablissement_id` : ce registre de plateforme n'est pas cloisonné par établissement.
ALTER TABLE acc_purge ADD COLUMN IF NOT EXISTS etablissement_efface_id UUID;

CREATE OR REPLACE FUNCTION acc_trace_noter_effacement(
    p_mois DATE, p_maintenant TIMESTAMPTZ, p_lignes BIGINT, p_motif TEXT, p_etab UUID, p_issue TEXT)
RETURNS VOID
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
    INSERT INTO public.acc_purge (id, partition_mois, issue, lignes, motif, le, etablissement_efface_id)
    VALUES (gen_random_uuid(), p_mois, p_issue, GREATEST(p_lignes, 0), left(p_motif, 200), p_maintenant, p_etab)
$$;

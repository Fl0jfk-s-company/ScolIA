-- Socle 16, lot M11 (§15.3, §15.4, MSG-251, MSG-254) : destruction du **contenu** d'un lot visé et effacement encadré
-- d'un message. Les lignes (identifiants, dates) restent comme trace sans contenu. Les tables en ajout seul ne cèdent
-- qu'à une suppression faite dans la transaction qui détruit **ce fil**, jamais s'il est gelé. Comme pour l'annulation
-- (492 à 494), pas de réglage libre : un **jeton lié à la transaction**, inscrit par `ent_msg_purge_ouvrir`
-- (`SECURITY DEFINER`, exécution réservée aux rôles qui écrivent la messagerie) dans une table que le rôle applicatif
-- ne peut pas écrire. Limite (celle de 493) : la base ne connaît pas le rôle de l'utilisateur, qui est contrôlé par le
-- service. Aucune protection existante n'est remplacée : `ent_msg_version` garde la garde d'annulation, étendue.
-- Additive, rejouable.
ALTER TABLE ent_msg_purge_lot ADD COLUMN IF NOT EXISTS execute_le TIMESTAMPTZ;
ALTER TABLE ent_msg_purge_lot ADD COLUMN IF NOT EXISTS execute_par_user_id UUID;

CREATE TABLE IF NOT EXISTS ent_msg_purge_garde (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    xid xid8 NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (xid, fil_id)
);
CREATE INDEX IF NOT EXISTS ent_msg_purge_garde_etab_idx ON ent_msg_purge_garde (etablissement_id, fil_id);

DO $$
BEGIN
    ALTER TABLE ent_msg_purge_garde ENABLE ROW LEVEL SECURITY;
    ALTER TABLE ent_msg_purge_garde FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS ent_rls_etablissement ON ent_msg_purge_garde;
    CREATE POLICY ent_rls_etablissement ON ent_msg_purge_garde FOR ALL
        USING (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
        WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
END
$$;

CREATE OR REPLACE FUNCTION ent_msg_purge_ouvrir(p_etab UUID, p_fil UUID) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    DELETE FROM public.ent_msg_purge_garde g
     WHERE g.xid < pg_catalog.pg_snapshot_xmin(pg_catalog.pg_current_snapshot());
    IF public.ent_rls_etablissement() IS NOT NULL AND public.ent_rls_etablissement() <> p_etab THEN
        RAISE EXCEPTION 'ent_msg : destruction refusée (autre établissement)' USING ERRCODE = 'check_violation';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM public.ent_msg_fil f
                    WHERE f.etablissement_id = p_etab AND f.id = p_fil AND f.etat <> 'gele') THEN
        RAISE EXCEPTION 'ent_msg : destruction refusée (fil gelé ou inconnu)' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO public.ent_msg_purge_garde (etablissement_id, fil_id, xid)
    VALUES (p_etab, p_fil, pg_catalog.pg_current_xact_id())
    ON CONFLICT DO NOTHING;
END
$$;
REVOKE EXECUTE ON FUNCTION public.ent_msg_purge_ouvrir(UUID, UUID) FROM PUBLIC;

-- Exécution aux seuls rôles qui écrivent la messagerie ; table de garde non inscriptible hors propriétaire (493, 494).
DO $$
DECLARE
    g RECORD;
BEGIN
    FOR g IN
        SELECT DISTINCT a.grantee
          FROM pg_catalog.pg_class c
          CROSS JOIN LATERAL pg_catalog.aclexplode(c.relacl) a
         WHERE c.oid = 'public.ent_msg'::pg_catalog.regclass
           AND a.grantee <> 0 AND a.grantee <> c.relowner AND a.privilege_type = 'INSERT'
    LOOP
        EXECUTE pg_catalog.format('GRANT EXECUTE ON FUNCTION public.ent_msg_purge_ouvrir(UUID, UUID) TO %I',
            pg_catalog.pg_get_userbyid(g.grantee));
    END LOOP;
    FOR g IN
        SELECT DISTINCT a.grantee
          FROM pg_catalog.pg_class c
          CROSS JOIN LATERAL pg_catalog.aclexplode(c.relacl) a
         WHERE c.oid = 'public.ent_msg_purge_garde'::pg_catalog.regclass
           AND a.grantee <> c.relowner
           AND a.privilege_type IN ('INSERT', 'UPDATE', 'DELETE', 'TRUNCATE')
    LOOP
        EXECUTE pg_catalog.format('REVOKE INSERT, UPDATE, DELETE, TRUNCATE ON public.ent_msg_purge_garde FROM %s',
            CASE WHEN g.grantee = 0 THEN 'PUBLIC' ELSE pg_catalog.quote_ident(pg_catalog.pg_get_userbyid(g.grantee)) END);
    END LOOP;
END
$$;

-- Toujours vrai ou faux, jamais NULL (un `NOT NULL` laisserait passer la modification).
CREATE OR REPLACE FUNCTION ent_msg_purge_autorisee(p_etab UUID, p_fil UUID) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_msg_purge_garde g
                     JOIN public.ent_msg_fil f ON f.etablissement_id = g.etablissement_id AND f.id = g.fil_id
                    WHERE g.etablissement_id = p_etab AND g.fil_id = p_fil
                      AND g.xid = pg_catalog.pg_current_xact_id_if_assigned()
                      AND f.etat <> 'gele')
$$;

-- La garde d'annulation (492), à l'identique, plus la destruction d'une version.
CREATE OR REPLACE FUNCTION ent_msg_ajout_seul_sauf_annulation() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_msg UUID;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF TG_TABLE_NAME IN ('ent_msg_carte_document', 'ent_msg_version') THEN
            v_msg := OLD.message_id;
        ELSIF TG_TABLE_NAME = 'ent_msg_piece_acces' THEN
            SELECT p.message_id INTO v_msg FROM public.ent_msg_piece p
             WHERE p.etablissement_id = OLD.etablissement_id AND p.id = OLD.piece_id;
        END IF;
        IF v_msg IS NOT NULL
           AND EXISTS (SELECT 1 FROM public.ent_msg_annulation_garde g
                        WHERE g.etablissement_id = OLD.etablissement_id AND g.message_id = v_msg
                          AND g.xid = pg_catalog.pg_current_xact_id())
           AND EXISTS (SELECT 1 FROM public.ent_msg m
                        WHERE m.etablissement_id = OLD.etablissement_id AND m.id = v_msg
                          AND m.remise_prevue_le > pg_catalog.now()) THEN
            RETURN OLD;
        END IF;
        IF TG_TABLE_NAME = 'ent_msg_version'
           AND EXISTS (SELECT 1 FROM public.ent_msg m
                        WHERE m.etablissement_id = OLD.etablissement_id AND m.id = v_msg
                          AND public.ent_msg_purge_autorisee(m.etablissement_id, m.fil_id)) THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% : ajout seul (ni modification ni suppression)', TG_TABLE_NAME
        USING ERRCODE = 'check_violation';
END
$$;

CREATE OR REPLACE FUNCTION ent_msg_note_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND public.ent_msg_purge_autorisee(OLD.etablissement_id, OLD.fil_id) THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION '% : ajout seul (ni modification ni suppression)', TG_TABLE_NAME
        USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_msg_note_interne_ajout_seul ON ent_msg_note_interne;
CREATE TRIGGER ent_msg_note_interne_ajout_seul BEFORE UPDATE OR DELETE ON ent_msg_note_interne
    FOR EACH ROW EXECUTE FUNCTION ent_msg_note_garde();

-- Un mot signé ne se corrige plus, sauf destruction à l'échéance de conservation (la signature et son empreinte restent).
CREATE OR REPLACE FUNCTION ent_msg_mot_signe_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.corps IS DISTINCT FROM OLD.corps
       AND NOT public.ent_msg_purge_autorisee(OLD.etablissement_id, OLD.fil_id)
       AND EXISTS (SELECT 1 FROM public.ent_msg_mot_signature s
                    WHERE s.etablissement_id = OLD.etablissement_id AND s.message_id = OLD.id) THEN
        RAISE EXCEPTION 'un mot signé ne se corrige plus' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

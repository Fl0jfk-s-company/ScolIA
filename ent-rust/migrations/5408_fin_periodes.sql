-- Socle 24, lot F9 (FAC-199, §13.5) : périodes comptables mensuelles. Additive et rejouable.
--
-- Clore un mois clôt aussi tous ceux d'avant : la première clôture peut porter sur n'importe quel mois terminé.
-- Un mois clos ne reçoit plus aucune écriture : une pièce datée dedans (encaissement, rejet, émission) est
-- **datée du jour** (« une correction tardive est datée du jour »). Le déclencheur couvre tous les chemins qui
-- écrivent ; la date réelle de réception reste sur le règlement (`ent_fin_reglement.recu_le`).

CREATE TABLE IF NOT EXISTS ent_fin_periode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Premier jour du mois.
    mois DATE NOT NULL CHECK (EXTRACT(DAY FROM mois) = 1),
    statut TEXT NOT NULL CHECK (statut IN ('close', 'rouverte')),
    close_par UUID,
    close_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    rouverte_par UUID,
    rouverte_le TIMESTAMPTZ,
    motif_reouverture TEXT CHECK (motif_reouverture IS NULL OR length(motif_reouverture) BETWEEN 5 AND 500),
    CONSTRAINT ent_fin_periode_mois_uq UNIQUE (etablissement_id, mois),
    CONSTRAINT ent_fin_periode_reouverture_chk CHECK (statut <> 'rouverte' OR (rouverte_le IS NOT NULL AND motif_reouverture IS NOT NULL))
);

ALTER TABLE ent_fin_periode ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_fin_periode FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_fin_periode;
CREATE POLICY ent_rls_etablissement ON ent_fin_periode FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));

CREATE OR REPLACE FUNCTION ent_fin_mois_clos(p_etab uuid, p_instant timestamptz) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT EXISTS (
        SELECT 1 FROM ent_fin_periode p
         WHERE p.etablissement_id = p_etab AND p.statut = 'close'
           AND p.mois >= date_trunc('month', ent_aujourdhui_etab(p_etab, p_instant))::date)
       AND NOT EXISTS (
        SELECT 1 FROM ent_fin_periode p
         WHERE p.etablissement_id = p_etab AND p.statut = 'rouverte'
           AND p.mois = date_trunc('month', ent_aujourdhui_etab(p_etab, p_instant))::date)
$$;

CREATE OR REPLACE FUNCTION ent_trg_fin_periode_encaissement() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF ent_fin_mois_clos(NEW.etablissement_id, NEW.encaisse_at) THEN
        NEW.encaisse_at := now();
    END IF;
    RETURN NEW;
END
$$;

CREATE OR REPLACE FUNCTION ent_trg_fin_periode_rejet() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF ent_fin_mois_clos(NEW.etablissement_id, NEW.traite_le) THEN
        NEW.traite_le := now();
    END IF;
    RETURN NEW;
END
$$;

CREATE OR REPLACE FUNCTION ent_trg_fin_periode_facture() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NEW.emise_at IS NOT NULL AND (TG_OP = 'INSERT' OR OLD.emise_at IS DISTINCT FROM NEW.emise_at)
       AND ent_fin_mois_clos(NEW.etablissement_id, NEW.emise_at) THEN
        NEW.emise_at := now();
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_fin_periode_encaissement ON ent_fac_encaissement;
CREATE TRIGGER ent_fin_periode_encaissement BEFORE INSERT ON ent_fac_encaissement
    FOR EACH ROW EXECUTE FUNCTION ent_trg_fin_periode_encaissement();
DROP TRIGGER IF EXISTS ent_fin_periode_rejet ON ent_fin_rejet;
CREATE TRIGGER ent_fin_periode_rejet BEFORE INSERT ON ent_fin_rejet
    FOR EACH ROW EXECUTE FUNCTION ent_trg_fin_periode_rejet();
-- Préfixe « zz_ » : passe après les gardes existantes de la facture, qui jugent la date demandée.
DROP TRIGGER IF EXISTS zz_ent_fin_periode_facture ON ent_fac_facture;
CREATE TRIGGER zz_ent_fin_periode_facture BEFORE INSERT OR UPDATE OF emise_at ON ent_fac_facture
    FOR EACH ROW EXECUTE FUNCTION ent_trg_fin_periode_facture();

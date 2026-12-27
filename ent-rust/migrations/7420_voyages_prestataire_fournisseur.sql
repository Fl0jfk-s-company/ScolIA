-- 7420 — Socle 42, lot V13 : un seul référentiel de tiers côté établissement (conception 42 §13.1, annuaire partagé avec la comptabilité).
-- L'annuaire des prestataires de voyage (`ent_prestataire`) et les fournisseurs de la comptabilité (`ent_cg_fournisseur`, socle 48, CG5)
-- restent chacun maître de ce qui les concerne ; ce lien dit « c'est le même tiers ». Rien n'est copié : les adresses vérifiées restent
-- dans `ent_prestataire_adresse`, les coordonnées bancaires dans la comptabilité. Un prestataire se rattache à au plus un fournisseur
-- et inversement (liens actifs) ; un détachement garde la trace (ligne datée, jamais supprimée). Geste humain, journalisé. RLS posée.

CREATE TABLE IF NOT EXISTS ent_prestataire_fournisseur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prestataire_id UUID NOT NULL,
    fournisseur_id UUID NOT NULL,
    -- `rattache` : un fournisseur existant ; `cree` : fournisseur créé depuis le prestataire.
    origine TEXT NOT NULL CHECK (origine IN ('rattache', 'cree')),
    lie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    lie_par_user_id UUID NOT NULL,
    delie_le TIMESTAMPTZ,
    delie_par_user_id UUID,
    CONSTRAINT ent_prestataire_fournisseur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prestataire_fournisseur_delie_chk CHECK ((delie_le IS NULL) = (delie_par_user_id IS NULL)),
    CONSTRAINT ent_prestataire_fournisseur_presta_fk FOREIGN KEY (etablissement_id, prestataire_id)
        REFERENCES ent_prestataire (etablissement_id, id),
    CONSTRAINT ent_prestataire_fournisseur_fourn_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES ent_cg_fournisseur (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_prestataire_fournisseur_presta_actif_uq
    ON ent_prestataire_fournisseur (etablissement_id, prestataire_id) WHERE delie_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_prestataire_fournisseur_fourn_actif_uq
    ON ent_prestataire_fournisseur (etablissement_id, fournisseur_id) WHERE delie_le IS NULL;

-- Les seules colonnes modifiables sont celles du détachement ; jamais de suppression.
CREATE OR REPLACE FUNCTION ent_prestataire_fournisseur_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : jamais supprimé (détacher)', TG_TABLE_NAME USING ERRCODE = '42501';
    END IF;
    IF OLD.delie_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id
       OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.prestataire_id IS DISTINCT FROM OLD.prestataire_id
       OR NEW.fournisseur_id IS DISTINCT FROM OLD.fournisseur_id
       OR NEW.origine IS DISTINCT FROM OLD.origine
       OR NEW.lie_le IS DISTINCT FROM OLD.lie_le
       OR NEW.lie_par_user_id IS DISTINCT FROM OLD.lie_par_user_id THEN
        RAISE EXCEPTION '% : seul le détachement se consigne', TG_TABLE_NAME USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_prestataire_fournisseur_garde_tg ON ent_prestataire_fournisseur;
CREATE TRIGGER ent_prestataire_fournisseur_garde_tg
    BEFORE UPDATE OR DELETE ON ent_prestataire_fournisseur
    FOR EACH ROW EXECUTE FUNCTION ent_prestataire_fournisseur_garde();

SELECT ent_rls_poser(ARRAY['ent_prestataire_fournisseur']);

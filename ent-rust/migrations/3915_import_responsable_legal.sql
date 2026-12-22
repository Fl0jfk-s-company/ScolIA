-- PA-10 (audit sécurité du 2026-12-22) — l'import transporte « responsable légal » jusqu'au moteur :
-- un responsable non légal est créé sans autorité parentale ni droits.
-- Deux colonnes typées de plus au format `scolia_eleves_v1` (registre : `imports::COLONNES`).

ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS resp1_legal TEXT;
ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS resp2_legal TEXT;

ALTER TABLE ent_import_ligne DROP CONSTRAINT IF EXISTS ent_import_ligne_legal_chk;
ALTER TABLE ent_import_ligne ADD CONSTRAINT ent_import_ligne_legal_chk CHECK (
    length(coalesce(resp1_legal, '')) <= 4000 AND length(coalesce(resp2_legal, '')) <= 4000);

-- Choix fait à l'aperçu quand le fichier n'a pas la colonne (trace : lot, auteur, date).
ALTER TABLE ent_import_lot ADD COLUMN IF NOT EXISTS responsables_legaux TEXT NOT NULL DEFAULT 'fichier';
ALTER TABLE ent_import_lot DROP CONSTRAINT IF EXISTS ent_import_lot_legaux_chk;
ALTER TABLE ent_import_lot ADD CONSTRAINT ent_import_lot_legaux_chk
    CHECK (responsables_legaux IN ('fichier', 'aucun_droit', 'tous_legaux'));

CREATE OR REPLACE FUNCTION ent_import_ligne_donnees(l ent_import_ligne) RETURNS jsonb
LANGUAGE sql IMMUTABLE AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'nom', l.nom, 'prenom', l.prenom, 'date_naissance', l.date_naissance, 'sexe', l.sexe,
        'ine', l.ine, 'classe', l.classe, 'regime', l.regime,
        'resp1_nom', l.resp1_nom, 'resp1_prenom', l.resp1_prenom, 'resp1_email', l.resp1_email,
        'resp1_telephone', l.resp1_telephone, 'resp1_lien', l.resp1_lien,
        'resp2_nom', l.resp2_nom, 'resp2_prenom', l.resp2_prenom, 'resp2_email', l.resp2_email,
        'resp2_telephone', l.resp2_telephone, 'resp2_lien', l.resp2_lien,
        'resp1_legal', l.resp1_legal, 'resp2_legal', l.resp2_legal))
$$;

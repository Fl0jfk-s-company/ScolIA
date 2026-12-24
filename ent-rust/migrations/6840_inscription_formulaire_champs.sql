-- Formulaire de préinscription : lieu de naissance et filière, demandés seulement si la campagne les affiche.
-- Additive et rejouable.
ALTER TABLE ent_inscription_campagne ADD COLUMN IF NOT EXISTS demande_lieu_naissance BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE ent_inscription_campagne ADD COLUMN IF NOT EXISTS demande_filiere BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE ent_inscription_dossier ADD COLUMN IF NOT EXISTS eleve_lieu_naissance TEXT
    CHECK (eleve_lieu_naissance IS NULL OR length(eleve_lieu_naissance) <= 120);

-- 297 : version initiale de l'identité, avec en plus la commune de naissance connue à la création
-- (réglage de transaction `ent.identite_naissance_commune`, posé par la commande de création).
CREATE OR REPLACE FUNCTION ent_eleve_identite_initiale(e ent_eleve, p_nature text)
 RETURNS uuid
 LANGUAGE plpgsql
 SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    vid UUID := gen_random_uuid();
    sx TEXT := ent_eleve_sexe_normalise(e.sexe);
    nom_v TEXT := left(coalesce(nullif(btrim(e.nom), ''), '(à renseigner)'), 120);
    prenom_v TEXT := left(coalesce(nullif(btrim(e.prenom), ''), '(à renseigner)'), 120);
    acteur UUID := nullif(current_setting('ent.acteur_id', true), '')::uuid;
    src TEXT := coalesce(nullif(current_setting('ent.identite_source', true), ''), 'saisie');
    commune TEXT := left(nullif(btrim(current_setting('ent.identite_naissance_commune', true)), ''), 120);
BEGIN
    IF p_nature = 'reprise' THEN commune := NULL; END IF;
    IF p_nature = 'reprise' THEN src := 'reprise'; acteur := NULL; END IF;
    IF e.sexe IS NOT NULL AND btrim(e.sexe) <> '' AND sx IS NULL THEN
        INSERT INTO ent_eleve_identite_a_traiter (etablissement_id, eleve_id, champ, cause, valeur_origine)
        VALUES (e.etablissement_id, e.id, 'sexe', 'valeur_inconnue', left(e.sexe, 40))
        ON CONFLICT DO NOTHING;
    END IF;
    IF nom_v IS DISTINCT FROM e.nom THEN
        INSERT INTO ent_eleve_identite_a_traiter (etablissement_id, eleve_id, champ, cause, valeur_origine)
        VALUES (e.etablissement_id, e.id, 'nom', 'valeur_invalide', left(e.nom, 200))
        ON CONFLICT DO NOTHING;
    END IF;
    IF prenom_v IS DISTINCT FROM e.prenom THEN
        INSERT INTO ent_eleve_identite_a_traiter (etablissement_id, eleve_id, champ, cause, valeur_origine)
        VALUES (e.etablissement_id, e.id, 'prenom', 'valeur_invalide', left(e.prenom, 200))
        ON CONFLICT DO NOTHING;
    END IF;
    INSERT INTO ent_eleve_identite (
        id, etablissement_id, eleve_id, nom_naissance, prenoms, rang_prenom_usuel, sexe,
        date_naissance, naissance_commune, nature, effet_du, source, enregistre_le, enregistre_par
    ) VALUES (
        vid, e.etablissement_id, e.id, nom_v, ARRAY[prenom_v], 1, sx, e.date_naissance, commune,
        p_nature,
        least(coalesce(e.date_entree, ent_aujourdhui_etab(e.etablissement_id, e.created_at)), ent_aujourdhui_etab(e.etablissement_id, now())),
        src, now(), acteur
    );
    RETURN vid;
END $$;

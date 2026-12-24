-- 748 — L'inaptitude d'EPS saisie par l'infirmerie suit dans les notes (audit EQ036) : une dispense datée,
-- sans motif, par enseignement d'EPS. La levée raccourcit la dispense à la veille. Aucune saisie à la main
-- n'est touchée (seules les lignes posées par ce déclencheur sont reconnues, par leur identifiant dérivé).
-- Additive, rejouable.
CREATE OR REPLACE FUNCTION public.ent_san_inaptitude_vers_notes() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO eva_dispense_port (id, etablissement_id, eleve_id, matiere_id, nature, du, au, saisi_par)
        SELECT md5('inaptitude:' || NEW.id::text || ':' || m.id::text)::uuid, NEW.etablissement_id, NEW.eleve_id,
               m.id, 'inaptitude_' || CASE NEW.nature WHEN 'totale' THEN 'totale' ELSE 'partielle' END,
               NEW.du, NEW.au, NEW.saisie_par
          FROM ent_matiere m
         WHERE m.etablissement_id = NEW.etablissement_id
           AND (upper(m.code) = 'EPS' OR lower(btrim(m.libelle)) LIKE 'éducation physique%')
        ON CONFLICT (id) DO NOTHING;
    ELSIF NEW.levee_le IS NOT NULL AND OLD.levee_le IS NULL THEN
        WITH retirees AS (
            UPDATE eva_dispense_port d SET retiree_le = now(), retiree_par = NEW.levee_par
              FROM ent_matiere m
             WHERE d.etablissement_id = NEW.etablissement_id AND d.retiree_le IS NULL
               AND m.etablissement_id = d.etablissement_id AND m.id = d.matiere_id
               AND d.id = md5('inaptitude:' || NEW.id::text || ':' || m.id::text)::uuid
         RETURNING d.id, d.eleve_id, d.matiere_id, d.nature, d.du, d.saisi_par
        )
        -- La période déjà écoulée reste couverte.
        INSERT INTO eva_dispense_port (id, etablissement_id, eleve_id, matiere_id, nature, du, au, saisi_par)
        SELECT md5('levee:' || id::text)::uuid, NEW.etablissement_id, eleve_id, matiere_id, nature, du,
               NEW.levee_le - 1, saisi_par
          FROM retirees WHERE NEW.levee_le > du
        ON CONFLICT (id) DO NOTHING;
    END IF;
    RETURN NEW;
END
$$;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'ent_san_inaptitude_notes'
                    AND tgrelid = 'public.ent_san_inaptitude'::regclass) THEN
        CREATE TRIGGER ent_san_inaptitude_notes AFTER INSERT OR UPDATE ON public.ent_san_inaptitude
            FOR EACH ROW EXECUTE FUNCTION public.ent_san_inaptitude_vers_notes();
    END IF;
END
$$;

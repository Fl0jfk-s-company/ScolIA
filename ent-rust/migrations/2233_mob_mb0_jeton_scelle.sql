-- MB0 (DS3) : le jeton de notification est chiffré au repos. L'empreinte reste calculée sur le jeton en clair : le
-- déclencheur ne la recalcule plus quand la valeur écrite est scellée (elle est alors fournie par l'application).
CREATE OR REPLACE FUNCTION ent_trg_push_device_empreinte() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.token NOT LIKE 'enc:v1:%' THEN
        NEW.token_empreinte := encode(sha256(convert_to(NEW.token, 'UTF8')), 'hex');
    END IF;
    RETURN NEW;
END $$;

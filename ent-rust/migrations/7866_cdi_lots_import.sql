-- Socle 45, BIB5 : chaque import de catalogue forme un lot qu'on peut annuler (CDI-252). Annuler retire de
-- l'inventaire ce qui n'a pas servi ; rien n'est supprimé. `ent_cdi_notice.parent_notice_id` porte déjà le
-- dépouillement des articles. Additive et rejouable (E8).
CREATE TABLE IF NOT EXISTS public.ent_cdi_lot_import (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    format TEXT NOT NULL CHECK (format IN ('csv', 'marc')),
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_cdi_lot_import_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_lot_import_element (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    notice_id UUID,
    exemplaire_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_lot_import_element_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_cdi_lot_import (etablissement_id, id),
    CONSTRAINT ent_cdi_lot_import_element_un_chk CHECK ((notice_id IS NULL) <> (exemplaire_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cdi_lot_import_element_idx
    ON public.ent_cdi_lot_import_element (etablissement_id, lot_id);

SELECT public.ent_rls_poser(ARRAY['ent_cdi_lot_import', 'ent_cdi_lot_import_element']);

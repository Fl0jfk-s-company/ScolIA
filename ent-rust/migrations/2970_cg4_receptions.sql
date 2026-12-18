-- 2970 — Socle 48 (comptabilité), lot CG4b : réceptions et service fait (`48_COMPTABILITE.md` §11.3). Une réception est un constat daté,
-- en ajout seul : quantités conformes, écarts (manquant, abîmé, non conforme), référence du bon de livraison. Les cumuls par ligne de
-- commande sont maintenus par le service, qui fait passer la commande à « partielle » puis « reçue ». Aucune colonne JSON (D-036).
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_reception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    commande_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^REC-[0-9]{4}-[0-9]{5,}$'),
    nature TEXT NOT NULL CHECK (nature IN ('livraison', 'service_fait')),
    date_reception DATE NOT NULL,
    bon_livraison_reference TEXT CHECK (bon_livraison_reference IS NULL OR length(btrim(bon_livraison_reference)) BETWEEN 1 AND 160),
    commentaire TEXT CHECK (commentaire IS NULL OR length(btrim(commentaire)) BETWEEN 1 AND 500),
    recu_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_reception_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_reception_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_reception_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_reception_commande_idx ON public.ent_cg_reception (etablissement_id, commande_id, date_reception);
DROP TRIGGER IF EXISTS ent_cg_reception_ajout_seul ON public.ent_cg_reception;
CREATE TRIGGER ent_cg_reception_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_reception
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_cg_reception_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reception_id UUID NOT NULL,
    commande_ligne_id UUID NOT NULL,
    quantite_conforme INTEGER NOT NULL CHECK (quantite_conforme BETWEEN 0 AND 1000000),
    quantite_ecart INTEGER NOT NULL DEFAULT 0 CHECK (quantite_ecart BETWEEN 0 AND 1000000),
    ecart_nature TEXT CHECK (ecart_nature IS NULL OR ecart_nature IN ('manquant', 'abime', 'non_conforme')),
    commentaire TEXT CHECK (commentaire IS NULL OR length(btrim(commentaire)) BETWEEN 1 AND 300),
    -- Alerte levée à l'enregistrement : la quantité reçue dépasse la quantité commandée.
    alerte TEXT CHECK (alerte IS NULL OR alerte IN ('surlivraison')),
    CONSTRAINT ent_cg_reception_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_reception_ligne_uq UNIQUE (etablissement_id, reception_id, commande_ligne_id),
    CONSTRAINT ent_cg_reception_ligne_quantite_chk CHECK (quantite_conforme + quantite_ecart > 0),
    CONSTRAINT ent_cg_reception_ligne_ecart_chk CHECK ((quantite_ecart = 0) = (ecart_nature IS NULL)),
    CONSTRAINT ent_cg_reception_ligne_reception_fk FOREIGN KEY (etablissement_id, reception_id)
        REFERENCES public.ent_cg_reception (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_reception_ligne_ligne_fk FOREIGN KEY (etablissement_id, commande_ligne_id)
        REFERENCES public.ent_cg_commande_ligne (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_reception_ligne_ajout_seul ON public.ent_cg_reception_ligne;
CREATE TRIGGER ent_cg_reception_ligne_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_reception_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_reception', 'ent_cg_reception_ligne']);

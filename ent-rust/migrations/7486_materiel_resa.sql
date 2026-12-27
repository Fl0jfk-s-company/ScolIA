-- 7486 — Socle 44, lot RM3 : retrait et retour du matériel réservé, conflits de panne (R-RM6), véhicules (conducteur
-- autorisé, carnet de bord), mise en place des salles. Aucun message automatique, aucun montant. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_materiel_resa_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    retrait_avance_minutes INTEGER NOT NULL DEFAULT 120 CHECK (retrait_avance_minutes BETWEEN 0 AND 1440),
    mise_en_place_jours SMALLINT NOT NULL DEFAULT 1 CHECK (mise_en_place_jours BETWEEN 0 AND 14),
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Le prêt court reste dans ent_materiel_pret ; son retour (par ici ou par le comptoir) se lit sur le prêt.
CREATE TABLE IF NOT EXISTS public.ent_materiel_resa_retrait (
    reservation_id UUID PRIMARY KEY REFERENCES public.ent_materiel_reservation (id) ON DELETE RESTRICT,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    pret_id UUID NOT NULL REFERENCES public.ent_materiel_pret (id) ON DELETE RESTRICT,
    retire_par UUID NOT NULL,
    retire_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    rendu_par UUID,
    constat_retour TEXT CHECK (constat_retour IS NULL OR constat_retour IN ('bon', 'abime', 'incomplet')),
    observation TEXT CHECK (observation IS NULL OR char_length(observation) <= 500)
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_resa_conflit (
    reservation_id UUID PRIMARY KEY REFERENCES public.ent_materiel_reservation (id) ON DELETE RESTRICT,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    motif TEXT NOT NULL CHECK (motif IN ('en_reparation', 'perdu', 'reforme')),
    detecte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    regle_le TIMESTAMPTZ,
    issue TEXT CHECK (issue IS NULL OR issue IN ('bien_revenu', 'remplace', 'annulee')),
    remplacement_id UUID REFERENCES public.ent_materiel_reservation (id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_resa_conflit_regle_chk CHECK ((regle_le IS NULL) = (issue IS NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_resa_vehicule (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    permis TEXT NOT NULL DEFAULT 'permis_b' CHECK (permis IN ('permis_b', 'permis_transport')),
    assurance_jusqu_au DATE,
    controle_jusqu_au DATE,
    PRIMARY KEY (etablissement_id, bien_id),
    CONSTRAINT ent_materiel_resa_vehicule_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_resa_carnet (
    reservation_id UUID PRIMARY KEY REFERENCES public.ent_materiel_reservation (id) ON DELETE RESTRICT,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    conducteur_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    km_depart INTEGER NOT NULL CHECK (km_depart >= 0),
    km_retour INTEGER,
    incident TEXT CHECK (incident IS NULL OR incident IN ('accrochage', 'panne', 'infraction', 'autre')),
    observation TEXT CHECK (observation IS NULL OR char_length(observation) <= 500),
    CONSTRAINT ent_materiel_resa_carnet_km_chk CHECK (km_retour IS NULL OR km_retour >= km_depart),
    CONSTRAINT ent_materiel_resa_carnet_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);

-- « Fait » vaut pour une version de la réservation : une réservation modifiée revient dans la liste.
CREATE TABLE IF NOT EXISTS public.ent_materiel_resa_mise_en_place (
    reservation_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_faite INTEGER NOT NULL,
    fait_par UUID NOT NULL,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_resa_mep_resa_fk FOREIGN KEY (etablissement_id, reservation_id)
        REFERENCES public.ent_agenda_reservation (etablissement_id, id) ON DELETE RESTRICT
);

-- R-RM6 : un bien qui quitte le service met ses réservations à venir (non retirées) en conflit ; son retour les règle.
CREATE OR REPLACE FUNCTION public.ent_materiel_resa_conflits() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.etat <> 'en_service' THEN
        INSERT INTO public.ent_materiel_resa_conflit (reservation_id, etablissement_id, motif)
        SELECT r.id, r.etablissement_id, NEW.etat FROM public.ent_materiel_reservation r
         WHERE r.etablissement_id = NEW.etablissement_id AND r.bien_id = NEW.id AND r.statut = 'confirmee' AND r.fin > now()
           AND NOT EXISTS (SELECT 1 FROM public.ent_materiel_resa_retrait t WHERE t.reservation_id = r.id)
        ON CONFLICT (reservation_id) DO UPDATE SET motif = EXCLUDED.motif, detecte_le = now(), regle_le = NULL, issue = NULL;
    ELSE
        UPDATE public.ent_materiel_resa_conflit c SET regle_le = now(), issue = 'bien_revenu'
          FROM public.ent_materiel_reservation r
         WHERE r.id = c.reservation_id AND c.etablissement_id = NEW.etablissement_id AND r.bien_id = NEW.id
           AND c.regle_le IS NULL;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_materiel_resa_conflits ON public.ent_materiel_bien;
CREATE TRIGGER ent_materiel_resa_conflits AFTER UPDATE OF etat ON public.ent_materiel_bien
    FOR EACH ROW WHEN (OLD.etat IS DISTINCT FROM NEW.etat) EXECUTE FUNCTION public.ent_materiel_resa_conflits();

CREATE OR REPLACE FUNCTION public.ent_materiel_resa_annulee() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    UPDATE public.ent_materiel_resa_conflit SET regle_le = now(), issue = 'annulee'
     WHERE reservation_id = NEW.id AND regle_le IS NULL;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_materiel_resa_annulee ON public.ent_materiel_reservation;
CREATE TRIGGER ent_materiel_resa_annulee AFTER UPDATE OF statut ON public.ent_materiel_reservation
    FOR EACH ROW WHEN (NEW.statut = 'annulee') EXECUTE FUNCTION public.ent_materiel_resa_annulee();

SELECT ent_rls_poser(ARRAY['ent_materiel_resa_reglage', 'ent_materiel_resa_retrait', 'ent_materiel_resa_conflit',
    'ent_materiel_resa_vehicule', 'ent_materiel_resa_carnet', 'ent_materiel_resa_mise_en_place']);

//! Choisir une salle libre sur le créneau d'un formulaire, et la réserver avec ce qu'on enregistre (programmes
//! d'interventions, événements). Le serveur décide : salles libres, droit de réserver, conflits.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::{NouvelleReservation, RechercheSalle, SalleDispo};
use ent_web_ui::{Bouton, Selection, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// La salle choisie (vide : aucune réservation) et les salles trouvées libres.
#[derive(Clone, Copy)]
pub struct ChoixSalle {
    pub salle: RwSignal<String>,
    libres: RwSignal<Vec<SalleDispo>>,
}

impl ChoixSalle {
    pub fn nouveau() -> Self {
        Self {
            salle: RwSignal::new(String::new()),
            libres: RwSignal::new(Vec::new()),
        }
    }

    pub fn vider(&self) {
        self.salle.set(String::new());
        self.libres.set(Vec::new());
    }

    /// Le nom de la salle choisie, pour le champ « lieu ».
    pub fn libelle(&self) -> Option<String> {
        let id = Uuid::parse_str(&self.salle.get_untracked()).ok()?;
        self.libres
            .get_untracked()
            .into_iter()
            .find(|s| s.salle_id == id)
            .map(|s| s.libelle)
    }

    /// La réservation à faire, si une salle est choisie et le créneau complet.
    pub fn reservation(
        &self,
        creneau: Option<RechercheSalle>,
        intitule: &str,
        categorie: &str,
    ) -> Option<NouvelleReservation> {
        let salle_id = Uuid::parse_str(&self.salle.get_untracked()).ok()?;
        let c = creneau?;
        Some(NouvelleReservation {
            salle_id,
            jour: c.jour,
            heure_debut: c.heure_debut,
            heure_fin: c.heure_fin,
            intitule: intitule.to_string(),
            matiere: None,
            classe: None,
            motif_categorie: Some(categorie.to_string()),
            effectif: None,
            mise_en_place: None,
            commentaire: None,
            pour_user_id: None,
            serie: None,
            confirmer_partiel: false,
        })
    }
}

/// Le créneau saisi, s'il est complet et dans le bon ordre.
pub fn creneau(jour: &str, debut: &str, fin: &str) -> Option<RechercheSalle> {
    let heure = |t: &str| NaiveTime::parse_from_str(t.trim(), "%H:%M").ok();
    let debut = heure(debut)?;
    Some(RechercheSalle {
        jour: NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d").ok()?,
        heure_debut: debut,
        heure_fin: heure(fin).filter(|f| *f > debut)?,
        capacite_min: None,
        type_salle: None,
    })
}

/// Réserve et dit le résultat. Appelé **après** l'enregistrement : un échec ici ne le perd pas.
pub async fn reserver(r: NouvelleReservation) -> String {
    match session::client().agenda_reserver_lieu(&r).await {
        Ok(x) if x.ecrit && x.occurrences.iter().all(|o| o.conflit.is_none()) => {
            "Enregistré, salle réservée.".to_string()
        }
        Ok(x) => format!(
            "Enregistré, mais la salle n'est pas réservée : {}",
            x.occurrences
                .iter()
                .filter_map(|o| o.conflit.clone())
                .collect::<Vec<_>>()
                .join(" ; ")
        ),
        Err(e) => format!("Enregistré, mais la salle n'est pas réservée : {e}"),
    }
}

#[component]
pub fn SallesLibres(
    choix: ChoixSalle,
    #[prop(into)] creneau: Callback<(), Option<RechercheSalle>>,
    id: &'static str,
) -> impl IntoView {
    // Chercher n'écrit rien : son propre retour, sans recharger l'écran (ce qui viderait la liste et le formulaire).
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <Bouton
            variante=Variante::Discret
            taille=Taille::Compacte
            on_click=Callback::new(move |_| {
                choix.vider();
                let Some(q) = creneau.run(()) else {
                    ecriture.lancer(async { Ok("Indiquez le jour, le début et la fin.".to_string()) });
                    return;
                };
                ecriture.lancer(async move {
                    let l = session::client().agenda_rechercher_salles(&q).await?;
                    let n = l.len();
                    choix.libres.set(l);
                    Ok(format!("{n} salle(s) libre(s) sur ce créneau."))
                });
            })
        >
            "Voir les salles libres"
        </Bouton>
        {move || {
            let libres = choix.libres.get();
            (!libres.is_empty()).then(|| {
                let mut o = vec![(String::new(), "Ne rien réserver".to_string())];
                o.extend(libres.iter().map(|s| (s.salle_id.to_string(), s.libelle.clone())));
                view! { <Selection id=id libelle="Réserver une salle" valeur=choix.salle options=o/> }
            })
        }}
        <RetourEcriture ecriture=ecriture/>
    }
}

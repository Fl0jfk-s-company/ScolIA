//! Attendus du jour à l'accueil (socle 19, lot AG9) : rendez-vous sur place et événements qui concernent les familles.
//! Le serveur retire les motifs et les titres confidentiels ; rien n'est déduit ici.

use chrono::NaiveDate;
use ent_types::agenda::AttenduAccueil;
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

/// Plage horaire affichée.
pub fn plage(e: &AttenduAccueil) -> String {
    match (e.heure_debut, e.heure_fin) {
        (Some(d), Some(f)) => format!("{}–{}", d.format("%H:%M"), f.format("%H:%M")),
        _ => "Journée".to_string(),
    }
}

/// Qui est attendu : des noms (rendez-vous) ou un nombre de familles (événement).
pub fn qui(e: &AttenduAccueil) -> Option<String> {
    if !e.attendus.is_empty() {
        Some(format!("Attendu : {}", e.attendus.join(", ")))
    } else if e.nb_familles > 0 {
        Some(format!("Familles invitées : {}", e.nb_familles))
    } else {
        None
    }
}

#[component]
pub fn PageAccueilJour() -> impl IntoView {
    // Vide : aujourd'hui, décidé par le serveur (fuseau de l'établissement).
    let jour = RwSignal::new(String::new());
    let donnees = LocalResource::new(move || {
        let j = jour.get().parse::<NaiveDate>().ok();
        async move { session::client().agenda_accueil_jour(j).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <Title text="Attendus du jour"/>
        <EnTetePage
            surtitre="Accueil".to_string()
            titre="Attendus du jour".to_string()
            sous_titre="Rendez-vous sur place et événements avec les familles. Aucun motif n'est affiché.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="acc-jour" libelle="Autre jour (vide : aujourd'hui)" genre="date" valeur=jour/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la liste…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let titre = date_longue(l.jour);
                if l.elements.is_empty() {
                    view! { <h2>{titre}</h2><EtatVide titre="Personne n'est attendu" message="Aucun rendez-vous sur place ni événement ce jour-là."/> }.into_any()
                } else {
                    view! {
                        <h2>{titre}</h2>
                        <ul class="agd-elements">
                            {l.elements.into_iter().map(|e| view! { <LigneAttendu e=e ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
        }}
    }
}

#[component]
fn LigneAttendu(e: AttenduAccueil, ecriture: Ecriture) -> impl IntoView {
    let heure = plage(&e);
    let attendus = qui(&e);
    view! {
        <li class="agd-element" class:agd-element--annule=e.annule>
            <span class="agd-element__heure">{heure}</span>
            <span class="agd-element__titre">{e.libelle}</span>
            {e.lieu.map(|l| view! { <span class="agd-element__lieu texte-attenue">{l}</span> })}
            {attendus.map(|a| view! { <span>{a}</span> })}
            {e.alerte.map(|a| view! { <p role="alert">{a}</p> })}
            {match (e.rdv_id, e.arrivee) {
                (_, Some(h)) => Some(view! { <Badge libelle=format!("Arrivé à {}", h.format("%H:%M")) ton=TonEtat::Ok/> }.into_any()),
                (Some(id), None) if !e.annule => Some(view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().agenda_accueil_arrivee(id).await?;
                            Ok("Arrivée notée, l'hôte est prévenu.".to_string())
                        }))>
                        "Est arrivé"
                    </Bouton>
                }.into_any()),
                _ => None,
            }}
            {e.hote_nom.map(|h| view! { <span class="texte-attenue">{format!("À prévenir : {h}")}</span> })}
            <span class="agd-element__badges">
                {e.annule.then(|| view! { <Badge libelle="Annulé" ton=TonEtat::Mal/> })}
                {e.confidentiel.then(|| view! { <Badge libelle="Confidentiel"/> })}
            </span>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    #[test]
    fn plage_et_attendus() {
        let mut e = AttenduAccueil {
            genre: "rendez_vous".into(),
            heure_debut: NaiveTime::from_hms_opt(9, 0, 0),
            heure_fin: NaiveTime::from_hms_opt(9, 30, 0),
            libelle: "Rendez-vous".into(),
            lieu: None,
            hote_nom: None,
            attendus: vec!["Mme A".into(), "M. B".into()],
            nb_familles: 0,
            confidentiel: true,
            annule: false,
            rdv_id: None,
            arrivee: None,
            alerte: None,
        };
        assert_eq!(plage(&e), "09:00–09:30");
        assert_eq!(qui(&e).as_deref(), Some("Attendu : Mme A, M. B"));
        e.attendus.clear();
        e.heure_debut = None;
        assert_eq!(plage(&e), "Journée");
        assert_eq!(qui(&e), None);
    }
}

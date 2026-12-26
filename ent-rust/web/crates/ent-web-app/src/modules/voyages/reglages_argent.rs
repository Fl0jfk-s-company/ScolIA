//! Réglages de l'argent des sorties : qui encaisse, chèques-vacances, alerte avant un acompte.

use ent_types::voyages::ReglagesArgentSortieDto;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Jours d'alerte saisis : de 1 à 90, comme le serveur.
pub fn jours_alerte(texte: &str) -> Result<i32, String> {
    match texte.trim().parse::<i32>() {
        Ok(n) if (1..=90).contains(&n) => Ok(n),
        _ => Err("L'alerte se règle de 1 à 90 jours.".to_string()),
    }
}

#[component]
pub fn PageReglagesArgent() -> impl IntoView {
    let reglages =
        LocalResource::new(|| async { session::client().reglages_argent_sorties().await });
    let recharger = Callback::new(move |_| reglages.refetch());
    view! {
        <Title text="Argent des sorties : réglages"/>
        <EnTetePage
            titre="Argent des sorties".to_string()
            sous_titre="Les règles de votre établissement pour encaisser et suivre les acomptes.".to_string()
        />
        {move || match reglages.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(r)) => view! { <Formulaire reglages=r recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Formulaire(reglages: ReglagesArgentSortieDto, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let collecte = RwSignal::new(reglages.collecte_organisateur);
    let cheques = RwSignal::new(reglages.cheques_vacances);
    let jours = RwSignal::new(reglages.alerte_acompte_jours.to_string());
    let erreur = RwSignal::new(None::<String>);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match jours_alerte(&jours.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                let r = ReglagesArgentSortieDto {
                    collecte_organisateur: collecte.get_untracked(),
                    cheques_vacances: cheques.get_untracked(),
                    alerte_acompte_jours: n,
                };
                ecriture.lancer(async move {
                    session::client()
                        .definir_reglages_argent_sorties(&r)
                        .await?;
                    Ok("Réglages enregistrés.".to_string())
                });
            }
        }
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form class="reg-section" on:submit=enregistrer>
            <Case id="voy-collecte" libelle="L'organisateur de la sortie peut recevoir les versements" coche=collecte/>
            <Case id="voy-cheques" libelle="Les chèques-vacances sont acceptés" coche=cheques/>
            <ChampTexte id="voy-alerte" libelle="Alerter avant l'échéance d'un acompte (jours)" valeur=jours genre="number"/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton soumettre=true variante=Variante::Primaire>"Enregistrer"</Bouton>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jours_d_alerte_bornes_comme_au_serveur() {
        assert_eq!(jours_alerte(" 14 "), Ok(14));
        assert!(jours_alerte("0").is_err());
        assert!(jours_alerte("91").is_err());
    }
}

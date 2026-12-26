//! Candidatures d'un poste (`rh.recruter`) : saisie minimale, décision unique, fermeture du poste, purge à l'échéance.

use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Candidats(poste: Uuid, ouvert: bool, on_ferme: Callback<()>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_candidats(poste).await }
    });
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let contact = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let (n, p, c) = (
            nom.get_untracked(),
            prenom.get_untracked(),
            contact.get_untracked(),
        );
        ecriture.lancer(async move {
            if n.trim().is_empty() || p.trim().is_empty() {
                return Err(ApiError::Invalide(
                    "Nom et prénom sont obligatoires.".into(),
                ));
            }
            let c = Some(c.trim()).filter(|c| !c.is_empty());
            session::client()
                .rh_candidat_ajouter(poste, n.trim(), p.trim(), c, aujourdhui())
                .await?;
            nom.set(String::new());
            prenom.set(String::new());
            contact.set(String::new());
            Ok("Candidature enregistrée.".to_string())
        });
    });
    let decider = move |id: Uuid, retenu: bool| {
        ecriture.lancer(async move {
            session::client().rh_candidat_decider(id, retenu).await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let fermer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .rh_poste_fermer(poste, aujourdhui())
                .await?;
            on_ferme.run(());
            Ok("Poste fermé.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des candidatures…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune candidature" message="Rien de reçu pour ce poste."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="rhe-liste">
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <li class="rhe-ligne">
                                <strong>{format!("{} {}", c.prenom, c.nom)}</strong>
                                <span>{c.contact.clone()}</span>
                                <span>{match c.statut.as_str() { "retenu" => "Retenu", "non_retenu" => "Non retenu", _ => "Reçu" }}</span>
                                <span class="texte-attenue">{format!("Effacé à partir du {}", c.purger_le.format("%d/%m/%Y"))}</span>
                                {(c.statut == "recu").then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider(id, true))>"Retenir"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| decider(id, false))>"Ne pas retenir"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {ouvert.then(|| view! {
            <div class="rhe-actions">
                <ChampTexte id=format!("rr-nom-{poste}") libelle="Nom" valeur=nom/>
                <ChampTexte id=format!("rr-prenom-{poste}") libelle="Prénom" valeur=prenom/>
                <ChampTexte id=format!("rr-contact-{poste}") libelle="Contact (facultatif)" valeur=contact/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter la candidature"</Bouton>
                <Bouton variante=Variante::Discret on_click=fermer>"Fermer le poste"</Bouton>
            </div>
        })}
    }
}

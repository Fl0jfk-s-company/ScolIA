//! Sous les valeurs d'un indicateur : les commentaires de contexte de la période (grève, épidémie…), l'export CSV et le journal des exports.
//! Droits et masquage sont ceux du serveur ; l'écran ne fait que proposer ce que le droit du lecteur permet.

use ent_types::pilotage::{CommenterBody, SignalementSaisie};
use ent_web_ui::{Bouton, Case, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn Contexte(code: String, periode: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let commentaires =
        LocalResource::new(
            move || async move { session::client().pil_commentaires(periode).await },
        );
    let exports = LocalResource::new(move || async move {
        if moteur.get().a_etablissement("pilotage.exporter")
            || moteur.get().a_etablissement("pilotage.parametrer")
        {
            session::client().pil_exports().await.map(Some)
        } else {
            Ok(None)
        }
    });
    let destinataires = LocalResource::new(move || async move {
        if moteur.get().a_etablissement("pilotage.exporter") {
            session::client().pil_destinataires().await
        } else {
            Ok(Vec::new())
        }
    });
    let destinataire = RwSignal::new(String::new());
    let inquietude = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let pour_indicateur = RwSignal::new(true);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        commentaires.refetch();
        exports.refetch();
    }));
    let code = StoredValue::new(code);
    let exporter = Callback::new(move |_| {
        ecriture.lancer(async move {
            let c = code.get_value();
            let pour = Uuid::parse_str(&destinataire.get_untracked()).ok();
            let octets = session::client().pil_export(&c, periode, pour).await?;
            enregistrer_telechargement(&format!("pilotage-{c}.csv"), "text/csv", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Fichier exporté. L'export est inscrit au journal.".to_string())
        });
    });
    let publier = Callback::new(move |_| {
        let b = CommenterBody {
            periode_id: periode,
            indicateur_code: pour_indicateur.get_untracked().then(|| code.get_value()),
            texte: texte.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_commenter(&b).await?;
            texte.set(String::new());
            Ok("Commentaire ajouté.".to_string())
        });
    });
    let signaler = Callback::new(move |_| {
        let b = SignalementSaisie {
            indicateur_code: code.get_value(),
            motif: inquietude.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_signaler(&b).await?;
            inquietude.set(String::new());
            Ok("Signalement envoyé à la personne qui règle le pilotage.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match destinataires.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let mut options = vec![(String::new(), "Usage interne".to_string())];
                options.extend(l.into_iter().map(|d| (d.id.to_string(), format!("{} ({})", d.libelle, d.base_legale))));
                Some(view! { <Selection id="pil-destinataire" libelle="Destinataire du fichier" valeur=destinataire options=options/> })
            }
            _ => None,
        }}
        {move || moteur.get().a_etablissement("pilotage.exporter").then(|| view! {
            <p class="champ-aide">"L'export demande une connexion par passkey de moins de 15 minutes."</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=exporter>"Exporter en CSV"</Bouton>
        })}
        <h3>"Contexte de la période"</h3>
        {move || match commentaires.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des commentaires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| commentaires.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let visibles: Vec<_> = l.into_iter().filter(|c| c.indicateur_code.as_deref().is_none_or(|x| x == code.get_value())).collect();
                if visibles.is_empty() {
                    return view! { <p>"Aucun commentaire sur cette période."</p> }.into_any();
                }
                view! { <ul class="voy-liste voy-liste--simple">
                    {visibles.into_iter().map(|c| {
                        let id = c.id;
                        view! { <li>
                            <p>{c.texte}</p>
                            <p class="champ-aide">{format!("{}, le {}{}", c.auteur, c.date, if c.indicateur_code.is_none() { " (toute la période)" } else { "" })}</p>
                            {move || moteur.get().a_etablissement("pilotage.commenter").then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().pil_retirer_commentaire(id).await?;
                                        Ok("Commentaire retiré.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            })}
                        </li> }
                    }).collect_view()}
                </ul> }.into_any()
            }
        }}
        {move || moteur.get().a_etablissement("pilotage.commenter").then(|| view! {
            <ZoneTexte id="pil-commentaire" libelle="Ajouter un commentaire" aide="Pour expliquer un chiffre. Aucun nom d'élève ni de personnel." valeur=texte/>
            <Case id="pil-commentaire-indicateur" libelle="Seulement pour cet indicateur" coche=pour_indicateur/>
            <Bouton en_cours=ecriture.en_cours on_click=publier>"Ajouter"</Bouton>
        })}
        <details>
            <summary>"Un chiffre permet-il de reconnaître quelqu'un ?"</summary>
            <ZoneTexte id="pil-signalement" libelle="Ce qui vous inquiète" aide="Sans écrire le nom de la personne." valeur=inquietude/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=signaler>"Signaler"</Bouton>
        </details>
        {move || match exports.get() {
            Some(Ok(Some(l))) if !l.is_empty() => Some(view! {
                <details>
                    <summary>"Journal des exports"</summary>
                    <ul>
                        {l.into_iter().map(|e| view! { <li>{{
                            let pour = e.destinataire.map_or_else(String::new, |d| format!(", pour {d}"));
                            format!("{} : {} ({}, {}{pour})", e.date, e.auteur, e.indicateur_code, e.periode)
                        }}</li> }).collect_view()}
                    </ul>
                </details>
            }),
            _ => None,
        }}
    }
}

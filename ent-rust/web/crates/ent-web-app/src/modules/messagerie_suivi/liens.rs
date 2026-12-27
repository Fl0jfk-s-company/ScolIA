//! Liens à vérifier (`/web/messages/liens-a-verifier`, D25) : un lien familial a été créé après, ou porte le nom visé par, une
//! interdiction posée par libellé, quel qu'en soit l'objet. La direction décide, pour chaque lien, si la
//! personne liée est visée (l'espace famille reste fermé) ou non (il s'ouvre), avec un
//! motif conservé au journal. Seul l'élève est nommé : aucun nom de parent, aucune adresse, aucun
//! détail de l'interdiction n'est affiché ici.

use std::collections::HashMap;

use ent_web_api::LienAVerifier;
use ent_web_ui::{
    Alerte, Annonce, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{cle_lien, preparer_motif, resume_liens, DecisionLien};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageLiensAVerifier() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        let liens = session::client().liens_a_verifier().await?;
        // Les noms d'élèves se chargent à part : un échec ne cache pas la liste.
        let ids: Vec<_> = liens.iter().map(|l| l.eleve_id).collect();
        let noms: HashMap<_, _> = if ids.is_empty() {
            HashMap::new()
        } else {
            session::client()
                .messagerie_libelles_eleves(&ids)
                .await
                .map(|v| v.into_iter().map(|e| (e.id, e.label)).collect())
                .unwrap_or_default()
        };
        Ok::<_, ent_web_api::ApiError>((liens, noms))
    });
    let annonce = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let courant = RwSignal::new(None::<LienAVerifier>);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let recharger = Callback::new(move |_| {
        ouvert.set(false);
        liste.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    Effect::new(move |_| {
        if let Some(Ok((l, _))) = liste.get() {
            annonce.set(resume_liens(l.len()));
        }
    });
    let ouvrir = Callback::new(move |l: LienAVerifier| {
        motif.set(String::new());
        erreur.set(None);
        courant.set(Some(l));
        ouvert.set(true);
    });
    let decider = move |d: DecisionLien| {
        let Some(l) = courant.get_untracked() else {
            return;
        };
        match preparer_motif(&motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(m) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .verifier_lien_messagerie(l.lien_id, l.interdiction_id, d.confirmer(), &m)
                        .await
                        .map(|()| d.confirmation().to_string())
                });
            }
        }
    };
    view! {
        <Title text="Liens à vérifier"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Liens à vérifier".to_string()
            sous_titre="Une interdiction posée sur un simple nom peut viser ce lien (créé après elle, ou responsable portant ce nom) : les envois et l'espace famille restent fermés tant que vous n'avez pas décidé.".to_string()
        />
        <Annonce message=annonce/>
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des liens…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }
                    .into_any()
            }
            Some(Ok((l, _))) if l.is_empty() => {
                view! { <EtatVide titre=resume_liens(0) message="Aucun lien récent n'est concerné par une interdiction.".to_string()/> }
                    .into_any()
            }
            Some(Ok((l, noms))) => {
                view! {
                    <p class="msg-suivi-compteur">{resume_liens(l.len())}</p>
                    <ul class="msg-suivi-liste">
                        {l
                            .into_iter()
                            .map(|lien| {
                                let nom = noms
                                    .get(&lien.eleve_id)
                                    .cloned()
                                    .unwrap_or_else(|| "Élève non listé".to_string());
                                let ouvert_lien = lien.clone();
                                view! {
                                    <li class="msg-suivi-ligne" data-cle=cle_lien(&lien)>
                                        <span class="msg-suivi-sujet">{format!("Nouveau lien pour {nom}")}</span>
                                        <span class="msg-suivi-eleve">{format!("créé {}", date_heure_paris(lien.cree_le))}</span>
                                        <Bouton
                                            variante=Variante::Secondaire
                                            libelle_accessible=format!("Décider pour le lien de {nom}")
                                            on_click=Callback::new(move |_| ouvrir.run(ouvert_lien.clone()))
                                        >
                                            "Décider"
                                        </Bouton>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }
        }}
        <Dialogue ouvert=ouvert titre="Décider pour ce lien" id="liens-decision">
            <p>
                "La personne liée est-elle visée par l'interdiction ? Votre décision et son motif sont conservés au journal."
            </p>
            <ChampTexte id="liens-motif" libelle="Motif de la décision" valeur=motif requis=true desactive=occupe/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                    "Retour"
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| decider(DecisionLien::NonVisee))>
                    "Personne non visée : rétablir le lien"
                </Bouton>
                <Bouton variante=Variante::Danger en_cours=occupe on_click=Callback::new(move |_| decider(DecisionLien::Visee))>
                    "Personne visée : garder le lien coupé"
                </Bouton>
            </div>
        </Dialogue>
    }
}

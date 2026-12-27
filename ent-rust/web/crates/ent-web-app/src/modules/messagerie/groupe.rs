//! Envoi à plusieurs familles (`/web/messages/groupe`) : une conversation par foyer. L'aperçu chiffre ce qui
//! partira ; rien n'est envoyé avant la confirmation, et le serveur refuse un texte modifié entre les deux.

use ent_web_api::{ApercuLotMessages, EleveTrouve};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Taille, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{phrase_apercu_lot, valider_message};
use super::traiter_echec;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn PageEnvoiGroupe() -> impl IntoView {
    let choisis: RwSignal<Vec<(Uuid, String)>> = RwSignal::new(Vec::new());
    let requete = RwSignal::new(String::new());
    let trouves: RwSignal<Vec<EleveTrouve>> = RwSignal::new(Vec::new());
    let erreur_recherche = RwSignal::new(None::<String>);
    let sujet = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    // L'aperçu porte le texte sur lequel il a été calculé.
    let apercu: RwSignal<Option<(ApercuLotMessages, String, String)>> = RwSignal::new(None);
    let erreur_saisie = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = requete.get_untracked();
        erreur_recherche.set(None);
        spawn_local(async move {
            match session::client().messagerie_chercher_eleves(&q).await {
                Ok(l) => trouves.set(l),
                Err(e) => erreur_recherche.set(Some(traiter_echec(&e))),
            }
        });
    };
    let preparer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let ids: Vec<Uuid> = choisis.with_untracked(|c| c.iter().map(|x| x.0).collect());
        let s = sujet.get_untracked().trim().to_string();
        if ids.is_empty() || s.is_empty() {
            erreur_saisie.set(Some("Choisissez des élèves et un objet.".into()));
            return;
        }
        let c = match valider_message(&corps.get_untracked()) {
            Ok(c) => c,
            Err(m) => {
                erreur_saisie.set(Some(m));
                return;
            }
        };
        erreur_saisie.set(None);
        ecriture.lancer(async move {
            let a = session::client().apercu_lot_messages(&ids, &s, &c).await?;
            apercu.set(Some((a, s, c)));
            Ok("Aperçu prêt : vérifiez avant d'envoyer.".to_string())
        });
    };
    let envoyer = Callback::new(move |_: ()| {
        let Some((a, s, c)) = apercu.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .confirmer_lot_messages(a.lot_id, &s, &c)
                .await?;
            apercu.set(None);
            choisis.set(Vec::new());
            sujet.set(String::new());
            corps.set(String::new());
            Ok(format!("{} conversation(s) ouverte(s).", a.nb_fils))
        });
    });

    view! {
        <Title text="Écrire à plusieurs familles"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Écrire à plusieurs familles".to_string()
            sous_titre="Chaque foyer reçoit sa propre conversation et ne voit pas les autres.".to_string()
        />
        <form class="msg-eleve__recherche carte" role="search" on:submit=chercher novalidate>
            <ChampTexte id="grp-q" libelle="Ajouter un élève (nom, prénom ou classe)" valeur=requete genre="search" erreur=erreur_recherche autocomplete="off"/>
            <Bouton soumettre=true>"Rechercher"</Bouton>
        </form>
        <ul class="msg-suivi-liste">
            {move || trouves.get().into_iter().map(|e| {
                let libelle = format!("{} {} {}", e.prenom, e.nom, e.classe.clone().unwrap_or_default());
                let ajout = libelle.clone();
                let id = e.id;
                view! {
                    <li>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                            choisis.update(|c| if !c.iter().any(|x| x.0 == id) { c.push((id, ajout.clone())) });
                            apercu.set(None);
                        })>{format!("Ajouter {libelle}")}</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
        <section aria-labelledby="grp-choisis">
            <h2 id="grp-choisis">{move || format!("Élèves choisis : {}", choisis.with(Vec::len))}</h2>
            <ul class="msg-suivi-liste">
                {move || choisis.get().into_iter().map(|(id, libelle)| view! {
                    <li>
                        <span>{libelle}</span>
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                            choisis.update(|c| c.retain(|x| x.0 != id));
                            apercu.set(None);
                        })>"Retirer"</Bouton>
                    </li>
                }).collect_view()}
            </ul>
        </section>
        <form class="msg-suivi-formulaire" on:submit=preparer novalidate on:input=move |_| apercu.set(None)>
            <ChampTexte id="grp-sujet" libelle="Objet" valeur=sujet desactive=occupe/>
            <ZoneTexte id="grp-corps" libelle="Message" valeur=corps desactive=occupe/>
            {move || erreur_saisie.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="msg-suivi-actions">
                <Bouton soumettre=true en_cours=occupe>"Voir ce qui partira"</Bouton>
            </div>
        </form>
        {move || apercu.get().map(|(a, _, _)| view! {
            <section class="carte" aria-label="Aperçu de l'envoi">
                <p>{phrase_apercu_lot(&a)}</p>
                <div class="msg-suivi-actions">
                    <Bouton en_cours=occupe on_click=Callback::new(move |_| envoyer.run(()))>"Confirmer l'envoi"</Bouton>
                </div>
            </section>
        })}
    }
}

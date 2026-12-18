//! « Mes accompagnés » (socle 35, W2) : `/web/inclusion/mes-accompagnes`. Les élèves que j'accompagne (affectation en
//! cours) : type d'accompagnement, plages dans la semaine et mesures du catalogue (jamais de diagnostic). Les notes
//! (ce qui aide l'élève en classe, 600 caractères au plus) se chargent **à la demande** : chaque lecture est tracée
//! côté serveur, donc ni préchargement ni rafraîchissement automatique. Le serveur refuse une note qui nomme un
//! trouble ou un diagnostic ; l'écran affiche son message tel quel.

use ent_types::inclusion::{MonAccompagneDto, NoteAccompagnementDto};
use ent_web_ui::{Alerte, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::accompagnes_modele::{
    compteur, libelle_type, nom_complet, phrase_plage, plages_ordonnees, trier, verifier_note,
};
use super::modeles_modele::resultat_incertain;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageMesAccompagnes() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_mes_accompagnes().await });
    view! {
        <Title text="Mes accompagnés"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Mes accompagnés".to_string()
            sous_titre="Les élèves que vous accompagnez : plages, mesures et notes.".to_string()
        />
        <Alerte
            niveau=Niveau::Info
            titre="Ces informations sont confidentielles. Chaque consultation est enregistrée."
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos accompagnés…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun élève accompagné" message="Aucune affectation en cours ne vous est attribuée."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {trier(&l).into_iter().cloned().map(|a| view! { <li class="jvs-ligne"><Fiche a=a/></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Fiche(a: MonAccompagneDto) -> impl IntoView {
    let nom = nom_complet(&a);
    let plages: Vec<String> = plages_ordonnees(&a).into_iter().map(phrase_plage).collect();
    let titre_id = format!("inc-acc-{}", a.accompagnement_id);
    let pour = titre_id.clone();
    view! {
        <article aria-labelledby=pour>
            <h3 id=titre_id class="vs-section-titre">{nom.clone()}</h3>
            <p>{libelle_type(&a.type_accompagnement)}</p>
            <h4>"Plages"</h4>
            {if plages.is_empty() {
                view! { <p class="texte-attenue">"Aucune plage définie."</p> }.into_any()
            } else {
                view! { <ul>{plages.into_iter().map(|p| view! { <li>{p}</li> }).collect_view()}</ul> }.into_any()
            }}
            <h4>"Mesures"</h4>
            {if a.mesures.is_empty() {
                view! { <p class="texte-attenue">"Aucune mesure en vigueur."</p> }.into_any()
            } else {
                view! { <ul>{a.mesures.iter().map(|m| view! { <li>{m.libelle.clone()}</li> }).collect_view()}</ul> }.into_any()
            }}
            <Notes accompagnement=a.accompagnement_id nom=nom/>
        </article>
    }
}

/// Notes d'un accompagnement : rien n'est lu tant que la personne ne le demande pas.
#[component]
fn Notes(accompagnement: Uuid, nom: String) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let notes = RwSignal::new(None::<Result<Vec<NoteAccompagnementDto>, String>>);
    let chargement = RwSignal::new(false);
    let charger = move || {
        if chargement.get_untracked() {
            return;
        }
        chargement.set(true);
        spawn_local(async move {
            let r = session::client()
                .inclusion_notes_accompagnement(accompagnement)
                .await
                .map_err(message_echec);
            notes.set(Some(r));
            chargement.set(false);
        });
    };
    let nom_bouton = nom.clone();
    view! {
        {move || if ouvert.get() {
            view! { <Edition accompagnement=accompagnement notes=notes charger=Callback::new(move |_| charger()) chargement=chargement/> }.into_any()
        } else {
            let nom = nom_bouton.clone();
            view! {
                <Bouton
                    variante=Variante::Secondaire
                    libelle_accessible=format!("Voir les notes de {nom}")
                    on_click=Callback::new(move |_| { ouvert.set(true); charger(); })
                >
                    "Voir les notes"
                </Bouton>
            }.into_any()
        }}
    }
}

#[component]
fn Edition(
    accompagnement: Uuid,
    notes: RwSignal<Option<Result<Vec<NoteAccompagnementDto>, String>>>,
    charger: Callback<()>,
    chargement: RwSignal<bool>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let incertain = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        texte.set(String::new());
        charger.run(());
    }));
    let envoyer = move |_| match verifier_note(&texte.get_untracked()) {
        Err(m) => erreur.set(Some(m.to_string())),
        Ok(t) => {
            erreur.set(None);
            incertain.set(false);
            ecriture.lancer(async move {
                match session::client()
                    .inclusion_noter_accompagnement(accompagnement, &t)
                    .await
                {
                    Ok(()) => Ok("Note ajoutée.".to_string()),
                    Err(e) => {
                        // La note a pu être créée malgré l'erreur : on recharge avant tout nouvel essai.
                        if resultat_incertain(&e) {
                            incertain.set(true);
                            charger.run(());
                        }
                        Err(e)
                    }
                }
            });
        }
    };
    view! {
        <h4>"Notes"</h4>
        {move || match notes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des notes…"/> }.into_any(),
            Some(Err(m)) => view! {
                <Alerte niveau=Niveau::Erreur titre=m/>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || chargement.get()) on_click=Callback::new(move |_| charger.run(()))>"Réessayer"</Bouton>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune note pour le moment."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|n| view! {
                        <li class="jvs-ligne">
                            <span class="texte-attenue">{date_heure_paris(n.cree_le)}</span>
                            <div class="inc-texte">{n.texte}</div>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <RetourEcriture ecriture=ecriture/>
        {move || incertain.get().then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="La note a peut-être été ajoutée malgré l'erreur : vérifiez la liste avant de réessayer."/>
        })}
        <ZoneTexte
            id=format!("inc-note-{accompagnement}")
            libelle="Nouvelle note : ce qui aide l'élève en classe"
            valeur=texte
            aide="600 caractères au plus. Décrivez ce qui aide en classe, sans nommer de trouble ni de diagnostic."
            erreur=erreur
        />
        <p class="texte-attenue" aria-live="polite">{move || compteur(&texte.get())}</p>
        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(envoyer)>
            "Ajouter la note"
        </Bouton>
    }
}

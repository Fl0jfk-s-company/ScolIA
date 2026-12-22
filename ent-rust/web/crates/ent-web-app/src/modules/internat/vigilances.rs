//! Vigilances de l'internat (socle 41, lot I4) : suivi rapproché, premier mois, accompagnement du
//! coucher. Pose codée (aucun texte libre), revue hebdomadaire, levée ; ouverture du circuit
//! « préoccupation » du socle 36 sans aucun contenu.
//!
//! Routes d'`ent-api/src/internat_vie.rs`. Le serveur décide des droits et du périmètre.

use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_vigilances::{
    composer_vigilance, etat_vigilance, libelle_code, peut_agir, triees, CODES_VIGILANCE,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

#[component]
pub fn PageInternatVigilances() -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let liste = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some((id, _)) => session::client()
                    .vigilances_eleve_internat(id)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let (code, au) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<super::modele_commun::ErreurChamp>::new());
    let erreur_de = move |champ: &'static str| {
        Signal::derive(move || {
            erreurs.with(|e| e.iter().find(|(c, _)| c == champ).map(|(_, m)| m.clone()))
        })
    };
    let codes: Vec<(String, String)> = std::iter::once((String::new(), "— choisir —".to_string()))
        .chain(
            CODES_VIGILANCE
                .iter()
                .map(|(c, l)| (c.to_string(), l.to_string())),
        )
        .collect();
    let poser = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_vigilance(
            eleve.get_untracked().map(|(i, _)| i),
            &code.get_untracked(),
            &au.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    session::client().poser_vigilance_internat(&corps).await?;
                    Ok("Vigilance posée : revue hebdomadaire à prévoir.".to_string())
                });
            }
        }
    });

    view! {
        <Title text="Vigilances de l'internat"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Vigilances".to_string()
            sous_titre="Un suivi codé, relu chaque semaine, levé quand il n'a plus lieu d'être. Aucun texte libre, aucune information de santé.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><a href=navigation::INTERNAT>"La nuit"</a></p>
        {move || match eleve.get() {
            None => view! {
                <RechercheEleve id="vig-eleve-q" libelle="Rechercher un interne (nom, prénom ou classe)"
                    action="Voir les vigilances de"
                    on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
            }.into_any(),
            Some((id, nom)) => {
                let codes = codes.clone();
                view! {
                <p><strong>{nom}</strong>" "
                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible="Changer d'élève"
                        on_click=Callback::new(move |_| eleve.set(None))>"Changer d'élève"</Bouton></p>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des vigilances…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(None)) => ().into_any(),
                    Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucune vigilance" message="Aucune vigilance n'est posée sur cet élève."/> }.into_any(),
                    Some(Ok(Some(l))) => view! {
                        <ul class="jvs-liste">
                            {triees(&l).into_iter().map(|v| {
                                let vid = v.id;
                                let agir = peut_agir(&v);
                                let etat = etat_vigilance(&v);
                                let ton = if !v.active { TonEtat::Neutre } else if v.a_reviser { TonEtat::Avertissement } else { TonEtat::Ok };
                                let libelle = libelle_code(&v.code);
                                view! {
                                    <li class="jvs-ligne">
                                        <strong>{libelle.clone()}</strong>
                                        <span class="texte-attenue">{format!("depuis le {}", v.du.format("%d/%m/%Y"))}{v.au.map(|a| format!(" jusqu'au {}", a.format("%d/%m/%Y")))}</span>
                                        <Badge libelle=etat ton=ton/>
                                        {move || (agir && moteur.get().peut_gerer_internat()).then(|| {
                                            let (a, b) = (libelle.clone(), libelle.clone());
                                            view! {
                                                <div class="ra-actions">
                                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                        libelle_accessible=format!("Enregistrer la revue : {a}")
                                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                            session::client().reviser_vigilance_internat(vid).await?;
                                                            Ok("Revue enregistrée.".to_string())
                                                        }))>
                                                        "Revue faite"
                                                    </Bouton>
                                                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                                        libelle_accessible=format!("Lever la vigilance : {b}")
                                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                            session::client().lever_vigilance_internat(vid).await?;
                                                            Ok("Vigilance levée.".to_string())
                                                        }))>
                                                        "Lever"
                                                    </Bouton>
                                                </div>
                                            }
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
                {move || moteur.get().peut_gerer_internat().then(|| {
                    let codes = codes.clone();
                    view! {
                        <h2 class="vs-section-titre">"Poser une vigilance"</h2>
                        <form class="ra-formulaire" on:submit=move |ev| poser.run(ev) novalidate aria-label="Poser une vigilance">
                            <Selection id="vig-code" libelle="Type" valeur=code options=codes requis=true erreur=erreur_de("vig-code")/>
                            <ChampTexte id="vig-au" libelle="Jusqu'au (facultatif, sinon jusqu'à la levée)" valeur=au genre="date" erreur=erreur_de("vig-au")/>
                            <Bouton soumettre=true en_cours=ecriture.en_cours>"Poser la vigilance"</Bouton>
                        </form>
                    }
                })}
                {move || moteur.get().peut_declarer_evenement_internat().then(|| {
                    view! {
                        <h2 class="vs-section-titre">"Une préoccupation ?"</h2>
                        <Alerte niveau=Niveau::Info titre="Cela ouvre le circuit de signalement de la vie scolaire. N'écrivez rien ici : le contenu se traite dans ce circuit, pas dans l'internat.".to_string()/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().ouvrir_preoccupation_internat(id).await?;
                                Ok("Circuit ouvert : l'équipe concernée est prévenue.".to_string())
                            }))>
                            "Ouvrir une préoccupation"
                        </Bouton>
                    }
                })}
            }.into_any()
            }
        }}
    }
}

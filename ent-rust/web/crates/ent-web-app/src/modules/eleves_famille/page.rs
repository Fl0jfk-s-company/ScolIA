//! E9f — page « Informations de mon enfant » (`/web/mes-informations`). La famille choisit l'information
//! à corriger parmi celles que l'établissement ouvre, propose la valeur, puis suit la décision du
//! secrétariat. Elle ne voit jamais la valeur actuelle de la fiche.

use ent_types::propositions::{DeposerPropositionBody, PropositionDto};
use ent_web_api::Enfant;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    aide_saisie, champs_demandables, libelle_motif, libelle_statut, message_depot, resume_demandes,
    ton_statut, type_saisie, valeur_proposee,
};
use crate::composants_metier::champs_fiche::{libelle_champ, valeur_affichee};
use crate::composants_metier::choix_enfant::{enfant_choisi, ChoixEnfant};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageInformationsEnfant() -> impl IntoView {
    let moi = LocalResource::new(|| async { session::client().moi().await });
    view! {
        <Title text="Informations à corriger"/>
        <EnTetePage
            titre="Informations à corriger".to_string()
            sous_titre="Signalez une information à corriger : le secrétariat vérifie, puis modifie la fiche.".to_string()
        />
        {move || match moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| moi.refetch())/> }
                    .into_any()
            }
            // L'élève majeur signale pour sa propre fiche ; le serveur revérifie.
            Some(Ok(m)) => match (m.role.as_str(), m.eleve_majeur, m.eleve_id) {
                ("eleve", true, Some(id)) => view! { <FicheEnfant eleve=id/> }.into_any(),
                _ => view! { <MesEnfants/> }.into_any(),
            },
        }}
    }
}

#[component]
fn MesEnfants() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }
                    .into_any()
            }
            Some(Ok(l)) if l.is_empty() => {
                view! { <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte.".to_string()/> }
                    .into_any()
            }
            Some(Ok(l)) => view! { <Contenu enfants=l/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(enfants: Vec<Enfant>) -> impl IntoView {
    let choix = RwSignal::new(
        enfants
            .first()
            .map(|e| e.id.to_string())
            .unwrap_or_default(),
    );
    let liste = StoredValue::new(enfants.clone());
    let courant =
        Memo::new(move |_| enfant_choisi(&liste.get_value(), Uuid::parse_str(&choix.get()).ok()));
    view! {
        <ChoixEnfant enfants=enfants choisi=choix/>
        {move || courant.get().map(|id| view! { <FicheEnfant eleve=id/> })}
    }
}

#[component]
fn FicheEnfant(eleve: Uuid) -> impl IntoView {
    let champs = LocalResource::new(move || async move {
        session::client().champs_signalables_eleve(eleve).await
    });
    let demandes =
        LocalResource::new(
            move || async move { session::client().propositions_de_eleve(eleve).await },
        );
    let recharger = Callback::new(move |_| demandes.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    view! {
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <section aria-labelledby="mi-signaler">
            <h2 id="mi-signaler">"Signaler une information à corriger"</h2>
            {move || match champs.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => {
                    view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| champs.refetch())/> }
                        .into_any()
                }
                Some(Ok(l)) => {
                    let sans_piece: Vec<_> = champs_demandables(&l).into_iter().cloned().collect();
                    let avec_piece = l.len() - sans_piece.len();
                    view! {
                        {(!sans_piece.is_empty()).then(|| view! { <Formulaire eleve=eleve champs=sans_piece ecriture=ecriture/> })}
                        {(sans_piece_vide(&l)).then(|| view! { <p>"Aucune information ne peut être signalée en ligne pour le moment."</p> })}
                        {(avec_piece > 0)
                            .then(|| {
                                view! {
                                    <p class="mi-info">
                                        "Pour changer le nom, les prénoms, la date de naissance ou toute information qui demande un justificatif, contactez le secrétariat de l'établissement."
                                    </p>
                                }
                            })}
                    }
                        .into_any()
                }
            }}
        </section>
        <section aria-labelledby="mi-demandes">
            <h2 id="mi-demandes">"Mes demandes"</h2>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de vos demandes…"/> }.into_any(),
                Some(Err(e)) => {
                    view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }
                        .into_any()
                }
                Some(Ok(l)) if l.is_empty() => view! { <p>"Vous n'avez fait aucune demande."</p> }.into_any(),
                Some(Ok(l)) => {
                    view! {
                        <p class="ui-sr" role="status">{resume_demandes(l.len())}</p>
                        <ul class="qualite-liste">
                            {l
                                .into_iter()
                                .map(|p| view! { <li><Demande p=p ecriture=ecriture/></li> })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

fn sans_piece_vide(l: &[ent_types::propositions::ChampSignalableDto]) -> bool {
    champs_demandables(l).is_empty()
}

#[component]
fn Formulaire(
    eleve: Uuid,
    champs: Vec<ent_types::propositions::ChampSignalableDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let champ = RwSignal::new(champs.first().map(|c| c.code.clone()).unwrap_or_default());
    let valeur = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let sensibles: Vec<String> = champs
        .iter()
        .filter(|c| c.sensible)
        .map(|c| c.code.clone())
        .collect();
    let options: Vec<(String, String)> = champs
        .iter()
        .map(|c| (c.code.clone(), c.libelle.clone()))
        .collect();
    // Changer de champ efface la valeur saisie : elle ne vaut que pour le champ précédent.
    Effect::new(move |precedent: Option<()>| {
        champ.track();
        if precedent.is_some() {
            valeur.set(String::new());
        }
    });
    let envoyer = move || {
        let code = champ.get_untracked();
        match valeur_proposee(&code, &valeur.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(v) => {
                erreur.set(None);
                let c = commentaire.get_untracked();
                let corps = DeposerPropositionBody {
                    champs: [(code, v)].into_iter().collect(),
                    piece_document_id: None,
                    commentaire: (!c.trim().is_empty()).then(|| c.trim().to_string()),
                };
                ecriture.lancer(async move {
                    let r = session::client()
                        .deposer_proposition_eleve(eleve, &corps)
                        .await?;
                    valeur.set(String::new());
                    commentaire.set(String::new());
                    Ok(message_depot(&r))
                });
            }
        }
    };
    view! {
        <form
            class="qualite-formulaire"
            on:submit=move |ev| {
                ev.prevent_default();
                envoyer();
            }
        >
            <Selection id="mi-champ" libelle="Information concernée" valeur=champ options=options desactive=occupe/>
            {move || {
                let c = champ.get();
                let t = type_saisie(&c);
                if c == "sexe" {
                    view! {
                        <Selection
                            id="mi-valeur"
                            libelle="Nouvelle valeur"
                            valeur=valeur
                            options=vec![
                                (String::new(), "Choisir".to_string()),
                                ("F".to_string(), "Féminin".to_string()),
                                ("M".to_string(), "Masculin".to_string()),
                            ]
                            requis=true
                            desactive=occupe
                        />
                    }
                        .into_any()
                } else if let Some(aide) = aide_saisie(&c) {
                    view! {
                        <ChampTexte
                            id="mi-valeur"
                            libelle="Nouvelle valeur"
                            genre=t
                            valeur=valeur
                            aide=aide
                            requis=true
                            desactive=occupe
                        />
                    }
                        .into_any()
                } else {
                    view! {
                        <ChampTexte
                            id="mi-valeur"
                            libelle="Nouvelle valeur"
                            genre=t
                            valeur=valeur
                            requis=true
                            desactive=occupe
                        />
                    }
                        .into_any()
                }
            }}
            {move || sensibles.contains(&champ.get()).then(|| view! {
                <p class="mi-info">"Cette information est sensible : le secrétariat la vérifie avant toute modification."</p>
            })}
            <ChampTexte id="mi-commentaire" libelle="Précision (facultatif)" valeur=commentaire desactive=occupe/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="qualite-actions">
                <Bouton soumettre=true en_cours=occupe>"Envoyer la demande"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Demande(p: PropositionDto, ecriture: Ecriture) -> impl IntoView {
    let en_attente = p.statut == "en_attente";
    let id = p.id;
    let motif = p
        .decision_code
        .as_deref()
        .map(libelle_motif)
        .filter(|m| !m.is_empty());
    view! {
        <article class="qualite-carte">
            <header class="qualite-carte__entete">
                <h3 class="qualite-carte__titre">{format!("Demande du {}", date_heure_paris(p.cree_le))}</h3>
                <Badge libelle=libelle_statut(&p.statut).to_string() ton=ton_statut(&p.statut)/>
            </header>
            <ul>
                {p
                    .champs
                    .iter()
                    .map(|c| view! { <li>{format!("{} : {}", libelle_champ(&c.champ), valeur_affichee(&c.champ, &c.propose))}</li> })
                    .collect_view()}
            </ul>
            {motif.map(|m| view! { <p>{m}</p> })}
            {p.decision_motif.clone().filter(|m| !m.trim().is_empty()).map(|m| view! { <p>{format!("Précision du secrétariat : {m}")}</p> })}
            {en_attente
                .then(|| {
                    view! {
                        <div class="qualite-actions">
                            <Bouton
                                variante=Variante::Secondaire
                                en_cours=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client()
                                            .retirer_proposition_eleve(id)
                                            .await
                                            .map(|()| "Demande retirée.".to_string())
                                    });
                                })
                            >
                                "Retirer cette demande"
                            </Bouton>
                        </div>
                    }
                })}
        </article>
    }
}

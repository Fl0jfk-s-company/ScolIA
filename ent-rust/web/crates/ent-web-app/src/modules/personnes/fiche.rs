//! Fiche d'une personne.

use ent_types::dossier::{
    CoordonneeBody, CoordonneeDto, CoordonneeRemplacementBody, CoordonneeRetraitBody, PersonneDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::fusion::Fusion;
use super::modele::{identite, libelle_type_coordonnee, ligne_version, nom_complet};
use crate::composants_metier::contact_personne::modele::verifiable;
use crate::composants_metier::contact_personne::{
    ConsentementsPersonne, PreferencesContact, VerifierCoordonnee,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageFichePersonne() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        let id = id.get();
        let _ = version.get();
        async move {
            match id {
                Some(id) => session::client().pers_lire(id).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="Fiche d'une personne"/>
        <p><a href="/web/personnes">"Toutes les fiches"</a></p>
        {move || match lu.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Fiche introuvable" message="Cette personne n'existe pas ou ne vous est pas ouverte."/>
            }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
            }.into_any(),
            Some(Ok(p)) => view! { <Contenu personne=p recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(personne: PersonneDto, recharger: Callback<()>) -> impl IntoView {
    let id = personne.id;
    let moteur = use_droits_moteur();
    let titre = nom_complet(&personne);
    let mut sous = vec![if personne.a_compte {
        "Avec compte de connexion"
    } else {
        "Sans compte"
    }];
    if personne.represente_eleve {
        sous.push("élève majeur");
    }
    let sous_titre = sous.join(" · ");
    let absorbee = personne.fusionnee_dans;
    let (p_identite, p_fusion) = (personne.clone(), StoredValue::new(personne.clone()));
    view! {
        <EnTetePage titre=titre sous_titre=sous_titre/>
        {absorbee.map(|c| view! {
            <Alerte niveau=Niveau::Avertissement titre="Fiche absorbée par une fusion">
                <p><a href=format!("/web/personnes/{c}")>"Ouvrir la fiche conservée"</a></p>
            </Alerte>
        })}
        <Identite personne=p_identite recharger=recharger/>
        <Coordonnees personne=id/>
        <PreferencesContact personne=Some(id)/>
        <ConsentementsPersonne personne=Some(id)/>
        <Show when=move || moteur.with(|d| d.a("liens.suspendre"))>
            <NePasSolliciter personne=id/>
        </Show>
        <Show when=move || absorbee.is_none() && moteur.with(|d| d.a("personnes.fusionner"))>
            {move || view! { <Fusion personne=p_fusion.get_value() apres=recharger/> }}
        </Show>
    }
}

#[component]
fn Identite(personne: PersonneDto, recharger: Callback<()>) -> impl IntoView {
    let id = personne.id;
    let nom = RwSignal::new(personne.nom.clone());
    let prenom = RwSignal::new(personne.prenom.clone().unwrap_or_default());
    let civilite = RwSignal::new(personne.civilite.clone().unwrap_or_default());
    let nature = RwSignal::new("correction".to_string());
    let effet_du = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let historique =
        LocalResource::new(
            move || async move { session::client().pers_historique_identite(id).await },
        );
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let body = match identite(
            &nom.get_untracked(),
            &prenom.get_untracked(),
            &civilite.get_untracked(),
            &nature.get_untracked(),
            &effet_du.get_untracked(),
            &motif.get_untracked(),
        ) {
            Ok(b) => b,
            Err(m) => return erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client().pers_modifier_identite(id, &body).await?;
            Ok("Identité enregistrée. L'ancienne reste à l'historique.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="pers-identite">
            <h2 id="pers-identite">"Identité"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=envoyer novalidate>
                <Selection id="pers-civilite" libelle="Civilité" valeur=civilite options=vec![
                    (String::new(), "Non renseignée".to_string()),
                    ("mme".to_string(), "Madame".to_string()),
                    ("m".to_string(), "Monsieur".to_string()),
                    ("autre".to_string(), "Autre".to_string()),
                ]/>
                <ChampTexte id="pers-prenom" libelle="Prénom" valeur=prenom autocomplete="off"/>
                <ChampTexte id="pers-nom" libelle="Nom" valeur=nom requis=true autocomplete="off"/>
                <Selection id="pers-nature" libelle="Nature" valeur=nature options=vec![
                    ("correction".to_string(), "Correction d'une faute de saisie".to_string()),
                    ("changement".to_string(), "Changement (mariage, jugement, prénom d'usage)".to_string()),
                ]/>
                <ChampTexte id="pers-effet" libelle="Date d'effet" valeur=effet_du genre="date"
                    aide="Facultative : aujourd'hui par défaut."/>
                <ZoneTexte id="pers-motif" libelle="Motif" valeur=motif requis=true/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer l'identité"
                </Bouton>
            </form>
            <h3>"Historique de l'identité"</h3>
            {move || match historique.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <p class="texte-attenue">"L'historique ne vous est pas ouvert."</p>
                }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/>
                }.into_any(),
                Some(Ok(h)) if h.is_empty() => view! { <p class="texte-attenue">"Aucune modification."</p> }.into_any(),
                Some(Ok(h)) => view! {
                    <ul class="ui-liste">
                        {h.iter().map(|v| view! {
                            <li class="ui-liste__element"><span class="ui-liste__principal">{ligne_version(v)}</span></li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Coordonnees(personne: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pers_coordonnees(Some(personne)).await }
    });
    let historique = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .pers_historique_coordonnees(personne)
                .await
        }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    let ecriture = Ecriture::nouveau(recharger);
    let genre = RwSignal::new("mobile".to_string());
    let valeur = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let v = valeur.get_untracked().trim().to_string();
        if v.is_empty() {
            return erreur.set(Some("Saisissez la coordonnée.".into()));
        }
        let body = CoordonneeBody {
            type_: genre.get_untracked(),
            valeur: v,
            libelle: None,
            usages: vec!["notifications".into()],
            principal: false,
            raison: None,
            motif: None,
        };
        ecriture.lancer(async move {
            session::client()
                .ajouter_coordonnee_personne(personne, &body)
                .await?;
            valeur.set(String::new());
            Ok("Coordonnée ajoutée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="pers-coord">
            <h2 id="pers-coord">"Coordonnées"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des coordonnées…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! {
                    {d.adresses_masquees.then(|| view! { <p class="texte-attenue">"Les adresses postales ne vous sont pas ouvertes."</p> })}
                    <ul class="ui-liste">
                        {d.coordonnees.into_iter().filter(|c| c.au.is_none()).map(|c| view! {
                            <Ligne personne=personne c=c ecriture=ecriture recharger=recharger/>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=ajouter novalidate>
                <Selection id="pers-co-type" libelle="Ajouter" valeur=genre options=vec![
                    ("mobile".to_string(), "Portable".to_string()),
                    ("email".to_string(), "E-mail".to_string()),
                    ("fixe".to_string(), "Téléphone fixe".to_string()),
                    ("professionnel".to_string(), "Téléphone professionnel".to_string()),
                ]/>
                <ChampTexte id="pers-co-valeur" libelle="Numéro ou adresse e-mail" valeur=valeur autocomplete="off"/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Ajouter"</Bouton>
            </form>
            {move || match historique.get() {
                Some(Ok(h)) if !h.is_empty() => view! {
                    <h3>"Historique"</h3>
                    <ul class="ui-liste">
                        {h.into_iter().map(|x| {
                            let ligne = format!(
                                "{} · {} : {} ({}){}",
                                date_heure_paris(x.quand),
                                libelle_type_coordonnee(&x.type_),
                                x.nature,
                                x.raison.replace('_', " "),
                                x.par_nom.map(|n| format!(" par {n}")).unwrap_or_default()
                            );
                            view! { <li class="ui-liste__element"><span class="ui-liste__principal">{ligne}</span></li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(
    personne: Uuid,
    c: CoordonneeDto,
    ecriture: Ecriture,
    recharger: Callback<()>,
) -> impl IntoView {
    let cid = c.id;
    let type_ = libelle_type_coordonnee(&c.type_).to_string();
    let nouvelle = RwSignal::new(c.valeur.clone());
    let ancienne = c.valeur.clone();
    let editable = c.type_ != "adresse";
    let verifiee = c.verifiee_le.is_some();
    let a_verifier = !verifiee && verifiable(&c.type_);
    let remplacer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let v = nouvelle.get_untracked().trim().to_string();
        if v.is_empty() || v == ancienne {
            return;
        }
        let body = CoordonneeRemplacementBody {
            valeur: v,
            nature: None,
            raison: None,
            motif: None,
        };
        ecriture.lancer(async move {
            session::client()
                .remplacer_coordonnee_personne(personne, cid, &body)
                .await?;
            Ok("Coordonnée remplacée.".to_string())
        });
    };
    let ouvert = RwSignal::new(false);
    let retirer = Callback::new(move |_| {
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .retirer_coordonnee_personne(personne, cid, &CoordonneeRetraitBody::default())
                .await?;
            Ok("Coordonnée retirée.".to_string())
        });
    });
    let retrait = format!("Retirer {type_} {}", c.valeur);
    let libelle_verif = type_.clone();
    let etat = if verifiee { "Vérifiée" } else { "Déclarée" };
    let ton = if verifiee {
        TonEtat::Ok
    } else {
        TonEtat::Neutre
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{type_} : {}", c.valeur)}</span>
                <span class="ui-liste__detail">{if c.principal { "Coordonnée principale" } else { "" }}</span>
                <Badge libelle=etat ton=ton/>
                {editable.then(|| view! {
                    <form class="pile" on:submit=remplacer novalidate>
                        <ChampTexte id=format!("pco-{cid}") libelle=format!("Nouvelle valeur ({type_})") valeur=nouvelle autocomplete="off"/>
                        <Bouton variante=Variante::Secondaire soumettre=true
                            en_cours=Signal::derive(move || ecriture.en_cours.get())>"Remplacer"</Bouton>
                    </form>
                })}
                {a_verifier.then(|| view! {
                    <VerifierCoordonnee personne=Some(personne) coordonnee=cid libelle=libelle_verif apres=recharger/>
                })}
            </div>
            <Bouton variante=Variante::Discret libelle_accessible=retrait
                on_click=Callback::new(move |_| ouvert.set(true))>"Retirer"</Bouton>
            <Confirmation ouvert=ouvert id=format!("pco-retrait-{cid}") titre="Retirer cette coordonnée ?"
                message="Elle ne sert plus aux envois ; sa trace reste à l'historique."
                libelle_confirmer="Retirer" libelle_annuler="Retour" danger=true on_confirmer=retirer/>
        </li>
    }
}

/// Direction : « ne pas solliciter » (aucun envoi automatique à cette personne).
#[component]
fn NePasSolliciter(personne: Uuid) -> impl IntoView {
    let reference = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let ouvert_pose = RwSignal::new(false);
    let ouvert_levee = RwSignal::new(false);
    let changer = move |actif: bool| {
        let r = Some(reference.get_untracked().trim().to_string()).filter(|r| !r.is_empty());
        ecriture.lancer(async move {
            session::client()
                .definir_ne_pas_solliciter(personne, actif, r)
                .await?;
            Ok(if actif {
                "Plus aucun envoi automatique ne sera adressé à cette personne.".to_string()
            } else {
                "Mention levée.".to_string()
            })
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="pers-nps">
            <h2 id="pers-nps">"Ne pas solliciter"</h2>
            <p class="texte-attenue">"Mention de protection, jamais visible des familles."</p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="nps-reference" libelle="Référence de la pièce de protection" valeur=reference autocomplete="off"/>
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert_pose.set(true))>"Poser ou confirmer la mention"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_levee.set(true))>"Lever la mention"</Bouton>
            <Confirmation ouvert=ouvert_pose id="nps-pose" titre="Ne plus solliciter cette personne ?"
                message="Invitations, relances et messages automatiques ne lui seront plus envoyés."
                libelle_confirmer="Confirmer" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| { ouvert_pose.set(false); changer(true); })/>
            <Confirmation ouvert=ouvert_levee id="nps-levee" titre="Lever la mention ?"
                message="Les envois automatiques vers cette personne reprendront."
                libelle_confirmer="Lever" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| { ouvert_levee.set(false); changer(false); })/>
        </section>
    }
}

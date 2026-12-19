//! Inaptitudes à l'EPS (socle 34, lot S4, écrans SW4) : `/web/sante/inaptitudes`. Le cercle de soins enregistre un
//! certificat (incapacités d'une liste fermée, jamais de diagnostic), remplace ou lève une inaptitude ; le médecin
//! donne son avis au-delà de trois mois ; la direction lit nature et dates ; le professeur d'EPS lit ce qui
//! s'applique à ses élèves. Qui lit quoi, la non-rétroactivité et l'avis sont décidés par le serveur : l'écran
//! traduit ses refus et ne cache rien « par le style ».

pub mod modele;

use ent_web_api::{ApiError, InaptitudeEps};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    a_regulariser, avis_en_attente, date_courte, depasse_trois_mois, incapacites_texte,
    libelle_etat, libelle_nature, lire_date, message_enregistrement, nom_eleve, options_natures,
    periode, peut_lever, phrase, regrouper, ton_etat, valider_saisie, Brouillon, INCAPACITES,
};

#[component]
pub fn PageInaptitudes() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Inaptitudes à l'EPS"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Inaptitudes à l'EPS".to_string()
            sous_titre="Certificats d'inaptitude : nature, incapacités et dates. Jamais de diagnostic. Chaque lecture est tracée.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Inaptitude que le prochain enregistrement remplace : (identifiant, nom de l'élève).
    let remplace = RwSignal::new(None::<(Uuid, Uuid, String)>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Annee ecriture=ecriture version=version remplace=remplace/>
        {move || {
            let m = moteur.get();
            (m.peut_lire_sante() || m.peut_saisir_sante())
                .then(|| view! { <Formulaire ecriture=ecriture remplace=remplace/> })
        }}
        <AvisMedecin ecriture=ecriture version=version/>
        <UnEleve/>
    }
}

fn est_interdit(e: &ApiError) -> bool {
    matches!(e, ApiError::Interdit(_))
}

// ── Liste de l'année ───────────────────────────────────────────────────────────────────────────

#[component]
fn Annee(
    ecriture: Ecriture,
    version: RwSignal<u32>,
    remplace: RwSignal<Option<(Uuid, Uuid, String)>>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_inaptitudes_annee().await }
    });
    view! {
        <section class="sin-section" aria-labelledby="sin-annee">
            <h2 id="sin-annee" class="vs-section-titre">"Inaptitudes de l'année"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) if est_interdit(&e) => view! {
                    <Alerte niveau=Niveau::Info titre="La liste de l'année est réservée au cercle de soins et à la direction. Un professeur d'EPS consulte ses élèves ci-dessous."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune inaptitude" message="Aucune inaptitude à l'EPS n'est enregistrée cette année."/> }.into_any(),
                Some(Ok(l)) => view! { <ListeAnnee liste=l ecriture=ecriture remplace=remplace/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeAnnee(
    liste: Vec<InaptitudeEps>,
    ecriture: Ecriture,
    remplace: RwSignal<Option<(Uuid, Uuid, String)>>,
) -> impl IntoView {
    let a_lever = RwSignal::new(None::<Uuid>);
    let ouvert = RwSignal::new(false);
    let lever = Callback::new(move |_| {
        if let Some(id) = a_lever.get_untracked() {
            ecriture.lancer(async move {
                session::client().sante_inaptitude_lever(id).await?;
                Ok("Inaptitude levée.".to_string())
            });
        }
    });
    let s = regrouper(liste);
    let groupes = [
        ("En cours", s.en_cours),
        ("À venir", s.a_venir),
        ("Terminées ou levées", s.passees),
    ];
    view! {
        {groupes.into_iter().filter(|(_, l)| !l.is_empty()).map(|(titre, l)| view! {
            <h3 class="sin-titre">{format!("{titre} ({})", l.len())}</h3>
            <ul class="sin-liste">
                {l.into_iter().map(|i| view! { <Ligne i=i a_lever=a_lever ouvert=ouvert remplace=remplace/> }).collect_view()}
            </ul>
        }).collect_view()}
        <ConfirmationDetaillee
            ouvert=ouvert
            id="sin-lever"
            titre="Lever l'inaptitude"
            message="Lever cette inaptitude maintenant ? Elle prend fin aujourd'hui ; rien n'est effacé et la levée ne se défait pas."
            libelle_confirmer="Lever"
            danger=true
            on_confirmer=lever
        />
    }
}

#[component]
fn Ligne(
    i: InaptitudeEps,
    a_lever: RwSignal<Option<Uuid>>,
    ouvert: RwSignal<bool>,
    remplace: RwSignal<Option<(Uuid, Uuid, String)>>,
) -> impl IntoView {
    let (id, eleve, nom) = (i.id, i.eleve_id, nom_eleve(&i));
    let nom_bouton = nom.clone();
    let peut = peut_lever(&i);
    let incap = incapacites_texte(&i);
    let remise = i.remise_le.map(date_courte);
    view! {
        <li class="sin-ligne" aria-label=phrase(&i)>
            <div class="sin-ligne__tete">
                <strong>{nom.clone()}</strong>
                {i.classe.clone().map(|c| view! { <span>{c}</span> })}
                <span class="texte-attenue">{periode(&i)}</span>
                <Badge libelle=libelle_nature(&i.nature) ton=TonEtat::Neutre/>
                <Badge libelle=libelle_etat(&i.etat) ton=ton_etat(&i.etat)/>
                {a_regulariser(&i).then(|| view! { <Badge libelle="À régulariser par un certificat" ton=TonEtat::Avertissement/> })}
                {avis_en_attente(&i).then(|| view! { <Badge libelle="Avis du médecin demandé" ton=TonEtat::Info/> })}
                {(i.avis_donne == Some(true)).then(|| view! { <Badge libelle="Avis donné" ton=TonEtat::Ok/> })}
            </div>
            {incap.map(|t| view! { <p class="texte-attenue">{t}</p> })}
            {remise.map(|r| view! { <p class="texte-attenue">{format!("Certificat remis le {r}.")}</p> })}
            {peut.then(|| view! {
                <div class="sin-actions">
                    <Bouton
                        variante=Variante::Secondaire
                        libelle_accessible=format!("Remplacer l'inaptitude de {nom_bouton}")
                        on_click=Callback::new(move |_| remplace.set(Some((id, eleve, nom.clone()))))
                    >"Remplacer par un nouveau certificat"</Bouton>
                    <Bouton
                        variante=Variante::Danger
                        on_click=Callback::new(move |_| { a_lever.set(Some(id)); ouvert.set(true); })
                    >"Lever"</Bouton>
                </div>
            })}
        </li>
    }
}

// ── Enregistrer un certificat ──────────────────────────────────────────────────────────────────

#[component]
fn Formulaire(
    ecriture: Ecriture,
    remplace: RwSignal<Option<(Uuid, Uuid, String)>>,
) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let nature = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let remise = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let coches: Vec<(&'static str, &'static str, RwSignal<bool>)> = INCAPACITES
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let coches = StoredValue::new(coches);
    // Remplacer : l'élève est celui de l'inaptitude remplacée.
    Effect::new(move |_| {
        if let Some((_, e, nom)) = remplace.get() {
            eleve.set(Some((e, nom)));
        }
    });
    let avertissement = Memo::new(
        move |_| match (lire_date(&du.get()), lire_date(&au.get())) {
            (Some(d), Some(a)) if depasse_trois_mois(d, a) => Some(
                "Plus de trois mois : l'avis du médecin scolaire sera demandé à l'enregistrement."
                    .to_string(),
            ),
            _ => None,
        },
    );
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = Brouillon {
            eleve: eleve.get_untracked().map(|(id, _)| id),
            nature: nature.get_untracked(),
            coches: coches
                .get_value()
                .iter()
                .filter(|(_, _, c)| c.get_untracked())
                .map(|(code, _, _)| code.to_string())
                .collect(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            remise: remise.get_untracked(),
            remplace_id: remplace.get_untracked().map(|(id, _, _)| id),
        };
        match valider_saisie(&b, aujourdhui()) {
            Err(m) => erreur.set(Some(m)),
            Ok(saisie) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client()
                        .sante_inaptitude_enregistrer(&saisie)
                        .await?;
                    Ok(message_enregistrement(
                        r.periode_passee_ecartee,
                        r.avis_demande,
                    ))
                });
                remplace.set(None);
            }
        }
    };
    let natures: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(options_natures())
        .collect();
    view! {
        <section class="sin-section" aria-labelledby="sin-nouveau">
            <h2 id="sin-nouveau" class="vs-section-titre">"Enregistrer un certificat"</h2>
            <p class="texte-attenue">
                "L'inaptitude s'applique à partir de la remise du certificat (jamais rétroactivement) et ne dépasse pas la fin de l'année scolaire."
            </p>
            <form class="sin-formulaire" on:submit=soumettre novalidate=true>
                {move || remplace.get().map(|(_, _, nom)| view! {
                    <Alerte niveau=Niveau::Info titre=format!("Ce certificat remplace l'inaptitude en cours de {nom} : elle sera levée.")>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| remplace.set(None))>"Ne pas remplacer"</Bouton>
                    </Alerte>
                })}
                {move || match eleve.get() {
                    Some((_, nom)) => view! {
                        <p><strong>{format!("Élève : {nom}")}</strong></p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { eleve.set(None); remplace.set(None); })>"Changer d'élève"</Bouton>
                    }.into_any(),
                    None => view! {
                        <RechercheEleve
                            id="sin-recherche"
                            libelle="Élève (nom ou prénom)"
                            action="Choisir l'élève"
                            on_choisir=Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom)))) />
                    }.into_any(),
                }}
                <Selection id="sin-nature" libelle="Nature" valeur=nature options=natures requis=true/>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">"Incapacités (inaptitude partielle seulement)"</legend>
                    {coches.get_value().into_iter().map(|(code, libelle, c)| view! {
                        <Case id=format!("sin-inc-{code}") libelle=libelle coche=c/>
                    }).collect_view()}
                </fieldset>
                <ChampTexte id="sin-du" libelle="Premier jour" valeur=du genre="date" requis=true/>
                <ChampTexte id="sin-au" libelle="Dernier jour" valeur=au genre="date" requis=true/>
                <ChampTexte id="sin-remise" libelle="Remise du certificat (facultatif)" valeur=remise genre="date"
                    aide="Aujourd'hui par défaut ; au plus sept jours avant."/>
                {move || avertissement.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
                {move || erreur.get().map(|m| view! { <p class="sin-erreur" role="alert">{m}</p> })}
                <div class="sin-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </section>
    }
}

// ── Avis du médecin ────────────────────────────────────────────────────────────────────────────

#[component]
fn AvisMedecin(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_inaptitudes_avis().await }
    });
    let a_donner = RwSignal::new(None::<Uuid>);
    let ouvert = RwSignal::new(false);
    let donner = Callback::new(move |_| {
        if let Some(id) = a_donner.get_untracked() {
            ecriture.lancer(async move {
                session::client().sante_inaptitude_avis_donner(id).await?;
                Ok("Avis enregistré.".to_string())
            });
        }
    });
    view! {
        {move || match liste.get() {
            // Réservée au médecin du cercle : pour les autres, la section n'existe pas.
            None | Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! {
                <section class="sin-section"><ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/></section>
            }.into_any(),
            Some(Ok(l)) => view! {
                <section class="sin-section" aria-labelledby="sin-avis">
                    <h2 id="sin-avis" class="vs-section-titre">"Avis du médecin à donner"</h2>
                    <p class="texte-attenue">"Inaptitudes de plus de trois mois : l'avis est demandé au médecin scolaire et donné une fois."</p>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun avis à donner" message="Aucune inaptitude n'attend votre avis."/> }.into_any()
                    } else {
                        view! {
                            <ul class="sin-liste">
                                {l.into_iter().map(|i| {
                                    let id = i.id;
                                    view! {
                                        <li class="sin-ligne" aria-label=phrase(&i)>
                                            <div class="sin-ligne__tete">
                                                <strong>{nom_eleve(&i)}</strong>
                                                {i.classe.clone().map(|c| view! { <span>{c}</span> })}
                                                <span class="texte-attenue">{periode(&i)}</span>
                                                <Badge libelle=libelle_nature(&i.nature) ton=TonEtat::Neutre/>
                                            </div>
                                            {incapacites_texte(&i).map(|t| view! { <p class="texte-attenue">{t}</p> })}
                                            <div class="sin-actions">
                                                <Bouton variante=Variante::Primaire
                                                    libelle_accessible=format!("Donner l'avis pour {}", nom_eleve(&i))
                                                    on_click=Callback::new(move |_| { a_donner.set(Some(id)); ouvert.set(true); })
                                                >"Donner mon avis"</Bouton>
                                            </div>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                    <ConfirmationDetaillee
                        ouvert=ouvert
                        id="sin-avis-confirmer"
                        titre="Donner l'avis du médecin"
                        message="Enregistrer votre avis sur cette inaptitude ? L'avis se donne une seule fois."
                        libelle_confirmer="Donner l'avis"
                        on_confirmer=donner
                    />
                </section>
            }.into_any(),
        }}
    }
}

// ── Un élève (professeur d'EPS, direction, cercle) ──────────────────────────────────────────────

#[component]
fn UnEleve() -> impl IntoView {
    let choix = RwSignal::new(None::<(Uuid, String)>);
    let resultat = RwSignal::new(None::<Result<Vec<InaptitudeEps>, ApiError>>);
    let en_cours = RwSignal::new(false);
    let ouvrir = Callback::new(move |(id, nom): (Uuid, String)| {
        choix.set(Some((id, nom)));
        resultat.set(None);
        en_cours.set(true);
        spawn_local(async move {
            resultat.set(Some(session::client().sante_inaptitudes_eleve(id).await));
            en_cours.set(false);
        });
    });
    view! {
        <section class="sin-section" aria-labelledby="sin-eleve">
            <h2 id="sin-eleve" class="vs-section-titre">"Les inaptitudes d'un élève"</h2>
            <p class="texte-attenue">
                "Professeur d'EPS : ce qui s'applique à vos élèves. La consultation de chaque élève est enregistrée."
            </p>
            <RechercheEleve id="sin-eleve-recherche" libelle="Élève (nom ou prénom)" action="Voir les inaptitudes de" on_choisir=ouvrir/>
            {move || choix.get().map(|(_, nom)| view! { <h3 class="sin-titre">{nom}</h3> })}
            {move || {
                if en_cours.get() {
                    return view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any();
                }
                match resultat.get() {
                    None => ().into_any(),
                    Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => view! {
                        <Alerte niveau=Niveau::Info titre="Aucune inaptitude ne peut être affichée pour cet élève."/>
                    }.into_any(),
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=message_echec(e)/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune inaptitude" message="Aucune inaptitude à l'EPS ne s'applique à cet élève."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="sin-liste">
                            {l.into_iter().map(|i| view! {
                                <li class="sin-ligne" aria-label=phrase(&i)>
                                    <div class="sin-ligne__tete">
                                        <Badge libelle=libelle_nature(&i.nature) ton=TonEtat::Neutre/>
                                        <Badge libelle=libelle_etat(&i.etat) ton=ton_etat(&i.etat)/>
                                        <span class="texte-attenue">{periode(&i)}</span>
                                    </div>
                                    {incapacites_texte(&i).map(|t| view! { <p class="texte-attenue">{t}</p> })}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }
            }}
        </section>
    }
}

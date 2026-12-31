//! **Boîtes de service** (`/web/messages/boites`, socle 16 M3) : la file d'une boîte, la prise en charge, la réponse au
//! nom du service, les notes internes et le transfert ; pour la direction, la création des boîtes et leurs membres.
//! Lire la conversation passe par la page de conversation ordinaire ; le serveur juge l'appartenance à la boîte.

use super::complements::ResumeDeBoite;
use ent_types::messagerie_boites::{BoiteServiceDto, LigneFileBoiteDto};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::boite_reglages::{DelaisBoiteVue, ReglagesBoite};
use super::modele_boites::{destinations, gestes, libelle_statut, CATALOGUE, STATUTS};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn PageBoitesService() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let boites = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().boites_service().await }
    });
    let choisie = RwSignal::new(String::new());
    let statut = RwSignal::new(String::new());
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().a("messagerie.boites.gerer"));

    view! {
        <Title text="Boîtes de service"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Boîtes de service".to_string()
            sous_titre="Les messages adressés à un service : qui s'en occupe, ce qui attend une réponse.".to_string()
        >
            <LienBouton href="/web/messages".to_string() variante=Variante::Secondaire>"Mes conversations"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match boites.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des boîtes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| boites.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                if choisie.get_untracked().is_empty() {
                    if let Some(b) = l.first() {
                        choisie.set(b.id.to_string());
                    }
                }
                let liste = StoredValue::new(l.clone());
                view! {
                    {l.is_empty().then(|| view! {
                        <EtatVide titre="Aucune boîte" message="Vous n'êtes membre d'aucune boîte de service."/>
                    })}
                    {(!l.is_empty()).then(|| view! {
                        <div class="dis-ligne">
                            <Selection id="boite-choix" libelle="Boîte" valeur=choisie
                                options={l.iter().map(|b| (b.id.to_string(), b.libelle.clone())).collect::<Vec<_>>()}/>
                            <Selection id="boite-statut" libelle="Afficher" valeur=statut
                                options={std::iter::once((String::new(), "Toute la file".to_string()))
                                    .chain(STATUTS.iter().map(|(c, l)| (c.to_string(), l.to_string())))
                                    .collect::<Vec<_>>()}/>
                        </div>
                        {move || Uuid::parse_str(&choisie.get()).ok().map(|id| view! {
                            <DelaisBoiteVue boite=id/>
                            <ResumeDeBoite boite=id/>
                            <File boite=id statut=statut toutes=liste.get_value() ecriture=ecriture version=version/>
                            {move || liste.with_value(|l| l.iter().find(|b| b.id == id).cloned())
                                .filter(|_| gere.get())
                                .map(|b| view! { <ReglagesBoite boite=b/> })}
                            {move || gere.get().then(|| view! { <Membres boite=id/> })}
                        })}
                    })}
                    {move || gere.get().then(|| view! { <Creation ecriture=ecriture/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn File(
    boite: Uuid,
    statut: RwSignal<String>,
    toutes: Vec<BoiteServiceDto>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let file = LocalResource::new(move || {
        let _ = version.get();
        let s = statut.get();
        async move { session::client().file_boite_service(boite, &s).await }
    });
    let toutes = StoredValue::new(toutes);
    view! {
        {move || match file.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la file…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => view! {
                <p class="texte-attenue">"La file de cette boîte est réservée à ses membres."</p>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucun message dans cette file."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes" aria-label="File de la boîte">
                    {l.into_iter().map(|f| view! {
                        <Ligne boite=boite f=f toutes=toutes.get_value() ecriture=ecriture/>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Ligne(
    boite: Uuid,
    f: LigneFileBoiteDto,
    toutes: Vec<BoiteServiceDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let fil = f.fil_id;
    let ouvert = RwSignal::new(false);
    let toutes = StoredValue::new(toutes);
    let statut = f.statut.clone();
    view! {
        <li class="dis-personne">
            <p>
                <strong>{f.sujet.clone()}</strong>" "
                <Badge libelle=libelle_statut(&f.statut) ton=if f.statut == "nouveau" { TonEtat::Info } else { TonEtat::Neutre }/>
                {f.urgence.then(|| view! { <Badge libelle="Urgent" ton=TonEtat::Mal/> })}
            </p>
            <p class="texte-attenue">
                {format!("Dernier message le {}", date_longue(f.dernier_message_le.date_naive()))}
                {f.pris_par.clone().filter(|p| !p.is_empty()).map(|p| format!(" · suivi par {p}"))}
                {f.echeance.map(|d| format!(" · à traiter avant le {}", date_longue(d)))}
                {(!f.etiquettes.is_empty()).then(|| format!(" · {}", f.etiquettes))}
            </p>
            <div class="dis-actions">
                <LienBouton href=format!("/web/messages/{fil}") variante=Variante::Secondaire>"Lire la conversation"</LienBouton>
                {gestes(&statut).iter().map(|(geste, libelle)| {
                    let (geste, libelle): (&'static str, &'static str) = (geste, libelle);
                    view! {
                        <Bouton variante=Variante::Secondaire
                            desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().geste_fil_boite(boite, fil, geste).await
                                    .map(|_| format!("{libelle} : enregistré."))
                            }))>{libelle}</Bouton>
                    }
                }).collect_view()}
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                    {move || if ouvert.get() { "Fermer" } else { "Répondre, noter, transférer" }}
                </Bouton>
            </div>
            {move || ouvert.get().then(|| view! {
                <Traitement boite=boite fil=fil toutes=toutes.get_value() ecriture=ecriture/>
            })}
        </li>
    }
}

#[component]
fn Traitement(
    boite: Uuid,
    fil: Uuid,
    toutes: Vec<BoiteServiceDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let notes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().notes_fil_boite(boite, fil).await }
    });
    let reponse = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let vers = RwSignal::new(String::new());
    let repondre = move |_| {
        let texte = reponse.get_untracked().trim().to_string();
        if texte.is_empty() {
            ecriture.erreur.set(Some("Écrivez la réponse.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client().repondre_boite(boite, fil, &texte).await?;
            reponse.try_set(Default::default());
            Ok("Réponse envoyée au nom du service.".to_string())
        });
    };
    let noter = move |_| {
        let texte = note.get_untracked().trim().to_string();
        if texte.is_empty() {
            ecriture.erreur.set(Some("Écrivez la note.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .noter_fil_boite(boite, fil, &texte)
                .await?;
            note.try_set(Default::default());
            version.try_update(|v| *v += 1);
            Ok("Note ajoutée.".to_string())
        });
    };
    let transferer = move |_| {
        let Ok(cible) = Uuid::parse_str(&vers.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez la boîte de destination.".into()));
            return;
        };
        let texte = note.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            let n = Some(texte.as_str()).filter(|t| !t.is_empty());
            session::client()
                .transferer_fil_boite(boite, fil, cible, n)
                .await?;
            Ok("Conversation transférée.".to_string())
        });
    };
    let echeance = RwSignal::new(String::new());
    let etiquette = RwSignal::new(String::new());
    let classer = move |_| {
        let jour = echeance.get_untracked().parse::<chrono::NaiveDate>().ok();
        let code = etiquette.get_untracked().trim().to_string();
        if jour.is_none() && code.is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez une date ou une étiquette.".into()));
            return;
        }
        ecriture.lancer(async move {
            if let Some(j) = jour {
                session::client()
                    .echeance_fil_boite(boite, fil, Some(j))
                    .await?;
            }
            if !code.is_empty() {
                session::client()
                    .etiqueter_fil_boite(boite, fil, &code)
                    .await?;
            }
            Ok("Enregistré.".to_string())
        });
    };
    let cibles = destinations(
        toutes.iter().map(|b| (b.id, b.libelle.as_str(), b.actif)),
        boite,
    );
    view! {
        <div>
            <ZoneTexte id=format!("boite-rep-{fil}") libelle="Réponse au nom du service" valeur=reponse/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(repondre)>"Envoyer la réponse"</Bouton>
            </div>
            {move || match notes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des notes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| notes.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|n| view! {
                            <li>
                                <span class="texte-attenue">{format!("{} · {}", n.auteur, date_longue(n.cree_le.date_naive()))}</span>
                                <p class="dis-texte">{n.corps}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ZoneTexte id=format!("boite-note-{fil}") libelle="Note interne (jamais vue par la famille)" valeur=note/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(noter)>"Ajouter la note"</Bouton>
            </div>
            <ChampTexte id=format!("boite-ech-{fil}") libelle="À traiter avant le" valeur=echeance genre="date"/>
            <ChampTexte id=format!("boite-eti-{fil}") libelle="Code de l'étiquette à poser" valeur=etiquette/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(classer)>"Enregistrer l'échéance et l'étiquette"</Bouton>
            </div>
            <Selection id=format!("boite-vers-{fil}") libelle="Transférer à" valeur=vers options=cibles/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(transferer)>"Transférer (avec la note saisie)"</Bouton>
            </div>
        </div>
    }
}

#[component]
fn Creation(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new("vie_scolaire".to_string());
    let creer = move |_| {
        let c = code.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .creer_boite_service(&c)
                .await
                .map(|b| format!("Boîte « {} » créée : désignez ses membres.", b.libelle))
        })
    };
    view! {
        <section aria-labelledby="boite-creer">
            <h2 id="boite-creer" class="vs-section-titre">"Ouvrir une boîte de service"</h2>
            <Selection id="boite-code" libelle="Service" valeur=code
                options={CATALOGUE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(creer)>"Créer la boîte"</Bouton>
            </div>
        </section>
    }
}

/// Qui lit cette boîte, et désigner un membre pris dans l'annuaire du personnel.
#[component]
fn Membres(boite: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let membres = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().membres_boite_service(boite).await }
    });
    let annuaire =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let agent = RwSignal::new(String::new());
    let designer = move |_| {
        let Ok(id) = Uuid::parse_str(&agent.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez la personne.".into()));
            return;
        };
        ecriture.lancer(async move {
            let fiche = session::client().fiche_agent(id).await?;
            session::client()
                .designer_membre_boite_service(boite, fiche.identite.personne_id, aujourdhui())
                .await?;
            Ok("Membre désigné.".to_string())
        });
    };
    view! {
        <section aria-labelledby="boite-membres">
            <h2 id="boite-membres" class="vs-section-titre">"Membres de la boîte"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match membres.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des membres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Personne ne lit encore cette boîte."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|m| view! { <li>{m.nom_affiche}</li> }).collect_view()}</ul>
                }.into_any(),
            }}
            {move || match annuaire.get() {
                Some(Ok(l)) => view! {
                    <Selection id="boite-agent" libelle="Ajouter une personne" valeur=agent
                        options={std::iter::once((String::new(), "Choisir…".to_string()))
                            .chain(l.iter().map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())))
                            .collect::<Vec<_>>()}/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(designer)>"Désigner"</Bouton>
                    </div>
                }.into_any(),
                Some(Err(_)) => view! { <p class="texte-attenue">"L'annuaire du personnel n'est pas accessible."</p> }.into_any(),
                None => ().into_any(),
            }}
        </section>
    }
}

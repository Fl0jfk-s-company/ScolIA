//! Matériel (socle 44, lot M2) : inventaire, prêts en cours, demandes d'intervention et signalement d'un problème.
//! L'écran n'ajoute aucune règle (droits, états, unicité du prêt, doublons : serveur). Rien n'est envoyé : les retards
//! sont listés, le rappel reste un geste humain. Lot M3 : tout le personnel réserve le matériel mobile marqué réservable.

mod classement;
mod inventaire;
mod materiel_astreinte;
pub use materiel_astreinte::PageAstreinte;
mod modele;
mod mon_materiel;
mod sortie;
mod suivi;
pub use mon_materiel::PageMonMateriel;

use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, OptionSegment, Segmente, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    a_suivre, composer_bien, composer_pret, composer_pret_classe, composer_reservation,
    composer_signalement, ligne_bien, ligne_demande, ligne_emprunteur, ligne_pret,
    ligne_reservation, CATEGORIES, NATURES, URGENCES,
};

#[component]
pub fn PageMateriel() -> impl IntoView {
    let moteur = use_droits_moteur();
    let biens = LocalResource::new(|| async { session::client().materiel_biens().await });
    let prets = LocalResource::new(|| async { session::client().materiel_prets_ouverts().await });
    let demandes =
        LocalResource::new(|| async { session::client().materiel_interventions(false).await });
    let reservables =
        LocalResource::new(|| async { session::client().materiel_reservables().await });
    let reservations =
        LocalResource::new(|| async { session::client().materiel_reservations(false).await });
    let inventaire_version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        inventaire_version.update(|v| *v += 1);
        reservables.refetch();
        reservations.refetch();
        biens.refetch();
        prets.refetch();
        demandes.refetch();
    }));
    view! {
        <Title text="Matériel"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Matériel".to_string()
            sous_titre="Inventaire, prêts et demandes d'intervention.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><a href="/web/materiel/astreinte">"Astreinte"</a></p>
        <Signaler ecriture=ecriture/>
        <Reserver reservables=reservables reservations=reservations ecriture=ecriture/>
        <section aria-labelledby="mat-demandes">
            <h2 id="mat-demandes" class="vs-section-titre">"Demandes d'intervention"</h2>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune demande."</p> }.into_any(),
                Some(Ok(l)) => {
                    let gerer = moteur.get().a("agenda.lieux.gerer");
                    view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|i| {
                                let (id, version, suivre) = (i.id, i.version, a_suivre(&i));
                                // RSM-175 : le serveur refuse au-delà de 30 jours.
                                let rouvrable = i.etat == "resolue" && (gerer || i.mienne);
                                let texte = ligne_demande(&i);
                                view! {
                                    <li class="voy-ligne">
                                        <span>{texte}</span>
                                        {(gerer && suivre).then(|| view! { <Suivi id=id version=version ecriture=ecriture/> })}
                                        {(gerer && i.salle_id.is_some()).then(|| view! { <Fermeture id=id fermee=i.salle_fermee ecriture=ecriture/> })}
                                        {rouvrable.then(|| view! {
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().materiel_intervention_rouvrir(id).await?;
                                                    Ok("Demande rouverte.".to_string())
                                                })
                                            })>"Toujours en panne"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
        {move || view! { <suivi::Traitements gerer=moteur.get().a("agenda.lieux.gerer")/> }}
        <suivi::EtatsLieux/>
        {move || moteur.get().a("agenda.lieux.gerer").then(|| view! {
            <suivi::Fiches aujourdhui=crate::noyau::temps::aujourdhui()/>
            <suivi::Stocks/>
            <suivi::DureesPret/>
            <inventaire::Tableau ecriture=ecriture/>
            <Inventaire biens=biens ecriture=ecriture/>
            <sortie::SortieInventaire inventaire=inventaire_version recharger_inventaire=Callback::new(move |_| biens.refetch())/>
            <inventaire::ImportTableur ecriture=ecriture/>
            <inventaire::InventairePointage ecriture=ecriture/>
            <inventaire::Etiquettes/>
            <CodesSalles/>
            <classement::Classement inventaire=inventaire_version/>
            <Preter biens=biens ecriture=ecriture/>
            <section aria-labelledby="mat-prets">
                <h2 id="mat-prets" class="vs-section-titre">"Prêts en cours"</h2>
                {move || match prets.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des prêts…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| prets.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun prêt en cours."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|p| {
                                let (id, texte) = (p.id, ligne_pret(&p));
                                view! {
                                    <li class="voy-ligne">
                                        <span>{texte}</span>
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().materiel_retour(id, None).await?;
                                                Ok("Retour enregistré.".to_string())
                                            })
                                        })>"Marquer comme rendu"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
        })}
    }
}

#[component]
fn Reserver(
    reservables: LocalResource<
        Result<Vec<ent_types::materiel::ReservableDto>, ent_web_api::ApiError>,
    >,
    reservations: LocalResource<
        Result<Vec<ent_types::materiel::ReservationDto>, ent_web_api::ApiError>,
    >,
    ecriture: Ecriture,
) -> impl IntoView {
    let bien = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let de = RwSignal::new(String::new());
    let a = RwSignal::new(String::new());
    let intitule = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="mat-reserver">
            <h2 id="mat-reserver" class="vs-section-titre">"Réserver du matériel"</h2>
            {move || match reservables.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du matériel réservable…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reservables.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun matériel n'est ouvert à la réservation."</p> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l
                        .into_iter()
                        .map(|b| (b.id.to_string(), format!("{} · {}", b.etiquette, b.libelle)))
                        .collect();
                    view! {
                        <Selection id="mat-res-bien" libelle="Matériel" valeur=bien options=options/>
                        <ChampTexte id="mat-res-jour" libelle="Jour" valeur=jour genre="date"/>
                        <ChampTexte id="mat-res-de" libelle="De (heure de l'établissement)" valeur=de genre="time"/>
                        <ChampTexte id="mat-res-a" libelle="À" valeur=a genre="time"/>
                        <ChampTexte id="mat-res-intitule" libelle="Pour quel cours ou quelle activité ?" valeur=intitule/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            match composer_reservation(&bien.get_untracked(), &jour.get_untracked(), &de.get_untracked(), &a.get_untracked(), &intitule.get_untracked()) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(s) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        session::client().materiel_reservation_creer(&s).await?;
                                        Ok("Réservation confirmée.".to_string())
                                    })
                                }
                            }
                        })>"Réserver"</Bouton>
                    }.into_any()
                }
            }}
            {move || match reservations.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| {
                            let (id, mienne, texte) = (r.id, r.mienne, ligne_reservation(&r));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {mienne.then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().materiel_reservation_annuler(id).await?;
                                                Ok("Réservation annulée.".to_string())
                                            })
                                        })>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Signaler(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("panne".to_string());
    let urgence = RwSignal::new("normale".to_string());
    let lieu = RwSignal::new(String::new());
    // Code affiché dans la salle : `/web/materiel?salle=B12` le préremplit.
    let requete = leptos_router::hooks::use_query_map();
    let code = RwSignal::new(requete.with_untracked(|q| q.get("salle").unwrap_or_default()));
    let description = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let urgences: Vec<(String, String)> = URGENCES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section aria-labelledby="mat-signaler">
            <h2 id="mat-signaler" class="vs-section-titre">"Signaler un problème"</h2>
            <Selection id="mat-nature" libelle="De quoi s'agit-il ?" valeur=nature options=natures/>
            <Selection id="mat-urgence" libelle="Urgence" valeur=urgence options=urgences/>
            <ChampTexte id="mat-salle" libelle="Code de la salle (facultatif, affiché sur la porte)" valeur=code/>
            <ChampTexte id="mat-lieu" libelle="Où ? (salle, couloir, équipement)" valeur=lieu/>
            <ZoneTexte id="mat-description" libelle="Ce qui se passe" valeur=description/>
            <p class="texte-attenue">"Ne citez aucun nom d'élève : décrivez seulement ce qui est cassé ou dangereux. Les faits de discipline se signalent en vie scolaire."</p>
            <materiel_astreinte::AvantEnvoi nature=nature lieu=lieu/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_signalement(&nature.get_untracked(), &urgence.get_untracked(), &lieu.get_untracked(), &description.get_untracked(), &code.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(s) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().materiel_intervention_ouvrir(&s).await.map_err(|e| match e {
                                ent_web_api::ApiError::Introuvable(_) if s.salle_code.is_some() => ent_web_api::ApiError::Conflit(
                                    "aucune salle ne porte ce code, vérifiez l'affiche sur la porte".into(),
                                ),
                                autre => autre,
                            })?;
                            Ok("Demande transmise au gestionnaire.".to_string())
                        })
                    }
                }
            })>"Envoyer la demande"</Bouton>
        </section>
    }
}

/// Fermer la salle d'une demande, puis la rouvrir en disant ce qui a été vérifié.
#[component]
fn Fermeture(id: Uuid, fermee: bool, ecriture: Ecriture) -> impl IntoView {
    let constat = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    if !fermee {
        return view! {
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().materiel_salle_fermer(id).await?;
                    Ok("Salle fermée : elle n'est plus réservable.".to_string())
                })
            })>"Fermer la salle"</Bouton>
        }
        .into_any();
    }
    view! {
        <details>
            <summary>"Salle fermée : la rouvrir"</summary>
            <ChampTexte id=format!("mat-constat-{id}") libelle="Ce qui a été vérifié" valeur=constat/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let c = constat.get_untracked();
                if c.trim().chars().count() < 3 {
                    erreur.set(Some("Dites ce qui a été vérifié.".into()));
                    return;
                }
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().materiel_salle_rouvrir(id, c.trim()).await?;
                    Ok("Salle rouverte.".to_string())
                })
            })>"Rouvrir la salle"</Bouton>
        </details>
    }
    .into_any()
}

/// Planche PDF des codes à afficher dans les salles.
#[component]
fn CodesSalles() -> impl IntoView {
    let planche = RwSignal::new(None::<Result<ent_types::cdi_campagne::PlancheCdiDto, String>>);
    view! {
        <section aria-labelledby="mat-codes-salles">
            <h2 id="mat-codes-salles" class="vs-section-titre">"Codes à afficher dans les salles"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                leptos::task::spawn_local(async move {
                    let r = session::client().materiel_salles_etiquettes().await;
                    planche.set(Some(r.map_err(|_| "Aucune salle à imprimer.".to_string())));
                });
            })>"Préparer la planche"</Bouton>
            {move || planche.get().map(|r| match r {
                Err(m) => view! { <p class="texte-attenue">{m}</p> }.into_any(),
                Ok(p) => view! {
                    <p><a download=p.nom.clone() href=format!("data:application/pdf;base64,{}", p.pdf_base64)>
                        {format!("Télécharger ({} salle(s))", p.nombre)}
                    </a></p>
                }.into_any(),
            })}
        </section>
    }
}

#[component]
fn Suivi(id: Uuid, version: i32, ecriture: Ecriture) -> impl IntoView {
    let note = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |etat: &'static str, message: &'static str| {
        Callback::new(move |_| {
            let n = note.get_untracked();
            if etat == "refusee" && n.trim().is_empty() {
                erreur.set(Some("Un refus se motive.".into()));
                return;
            }
            erreur.set(None);
            ecriture.lancer(async move {
                session::client()
                    .materiel_intervention_suivre(
                        id,
                        etat,
                        version,
                        Some(n.trim()).filter(|t| !t.is_empty()),
                    )
                    .await?;
                Ok(message.to_string())
            })
        })
    };
    view! {
        <details>
            <summary>"Suivre"</summary>
            <ChampTexte id=format!("mat-note-{id}") libelle="Note (obligatoire pour un refus)" valeur=note/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer("en_cours", "Demande prise en charge.")>"Prendre en charge"</Bouton>
            <Bouton en_cours=ecriture.en_cours on_click=envoyer("resolue", "Demande résolue.")>"Résolue"</Bouton>
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=envoyer("refusee", "Demande refusée.")>"Refuser"</Bouton>
        </details>
    }
}

#[component]
fn Inventaire(
    biens: LocalResource<Result<Vec<ent_types::materiel::BienDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let etiquette = RwSignal::new(String::new());
    let categorie = RwSignal::new("informatique".to_string());
    let libelle = RwSignal::new(String::new());
    let serie = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = CATEGORIES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section aria-labelledby="mat-inventaire">
            <h2 id="mat-inventaire" class="vs-section-titre">"Inventaire"</h2>
            <ChampTexte id="mat-etiquette" libelle="Étiquette (unique)" valeur=etiquette/>
            <Selection id="mat-categorie" libelle="Catégorie" valeur=categorie options=options/>
            <ChampTexte id="mat-libelle" libelle="Désignation" valeur=libelle/>
            <ChampTexte id="mat-serie" libelle="Numéro de série" valeur=serie/>
            <ChampTexte id="mat-lieu-bien" libelle="Lieu de rangement" valeur=lieu/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_bien(&etiquette.get_untracked(), &categorie.get_untracked(), &libelle.get_untracked(), &serie.get_untracked(), &lieu.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(s) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().materiel_bien_creer(&s).await?;
                            Ok("Bien ajouté à l'inventaire.".to_string())
                        })
                    }
                }
            })>"Ajouter à l'inventaire"</Bouton>
            {move || match biens.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'inventaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| biens.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"L'inventaire est vide."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|b| {
                            let (id, version, etat, texte) = (b.id, b.version, b.etat.clone(), ligne_bien(&b));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {(etat == "en_service" && !b.prete).then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().materiel_bien_etat(id, "en_reparation", version).await?;
                                                Ok("Bien mis en réparation.".to_string())
                                            })
                                        })>"Mettre en réparation"</Bouton>
                                    })}
                                    {(etat == "en_service").then(|| {
                                        let reservable = b.reservable;
                                        view! {
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().materiel_bien_reservable(id, !reservable, version).await?;
                                                    Ok(if reservable { "Le bien n'est plus réservable." } else { "Le bien est ouvert à la réservation." }.to_string())
                                                })
                                            })>{if reservable { "Ne plus réserver" } else { "Ouvrir à la réservation" }}</Bouton>
                                        }
                                    })}
                                    {(etat == "en_reparation").then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().materiel_bien_etat(id, "en_service", version).await?;
                                                Ok("Bien remis en service.".to_string())
                                            })
                                        })>"Remettre en service"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Preter(
    biens: LocalResource<Result<Vec<ent_types::materiel::BienDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let bien = RwSignal::new(String::new());
    let q = RwSignal::new(String::new());
    let retour = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<(String, Uuid, String)>);
    let erreur = RwSignal::new(None::<String>);
    let pour = RwSignal::new("personne".to_string());
    let classe = RwSignal::new(String::new());
    let classes = LocalResource::new(|| async {
        session::client()
            .mes_classes(crate::noyau::temps::aujourdhui())
            .await
    });
    let trouves = LocalResource::new(move || {
        let t = q.get();
        async move {
            if t.trim().chars().count() < 2 {
                Ok(Vec::new())
            } else {
                session::client().materiel_emprunteurs(&t).await
            }
        }
    });
    // La date de retour est préremplie avec la durée habituelle de la catégorie ; elle reste modifiable.
    let durees = LocalResource::new(|| async { session::client().materiel_durees_pret().await });
    Effect::new(move |_| {
        let choisi_bien = bien.get();
        let jours = biens
            .get()
            .and_then(|b| b.ok())
            .and_then(|l| l.into_iter().find(|b| b.id.to_string() == choisi_bien))
            .and_then(|b| {
                durees
                    .get()
                    .and_then(|d| d.ok())
                    .and_then(|d| d.into_iter().find(|d| d.categorie == b.categorie))
                    .and_then(|d| d.jours)
            });
        if let Some(j) = jours {
            let d = crate::noyau::temps::aujourdhui() + chrono::Duration::days(j.into());
            retour.set(d.format("%Y-%m-%d").to_string());
        }
    });
    view! {
        <section aria-labelledby="mat-preter">
            <h2 id="mat-preter" class="vs-section-titre">"Prêter un bien"</h2>
            {move || {
                let options: Vec<(String, String)> = biens
                    .get()
                    .and_then(|b| b.ok())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|b| b.etat == "en_service" && !b.prete)
                    .map(|b| (b.id.to_string(), format!("{} · {}", b.etiquette, b.libelle)))
                    .collect();
                view! { <Selection id="mat-pret-bien" libelle="Bien à prêter" valeur=bien options=options/> }
            }}
            <Segmente nom="mat-pret-pour" legende="Prêter à" valeur=pour options=vec![
                OptionSegment::new("personne", "Une personne"),
                OptionSegment::new("classe", "Une classe"),
            ]/>
            {move || (pour.get() == "classe").then(|| {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisissez la classe".to_string()))
                    .chain(classes.get().and_then(|c| c.ok()).unwrap_or_default().into_iter().map(|c| (c.id.to_string(), c.libelle)))
                    .collect();
                view! { <Selection id="mat-pret-classe" libelle="Classe" valeur=classe options=options/> }
            })}
            <ChampTexte id="mat-pret-q" libelle="Emprunteur, ou agent responsable pour une classe (nom, 2 lettres au moins)" valeur=q/>
            {move || choisi.get().map(|(_, _, t)| view! { <p role="status">{format!("Personne choisie : {t}")}</p> })}
            {move || match trouves.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| {
                            let (genre, id, texte) = (e.genre.clone(), e.id, ligne_emprunteur(&e));
                            let t2 = texte.clone();
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisi.set(Some((genre.clone(), id, t2.clone()))))>"Choisir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            <ChampTexte id="mat-pret-retour" libelle="Retour prévu le" valeur=retour genre="date"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                if pour.get_untracked() == "classe" {
                    match composer_pret_classe(&bien.get_untracked(), &classe.get_untracked(), choisi.get_untracked().map(|(g, i, _)| (g, i)), &retour.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok((b, c, resp, r)) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().materiel_preter_classe(b, c, resp, &r).await?;
                                choisi.set(None);
                                Ok("Prêt à la classe enregistré.".to_string())
                            })
                        }
                    }
                    return;
                }
                match composer_pret(&bien.get_untracked(), choisi.get_untracked().map(|(g, i, _)| (g, i)), &retour.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok((b, g, i, r)) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().materiel_preter(b, &g, i, &r).await?;
                            choisi.set(None);
                            Ok("Prêt enregistré.".to_string())
                        })
                    }
                }
            })>"Enregistrer le prêt"</Bouton>
        </section>
    }
}

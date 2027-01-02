//! **Présences au CDI** (socle 45, lot BIB6) : la journée (responsable présent, élèves attendus et présents), l'envoi par la
//! vie scolaire, les fermetures, et les créneaux d'ouverture (réglage).

use chrono::Datelike;
use ent_types::cdi_lieu::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, LienBouton, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{lire_heure, non_arrive, DroitsCdi, JOURS_SEMAINE};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, maintenant};

#[component]
pub fn Presences(droits: DroitsCdi) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let journee = LocalResource::new(move || {
        let _ = version.get();
        let j = jour.get().parse::<chrono::NaiveDate>().ok();
        async move {
            match j {
                Some(j) => session::client().cdi_journee(j).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let jour_choisi = move || jour.get_untracked().parse::<chrono::NaiveDate>().ok();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="cdi-jour" libelle="Jour" valeur=jour genre="date"/>
        {move || match journee.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la journée…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journee.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(j))) => view! { <Journee j=j preter=droits.preter ecriture=ecriture/> }.into_any(),
        }}
        <div class="dis-actions">
            // CDI-201 : le fait part vers la vie scolaire par la déclaration d'incident (socle 13).
            {droits.preter.then(|| view! {
                <LienBouton href="/web/discipline/declarer?lieu=cdi" variante=Variante::Secondaire>"Signaler un incident au CDI"</LienBouton>
            })}
            // CDI-202 : un espace du CDI est une salle (socle 19) ; son responsable accepte ou refuse.
            <LienBouton href="/web/salles" variante=Variante::Secondaire>"Réserver un espace pour une classe"</LienBouton>
        </div>
        <Envoyer jour=Callback::new(move |_| jour_choisi()) ecriture=ecriture/>
        {droits.preter.then(|| view! { <Ouvrir jour=Callback::new(move |_| jour_choisi()) ecriture=ecriture/> })}
        {droits.parametrer.then(|| view! {
            <Creneaux ecriture=ecriture version=version/>
            <AlerteNonArrives/>
            <Frequentation/>
        })}
    }
}

#[component]
fn Journee(j: JourneeCdiDto, preter: bool, ecriture: Ecriture) -> impl IntoView {
    let jour_courant = j.jour == aujourdhui();
    let ouvert = if j.creneaux.is_empty() {
        "Le CDI n'ouvre pas ce jour-là.".to_string()
    } else {
        j.creneaux
            .iter()
            .map(|c| {
                format!(
                    "{}–{} ({} places)",
                    c.debut.format("%H:%M"),
                    c.fin.format("%H:%M"),
                    c.jauge
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let presents = j.venues.iter().filter(|v| v.statut == "present").count();
    view! {
        <p>{ouvert}</p>
        {j.responsables.is_empty().then(|| view! { <p>"Aucun responsable déclaré présent : le CDI n'accueille pas."</p> })}
        {j.responsables.into_iter().map(|r| {
            let id = r.id;
            view! {
                <p>
                    {format!("Responsable : {} ({}–{}) ", r.nom, r.debut.format("%H:%M"), r.fin.format("%H:%M"))}
                    {preter.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_retirer_responsable(id).await.map(|()| "Présence retirée.".to_string())
                            });
                        })>"Retirer"</Bouton>
                    })}
                </p>
            }
        }).collect_view()}
        {j.fermetures.into_iter().map(|f| {
            let id = f.id;
            let plage = f.debut.zip(f.fin).map_or("toute la journée".to_string(), |(d, f)| format!("{}–{}", d.format("%H:%M"), f.format("%H:%M")));
            view! {
                <p>
                    <Badge libelle="Fermé" ton=TonEtat::Mal/>
                    {format!(" {plage} : {} ", f.motif)}
                    {preter.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cdi_annuler_fermeture(id).await.map(|()| "Fermeture annulée : les élèves retirés sont de nouveau attendus.".to_string())
                            });
                        })>"Annuler la fermeture"</Bouton>
                    })}
                </p>
            }
        }).collect_view()}
        <h3>{format!("Élèves ({presents} présent(s))")}</h3>
        {j.venues.is_empty().then(|| view! { <EtatVide titre="Personne" message="Aucun élève attendu ni présent."/> })}
        <ul class="voy-liste voy-liste--simple">
            {j.venues.into_iter().map(|v| view! { <Venue v=v jour_courant=jour_courant ecriture=ecriture/> }).collect_view()}
        </ul>
    }
}

#[component]
fn Venue(v: VenueCdiDto, jour_courant: bool, ecriture: Ecriture) -> impl IntoView {
    let id = v.id;
    let pointer = move |geste: &'static str, fait: &'static str| {
        let p = PointageVenueCdi {
            geste: geste.to_string(),
            heure: maintenant(),
        };
        ecriture.lancer(async move {
            session::client()
                .cdi_pointer_venue(id, &p)
                .await
                .map(|()| fait.to_string())
        });
    };
    let absent = non_arrive(&v.statut, v.debut, jour_courant, maintenant());
    let etat = match v.statut.as_str() {
        "attendu" => "Attendu",
        "present" => "Présent",
        _ => "Parti",
    };
    view! {
        <li class="voy-ligne">
            <span>{format!("{} · {}–{} · {etat}", v.eleve, v.debut.format("%H:%M"), v.fin.format("%H:%M"))}</span>
            {absent.then(|| view! { <Badge libelle="Non arrivé : prévenir la vie scolaire" ton=TonEtat::Mal/> })}
            {(v.statut == "attendu").then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| pointer("arrivee", "Arrivée pointée."))>"Arrivé"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer("annulation", "Venue annulée."))>"Annuler"</Bouton>
            })}
            {(v.statut == "present").then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer("depart", "Départ pointé."))>"Parti"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Envoyer(jour: Callback<(), Option<chrono::NaiveDate>>, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<(Uuid, String)>::new());
    let choisis = RwSignal::new(Vec::<(Uuid, String)>::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let deja_la = RwSignal::new("envoyer".to_string());
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = texte.get_untracked();
        if q.trim().is_empty() {
            ecriture.manque("Saisissez quelques lettres à chercher.");
            return;
        }
        leptos::task::spawn_local(async move {
            match session::client().messagerie_chercher_eleves(&q).await {
                Ok(l) => {
                    resultats.try_set(
                        l.into_iter()
                            .map(|e| (e.id, format!("{} {}", e.prenom, e.nom)))
                            .collect(),
                    );
                }
                Err(e) => {
                    ecriture.erreur.try_set(Some(e.to_string()));
                }
            }
        });
    };
    let valider = move |_| {
        let (Some(j), Some(d), Some(f)) = (
            jour.run(()),
            lire_heure(&debut.get_untracked()),
            lire_heure(&fin.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez le jour et les deux heures.".into()));
            return;
        };
        let n = NouvelleVenueCdi {
            eleve_ids: choisis
                .get_untracked()
                .into_iter()
                .map(|(i, _)| i)
                .collect(),
            jour: j,
            debut: d,
            fin: f,
            deja_la: deja_la.get_untracked() == "la",
        };
        if n.eleve_ids.is_empty() {
            ecriture
                .erreur
                .set(Some("Choisissez au moins un élève.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client().cdi_ajouter_venues(&n).await?;
            choisis.try_set(Vec::new());
            Ok("Enregistré.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-envoi">
            <h3 id="cdi-envoi" class="vs-section-titre">"Envoyer ou accueillir des élèves"</h3>
            <form class="dis-ligne" role="search" on:submit=chercher>
                <ChampTexte id="cdi-envoi-q" libelle="Élève (nom, prénom ou classe)" valeur=texte/>
                <button type="submit" class="ui-btn ui-btn--secondaire">"Chercher"</button>
            </form>
            <ul class="voy-liste voy-liste--simple">
                {move || resultats.get().into_iter().map(|(i, nom)| {
                    let n = nom.clone();
                    view! {
                        <li class="voy-ligne">
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                choisis.update(|c| if !c.iter().any(|(x, _)| *x == i) { c.push((i, n.clone())) });
                                resultats.set(Vec::new());
                            })>{format!("Ajouter {nom}")}</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <p>{move || choisis.get().iter().map(|(_, n)| n.clone()).collect::<Vec<_>>().join(", ")}</p>
            <div class="dis-ligne">
                <ChampTexte id="cdi-envoi-debut" libelle="De" valeur=debut genre="time"/>
                <ChampTexte id="cdi-envoi-fin" libelle="À" valeur=fin genre="time"/>
                <Selection id="cdi-envoi-mode" libelle="Situation" valeur=deja_la
                    options={vec![("envoyer".to_string(), "Envoyé au CDI".to_string()), ("la".to_string(), "Déjà au CDI".to_string())]}/>
            </div>
            <Bouton variante=Variante::Primaire on_click=Callback::new(valider)>"Enregistrer"</Bouton>
        </section>
    }
}

#[component]
fn Ouvrir(jour: Callback<(), Option<chrono::NaiveDate>>, ecriture: Ecriture) -> impl IntoView {
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let present = move |_| {
        let (Some(j), Some(d), Some(f)) = (
            jour.run(()),
            lire_heure(&debut.get_untracked()),
            lire_heure(&fin.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez le jour et les deux heures.".into()));
            return;
        };
        let r = DeclarerResponsableCdi {
            jour: j,
            debut: d,
            fin: f,
        };
        ecriture.lancer(async move {
            session::client()
                .cdi_declarer_responsable(&r)
                .await
                .map(|()| "Présence enregistrée.".to_string())
        });
    };
    let confirmer = RwSignal::new(false);
    let fermer = move || {
        let Some(j) = jour.run(()) else { return };
        let n = NouvelleFermetureCdi {
            jour: j,
            debut: lire_heure(&debut.get_untracked()),
            fin: lire_heure(&fin.get_untracked()),
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().cdi_fermer(&n).await.map(|_| {
                "CDI fermé : les élèves attendus sur cette plage sont retirés.".to_string()
            })
        });
    };
    // Deux heures vides ferment la journée entière : on le fait confirmer.
    let demander = move |_| {
        if debut.get_untracked().is_empty()
            && fin.get_untracked().is_empty()
            && !motif.get_untracked().trim().is_empty()
        {
            confirmer.set(true);
        } else {
            fermer();
        }
    };
    view! {
        <Confirmation ouvert=confirmer id="cdi-ferme-journee" titre="Fermer toute la journée ?"
            message="Tous les élèves attendus ce jour-là seront retirés." libelle_confirmer="Fermer la journée"
            on_confirmer=Callback::new(move |_| fermer())/>
        <section aria-labelledby="cdi-responsable">
            <h3 id="cdi-responsable" class="vs-section-titre">"Présence du responsable et fermeture"</h3>
            <div class="dis-ligne">
                <ChampTexte id="cdi-resp-debut" libelle="De" valeur=debut genre="time"/>
                <ChampTexte id="cdi-resp-fin" libelle="À" valeur=fin genre="time"/>
                <ChampTexte id="cdi-ferme-motif" libelle="Motif de fermeture" valeur=motif aide="Laisser les heures vides ferme toute la journée."/>
            </div>
            <Bouton variante=Variante::Primaire on_click=Callback::new(present)>"Je suis présent au CDI"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(demander)>"Fermer le CDI"</Bouton>
        </section>
    }
}

#[component]
fn Creneaux(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_creneaux().await }
    });
    let jour = RwSignal::new(aujourdhui().weekday().number_from_monday().to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let jauge = RwSignal::new("30".to_string());
    let reservable = RwSignal::new(true);
    let ajouter = move |_| {
        let (Ok(js), Some(d), Some(f), Ok(places)) = (
            jour.get_untracked().parse::<i16>(),
            lire_heure(&debut.get_untracked()),
            lire_heure(&fin.get_untracked()),
            jauge.get_untracked().trim().parse::<i32>(),
        ) else {
            ecriture.erreur.set(Some(
                "Indiquez le jour, les deux heures et le nombre de places.".into(),
            ));
            return;
        };
        let n = NouveauCreneauCdi {
            jour_semaine: js,
            debut: d,
            fin: f,
            jauge: places,
            reservable: reservable.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .cdi_ajouter_creneau(&n)
                .await
                .map(|_| "Créneau ajouté.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-creneaux">
            <h3 id="cdi-creneaux" class="vs-section-titre">"Horaires d'ouverture"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des horaires…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            let nom = JOURS_SEMAINE.iter().find(|(n, _)| *n == c.jour_semaine.to_string()).map_or("", |(_, l)| *l);
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{nom} {}–{} · {} places", c.debut.format("%H:%M"), c.fin.format("%H:%M"), c.jauge) + if c.reservable { " · réservable" } else { "" }}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().cdi_retirer_creneau(id).await.map(|()| "Créneau retiré.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="dis-ligne">
                <Selection id="cdi-creneau-jour" libelle="Jour" valeur=jour
                    options={JOURS_SEMAINE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <ChampTexte id="cdi-creneau-debut" libelle="Ouvre à" valeur=debut genre="time"/>
                <ChampTexte id="cdi-creneau-fin" libelle="Ferme à" valeur=fin genre="time"/>
                <ChampTexte id="cdi-creneau-jauge" libelle="Places" valeur=jauge genre="number"/>
            </div>
            <Case id="cdi-creneau-reservable" libelle="Les élèves peuvent réserver leur place" coche=reservable/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Ajouter le créneau"</Bouton>
        </section>
    }
}

/// Alerte à la vie scolaire quand un élève attendu n'arrive pas.
#[component]
fn AlerteNonArrives() -> impl IntoView {
    // Son propre retour, à côté du bouton : ce réglage est tout en bas de la page.
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let actif = RwSignal::new(true);
    let minutes = RwSignal::new("10".to_string());
    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            if let Ok(r) = session::client().cdi_reglage_non_arrives().await {
                actif.set(r.actif);
                minutes.set(r.minutes.to_string());
            }
        });
    });
    view! {
        <section aria-labelledby="cdi-non-arrives">
            <h2 id="cdi-non-arrives" class="vs-section-titre">"Élèves non arrivés"</h2>
            <Case id="cdi-alerte" libelle="Prévenir la vie scolaire quand un élève attendu n'arrive pas" coche=actif/>
            <ChampTexte id="cdi-alerte-minutes" libelle="Après combien de minutes (1 à 60)" valeur=minutes genre="number"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let r = ReglageNonArrivesDto { actif: actif.get_untracked(), minutes: minutes.get_untracked().parse().unwrap_or(0) };
                ecriture.lancer(async move {
                    session::client().cdi_reglage_non_arrives_poser(&r).await?;
                    Ok("Réglage enregistré.".to_string())
                })
            })>"Enregistrer"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// Passages sur une période, sans aucun nom.
#[component]
fn Frequentation() -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    Effect::new(move |_| {
        au.set(aujourdhui().to_string());
        du.set((aujourdhui() - chrono::Duration::days(30)).to_string());
    });
    let donnees = LocalResource::new(move || {
        let periode = du
            .get()
            .parse::<chrono::NaiveDate>()
            .ok()
            .zip(au.get().parse::<chrono::NaiveDate>().ok());
        async move {
            match periode {
                Some((d, a)) => session::client().cdi_frequentation(d, a).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section aria-labelledby="cdi-frequentation">
            <h2 id="cdi-frequentation" class="vs-section-titre">"Fréquentation"</h2>
            <ChampTexte id="cdi-freq-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="cdi-freq-au" libelle="Au" valeur=au genre="date"/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Calcul de la fréquentation…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(f))) => view! {
                    <p>{format!("{} passage(s) sur {} jour(s), dont {} envoyé(s) par la vie scolaire. Élèves différents : {}.",
                        f.passages, f.jours_ouverts, f.envoyes_par_la_vie_scolaire,
                        f.eleves.map_or_else(|| "moins de cinq".to_string(), |n| n.to_string()))}</p>
                    <ul class="voy-liste voy-liste--simple">
                        {f.cases.into_iter().map(|c| view! {
                            <li class="voy-ligne">{format!("{} à {} h : {}",
                                JOURS_SEMAINE.get((c.jour_semaine - 1).max(0) as usize).map_or("?", |(_, l)| *l), c.heure, c.passages)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

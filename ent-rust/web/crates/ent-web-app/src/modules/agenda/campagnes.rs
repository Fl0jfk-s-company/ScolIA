//! Campagnes de rendez-vous (socle 19, AG5) : l'organisateur monte une campagne (hôtes, créneaux,
//! ouverture) ; la famille voit les campagnes ouvertes pour son enfant, réserve un créneau ou
//! s'inscrit en liste d'attente. Droits, capacité et plafonds sont décidés par le serveur.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::{
    AjouterHoteCampagne, AjouterHotesClasse, CampagneVue, CreneauCampagneVue, GenererCreneaux,
    NouvelleCampagne,
};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::soiree::SuitesCampagne;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, lire_heure};

pub fn libelle_statut_campagne(statut: &str) -> &'static str {
    match statut {
        "brouillon" => "Brouillon",
        "ouverte" => "Ouverte aux familles",
        "suspendue" => "Suspendue",
        "close" => "Close",
        _ => "—",
    }
}

/// Actions proposées selon l'état (le serveur reste juge).
pub fn actions_campagne(statut: &str) -> &'static [(&'static str, &'static str)] {
    match statut {
        "brouillon" => &[("ouvrir", "Ouvrir aux familles")],
        "ouverte" => &[("suspendre", "Suspendre"), ("fermer", "Fermer")],
        "suspendue" => &[("ouvrir", "Rouvrir"), ("fermer", "Fermer")],
        _ => &[],
    }
}

pub fn composer_campagne(
    nom: &str,
    duree: &str,
    plafond: &str,
) -> Result<NouvelleCampagne, String> {
    let nom = nom.trim();
    if nom.is_empty() {
        return Err("Donnez un nom à la campagne.".into());
    }
    let duree: i16 = duree
        .trim()
        .parse()
        .ok()
        .filter(|d| (5..=60).contains(d))
        .ok_or("Durée d'un créneau : 5 à 60 minutes.")?;
    let plafond: i16 = plafond
        .trim()
        .parse()
        .ok()
        .filter(|p| (1..=30).contains(p))
        .ok_or("Rendez-vous par famille : 1 à 30.")?;
    Ok(NouvelleCampagne {
        nom: nom.to_string(),
        nature: None,
        duree_min: Some(duree),
        ouverture_le: None,
        fermeture_le: None,
        plafond_par_famille: Some(plafond),
        un_par_hote: None,
    })
}

pub fn composer_generation(jour: &str, debut: &str, fin: &str) -> Result<GenererCreneaux, String> {
    let jour = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Choisissez le jour.".to_string())?;
    let debut: NaiveTime = lire_heure(debut).ok_or("Heure de début invalide.")?;
    let fin = lire_heure(fin).ok_or("Heure de fin invalide.")?;
    if fin <= debut {
        return Err("La fin doit être après le début.".into());
    }
    Ok(GenererCreneaux {
        hote_user_id: None,
        jour,
        heure_debut: debut,
        heure_fin: fin,
        eviter_occupations: None,
    })
}

#[component]
pub fn PageCampagnes() -> impl IntoView {
    let rechargement = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| rechargement.update(|n| *n += 1)));
    let donnees = LocalResource::new(move || {
        let _ = rechargement.get();
        async { session::client().agenda_campagnes().await }
    });
    let nom = RwSignal::new(String::new());
    let duree = RwSignal::new("10".to_string());
    let plafond = RwSignal::new("12".to_string());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <Title text="Campagnes de rendez-vous"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Campagnes de rendez-vous".to_string()
            sous_titre="Réunions parents-professeurs et autres prises de rendez-vous en nombre : les hôtes, les créneaux, puis l'ouverture aux familles.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <form on:submit=move |ev| {
            ev.prevent_default();
            match composer_campagne(&nom.get_untracked(), &duree.get_untracked(), &plafond.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok(n) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().agenda_campagne_creer(&n).await?;
                        nom.set(String::new());
                        Ok("Campagne créée.".to_string())
                    });
                }
            }
        }>
            <h2>"Nouvelle campagne"</h2>
            <ChampTexte id="camp-nom" libelle="Nom" valeur=nom/>
            <ChampTexte id="camp-duree" libelle="Durée d'un créneau (minutes)" genre="number" valeur=duree/>
            <ChampTexte id="camp-plafond" libelle="Rendez-vous par famille au plus" genre="number" valeur=plafond/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton>
        </form>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune campagne".to_string() message="Créez la première ci-dessus.".to_string()/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter()
                .map(|c| view! { <Campagne campagne=c ecriture=ecriture/> })
                .collect_view()
                .into_any(),
        }}
    }
}

#[component]
fn Campagne(campagne: CampagneVue, ecriture: Ecriture) -> impl IntoView {
    let id = campagne.id;
    let close = campagne.statut == "close";
    let resume = format!(
        "{} créneaux, {} réservés, {} bloqués · {} min",
        campagne.creneaux_total,
        campagne.creneaux_reserves,
        campagne.creneaux_bloques,
        campagne.duree_min
    );
    let actions = actions_campagne(&campagne.statut);
    let fermer = RwSignal::new(false);
    let appliquer = move |action: &'static str| {
        ecriture.lancer(async move {
            session::client().agenda_campagne_statut(id, action).await?;
            Ok("Campagne mise à jour.".to_string())
        });
    };
    view! {
        <section class="agd-rdv">
            <h2>{campagne.nom.clone()}</h2>
            <Badge ton=TonEtat::Info libelle=libelle_statut_campagne(&campagne.statut)/>
            <p>{resume}</p>
            <ul class="ui-liste">
                {campagne.hotes.iter().map(|h| view! {
                    <li class="ui-liste__element">
                        {format!("{} : {} créneaux, {} réservés", h.nom.clone().unwrap_or_default(), h.creneaux, h.reserves)}
                    </li>
                }).collect_view()}
            </ul>
            {(!close).then(|| view! {
                <AjouterHote campagne=id ecriture=ecriture/>
                <AjouterClasse campagne=id ecriture=ecriture/>
                <Generer campagne=id ecriture=ecriture/>
            })}
            {actions.iter().map(|(action, libelle)| {
                let (action, libelle) = (*action, *libelle);
                view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            if action == "fermer" { fermer.set(true) } else { appliquer(action) }
                        })>{libelle}</Bouton>
                }
            }).collect_view()}
            <SansRendezVous campagne=id ouverte={campagne.statut == "ouverte"} ecriture=ecriture/>
            <SuitesCampagne campagne=id nom=campagne.nom.clone() ecriture=ecriture/>
            <Confirmation ouvert=fermer id=format!("camp-{id}-fermer") titre="Fermer la campagne ?"
                message="Une campagne fermée ne se rouvre pas. Les rendez-vous déjà pris sont conservés. Pour une pause, choisissez Suspendre."
                libelle_confirmer="Fermer définitivement" danger=true
                on_confirmer=Callback::new(move |_| appliquer("fermer"))/>
        </section>
    }
}

#[component]
fn AjouterHote(campagne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let trouves = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().annuaire_personnel(&q, "actif").await
        }
    });
    view! {
        <ChampTexte id=format!("camp-{campagne}-hote") libelle="Ajouter un membre du personnel" genre="search" valeur=saisie/>
        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
            on_click=Callback::new(move |_| recherche.set(saisie.get_untracked().trim().to_string()))>
            "Chercher"
        </Bouton>
        {move || match trouves.get() {
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche))).map(|(user, nom)| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let h = AjouterHoteCampagne { user_id: user, salle_id: None, modalite: None };
                            session::client().agenda_campagne_hote(campagne, &h).await?;
                            Ok("Hôte ajouté.".to_string())
                        });
                    })>{format!("Ajouter {nom}")}</Bouton>
            }).collect_view().into_any(),
            None => ().into_any(),
        }}
    }
}

#[component]
fn AjouterClasse(campagne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    view! {
        {move || match classes.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let mut o = vec![(String::new(), "— Classe —".to_string())];
                o.extend(l.iter().map(|c| (c.id.to_string(), c.libelle.clone())));
                view! {
                    <Selection id=format!("camp-{campagne}-classe") libelle="Ajouter tous les professeurs d'une classe" valeur=classe options=o/>
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let Ok(classe_id) = Uuid::parse_str(&classe.get_untracked()) else { return };
                            ecriture.lancer(async move {
                                let h = AjouterHotesClasse { classe_id, modalite: None };
                                let v = session::client().agenda_campagne_hotes_classe(campagne, &h).await?;
                                Ok(format!("La campagne compte {} hôte(s).", v.hotes.len()))
                            });
                        })>"Ajouter les professeurs"</Bouton>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

/// Familles qui n'ont encore rien pris : liste à la demande, puis relance écrite (campagne ouverte).
#[component]
fn SansRendezVous(campagne: Uuid, ouverte: bool, ecriture: Ecriture) -> impl IntoView {
    let voir = RwSignal::new(false);
    let confirmer = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let v = voir.get();
        async move {
            if v {
                session::client().agenda_campagne_sans_rdv(campagne).await
            } else {
                Ok(Vec::new())
            }
        }
    });
    view! {
        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
            on_click=Callback::new(move |_| { if voir.get_untracked() { liste.refetch() } else { voir.set(true) } })>
            "Familles sans rendez-vous"
        </Bouton>
        {move || voir.get().then(|| match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Recherche des familles…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="ui-aide">"Toutes les familles concernées ont un rendez-vous."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <p>{format!("{} élève(s) des classes des hôtes sans aucun rendez-vous :", l.len())}</p>
                <ul>{l.into_iter().map(|e| view! { <li>{format!("{} ({})", e.nom, e.classe)}</li> }).collect_view()}</ul>
                {ouverte.then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| confirmer.set(true))>"Écrire à ces familles"</Bouton>
                })}
            }.into_any(),
        })}
        <Confirmation ouvert=confirmer id=format!("camp-{campagne}-relance") titre="Écrire aux familles sans rendez-vous ?"
            message="Les responsables reçoivent une notification et un message. Une seule relance par jour est envoyée."
            libelle_confirmer="Envoyer"
            on_confirmer=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let n = session::client().agenda_campagne_relancer(campagne).await?;
                    Ok(format!("{n} personne(s) prévenue(s)."))
                });
            })/>
    }
}

#[component]
fn Generer(campagne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new("17:00".to_string());
    let fin = RwSignal::new("20:00".to_string());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <form on:submit=move |ev| {
            ev.prevent_default();
            match composer_generation(&jour.get_untracked(), &debut.get_untracked(), &fin.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok(g) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        let n = session::client().agenda_campagne_generer(campagne, &g).await?;
                        Ok(format!("{n} créneaux créés."))
                    });
                }
            }
        }>
            <ChampTexte id=format!("camp-{campagne}-jour") libelle="Jour" genre="date" valeur=jour/>
            <ChampTexte id=format!("camp-{campagne}-de") libelle="De" genre="time" valeur=debut/>
            <ChampTexte id=format!("camp-{campagne}-a") libelle="À" genre="time" valeur=fin/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                "Générer les créneaux de tous les hôtes"
            </Bouton>
        </form>
    }
}

/// Famille : les campagnes ouvertes pour un enfant et leurs créneaux.
#[component]
pub fn ReserverEnCampagne(ecriture: Ecriture) -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    let enfant = RwSignal::new(String::new());
    let ouvertes = LocalResource::new(move || {
        let id = Uuid::parse_str(&enfant.get()).ok();
        async move {
            match id {
                Some(id) => session::client().agenda_campagnes_ouvertes(id).await,
                None => Ok(Vec::new()),
            }
        }
    });
    view! {
        {move || match enfants.get() {
            Some(Ok(l)) if !l.is_empty() => {
                if enfant.get_untracked().is_empty() {
                    enfant.set(l[0].id.to_string());
                }
                let options: Vec<(String, String)> = l.iter()
                    .map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom)))
                    .collect();
                view! {
                    <h2>"Réunions et campagnes ouvertes"</h2>
                    <Selection id="camp-enfant" libelle="Pour" valeur=enfant options=options/>
                }.into_any()
            }
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/>
            }.into_any(),
            _ => ().into_any(),
        }}
        {move || match ouvertes.get() {
            None => ().into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ouvertes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="ui-aide">"Aucune campagne ouverte."</p> }.into_any(),
            Some(Ok(l)) => {
                let id = Uuid::parse_str(&enfant.get_untracked()).unwrap_or_default();
                l.into_iter().map(|c| view! {
                    <CreneauxCampagne campagne=c.id nom=c.nom eleve=id ecriture=ecriture/>
                }).collect_view().into_any()
            }
        }}
    }
}

/// Les créneaux d'une campagne, regroupés par hôte.
pub fn par_hote(l: Vec<CreneauCampagneVue>) -> Vec<(Uuid, String, Vec<CreneauCampagneVue>)> {
    let mut v: Vec<(Uuid, String, Vec<CreneauCampagneVue>)> = Vec::new();
    for c in l {
        match v.iter_mut().find(|g| g.0 == c.hote_user_id) {
            Some(g) => g.2.push(c),
            None => v.push((
                c.hote_user_id,
                c.hote_nom.clone().unwrap_or_default(),
                vec![c],
            )),
        }
    }
    v
}

#[component]
fn CreneauxCampagne(campagne: Uuid, nom: String, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let creneaux = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .agenda_campagne_creneaux(campagne, eleve)
                    .await
            } else {
                Ok(Vec::new())
            }
        }
    });
    view! {
        <section class="agd-rdv">
            <h3>{nom}</h3>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                on_click=Callback::new(move |_| ouvert.set(true))>"Voir les créneaux"</Bouton>
            {move || match creneaux.get() {
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| creneaux.refetch())/>
                }.into_any(),
                Some(Ok(l)) => par_hote(l).into_iter().map(|(hote, nom_hote, cr)| {
                    let pris = cr.iter().any(|c| c.deja_reserve_rdv_id.is_some());
                    let complet = !cr.iter().any(|c| c.libre);
                    view! {
                        <h4>{nom_hote}</h4>
                        {pris.then(|| view! { <Badge ton=TonEtat::Ok libelle="Rendez-vous pris"/> })}
                        <ul class="agd-rdv-creneaux">
                            {cr.into_iter().filter(|c| c.libre && !pris).map(|c| {
                                let cid = c.id;
                                view! {
                                    <li>
                                        {date_heure_paris(c.debut)}
                                        <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().agenda_campagne_reserver(cid, eleve).await?;
                                                    creneaux.refetch();
                                                    Ok("Rendez-vous réservé.".to_string())
                                                });
                                            })>"Réserver"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {(complet && !pris).then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().agenda_attente_inscrire(campagne, hote, eleve).await?;
                                        Ok("Inscrit en liste d'attente : une place libérée vous sera proposée.".to_string())
                                    });
                                })>"Liste d'attente"</Bouton>
                        })}
                    }
                }).collect_view().into_any(),
                None => ().into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campagne_bornee() {
        assert!(composer_campagne(" ", "10", "12").is_err());
        assert!(composer_campagne("Rentrée", "4", "12").is_err());
        assert!(composer_campagne("Rentrée", "10", "31").is_err());
        assert_eq!(
            composer_campagne("Rentrée", "15", "3").unwrap().duree_min,
            Some(15)
        );
    }

    #[test]
    fn generation_et_actions() {
        assert!(composer_generation("2027-01-12", "17:00", "17:00").is_err());
        assert!(composer_generation("2027-01-12", "17:00", "20:00").is_ok());
        assert_eq!(actions_campagne("ouverte").len(), 2);
        assert!(actions_campagne("close").is_empty());
    }

    #[test]
    fn creneaux_groupes_par_hote() {
        let c = |h: u128| CreneauCampagneVue {
            id: Uuid::nil(),
            hote_user_id: Uuid::from_u128(h),
            hote_nom: None,
            salle_libelle: None,
            modalite: "sur_place".into(),
            debut: chrono::Utc::now(),
            fin: chrono::Utc::now(),
            libre: true,
            deja_reserve_rdv_id: None,
        };
        let g = par_hote(vec![c(1), c(2), c(1)]);
        assert_eq!(g.iter().map(|g| g.2.len()).collect::<Vec<_>>(), [2, 1]);
    }
}

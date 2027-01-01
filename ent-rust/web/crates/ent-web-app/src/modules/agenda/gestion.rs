//! Agir sur un événement existant (socle 19, lot AG1) : le modifier ou le reporter (une occurrence, les suivantes ou
//! toute la série), le dupliquer, lire son historique, et le retrouver par une recherche. Les règles (qui peut, ce qui
//! est prévenu, les conflits de version) sont celles du serveur.

use chrono::NaiveDate;
use ent_types::agenda::{
    ElementAgenda, EvenementDetail, FaitJournal, ModifEvenement, NouvelEvenement, NouvelleSerie,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::salle_libre;
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

fn lire_jour(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Une série hebdomadaire sur le jour de la semaine du premier événement.
pub fn composer_serie(
    modele: NouvelEvenement,
    jusquau: &str,
    intervalle: &str,
) -> Result<NouvelleSerie, String> {
    use chrono::Datelike;
    let au = lire_jour(jusquau).ok_or("Indiquez jusqu'à quel jour répéter.")?;
    if au <= modele.jour {
        return Err("La répétition doit aller au-delà du premier jour.".into());
    }
    let jour_semaine = modele.jour.weekday().number_from_monday() as i16;
    Ok(NouvelleSerie {
        jours_semaine: vec![jour_semaine],
        intervalle_semaines: intervalle.parse().ok(),
        modele,
        au,
    })
}

/// Seuls les champs changés partent : le reste ne bouge pas, et rien n'est renvoyé si rien n'a changé.
pub fn composer_modification(
    d: &EvenementDetail,
    titre: &str,
    jour: &str,
    heure_debut: &str,
    heure_fin: &str,
    lieu: &str,
    portee: &str,
) -> Result<Option<ModifEvenement>, String> {
    let titre = titre.trim();
    if titre.is_empty() || titre.chars().count() > 200 {
        return Err("Le titre est obligatoire (200 caractères au plus).".into());
    }
    let jour = lire_jour(jour).ok_or("Jour invalide.")?;
    let heure = |t: &str| {
        let t = t.trim();
        if t.is_empty() {
            Ok(None)
        } else {
            chrono::NaiveTime::parse_from_str(t, "%H:%M")
                .map(Some)
                .map_err(|_| "Heure invalide.".to_string())
        }
    };
    let (debut, fin) = (heure(heure_debut)?, heure(heure_fin)?);
    if let (Some(a), Some(b)) = (debut, fin) {
        if d.jour == d.jour_fin && b <= a {
            return Err("L'heure de fin doit suivre l'heure de début.".into());
        }
    }
    let lieu = lieu.trim();
    let portee = (d.serie_id.is_some() && !portee.is_empty()).then(|| portee.to_string());
    let change_le_jour = jour != d.jour;
    if change_le_jour && portee.as_deref().is_some_and(|p| p != "occurrence") {
        return Err("Le jour ne se change que sur une seule date à la fois.".into());
    }
    let m = ModifEvenement {
        version: d.version,
        portee,
        titre: (titre != d.titre).then(|| titre.to_string()),
        jour: change_le_jour.then_some(jour),
        heure_debut: debut.filter(|h| Some(*h) != d.heure_debut),
        heure_fin: fin.filter(|h| Some(*h) != d.heure_fin),
        lieu_texte: (!lieu.is_empty() && Some(lieu) != d.lieu.as_deref()).then(|| lieu.to_string()),
        ..ModifEvenement::default()
    };
    let inchange = m.titre.is_none()
        && m.jour.is_none()
        && m.heure_debut.is_none()
        && m.heure_fin.is_none()
        && m.lieu_texte.is_none();
    Ok((!inchange).then_some(m))
}

#[component]
pub fn ModificationFormulaire(d: EvenementDetail, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let en_serie = d.serie_id.is_some();
    let heure =
        |h: Option<chrono::NaiveTime>| h.map(|h| h.format("%H:%M").to_string()).unwrap_or_default();
    let titre = RwSignal::new(d.titre.clone());
    let jour = RwSignal::new(d.jour.to_string());
    let debut = RwSignal::new(heure(d.heure_debut));
    let fin = RwSignal::new(heure(d.heure_fin));
    let lieu = RwSignal::new(d.lieu.clone().unwrap_or_default());
    let portee = RwSignal::new("occurrence".to_string());
    let erreur = RwSignal::new(None::<String>);
    let choix = salle_libre::ChoixSalle::nouveau();
    let detail = StoredValue::new(d);
    view! {
        <details class="agd-modification">
            <summary>"Modifier ou reporter"</summary>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let m = detail.with_value(|d| composer_modification(
                    d,
                    &titre.get_untracked(),
                    &jour.get_untracked(),
                    &debut.get_untracked(),
                    &fin.get_untracked(),
                    &choix.libelle().unwrap_or_else(|| lieu.get_untracked()),
                    &portee.get_untracked(),
                ));
                // La salle choisie se réserve pour la date affichée, après l'enregistrement.
                let reservation = choix.reservation(
                    salle_libre::creneau(&jour.get_untracked(), &debut.get_untracked(), &fin.get_untracked()),
                    &titre.get_untracked(),
                    "evenement",
                );
                match m {
                    Err(e) => erreur.set(Some(e)),
                    Ok(None) => erreur.set(Some("Rien n'a changé.".into())),
                    Ok(Some(m)) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().agenda_modifier_evenement(id, &m).await?;
                            match reservation {
                                Some(r) => Ok(salle_libre::reserver(r).await),
                                None => Ok("Événement modifié. Les invités d'un événement publié sont prévenus si la date, l'heure ou le lieu changent.".to_string()),
                            }
                        });
                    }
                }
            }>
                <ChampTexte id="agd-mod-titre" libelle="Titre" valeur=titre requis=true/>
                <ChampTexte id="agd-mod-jour" libelle="Jour" genre="date" valeur=jour requis=true/>
                <ChampTexte id="agd-mod-debut" libelle="Début (vide : journée entière)" genre="time" valeur=debut/>
                <ChampTexte id="agd-mod-fin" libelle="Fin" genre="time" valeur=fin/>
                <ChampTexte id="agd-mod-lieu" libelle="Lieu" valeur=lieu/>
                <salle_libre::SallesLibres
                    choix=choix
                    creneau=Callback::new(move |()| salle_libre::creneau(&jour.get_untracked(), &debut.get_untracked(), &fin.get_untracked()))
                    ecriture=ecriture
                    id="agd-mod-salle"
                />
                {en_serie.then(|| view! {
                    <Selection
                        id="agd-mod-portee"
                        libelle="Appliquer à"
                        valeur=portee
                        options=vec![
                            ("occurrence".to_string(), "Cette date seulement".to_string()),
                            ("suivantes".to_string(), "Cette date et les suivantes".to_string()),
                            ("toutes".to_string(), "Toute la série".to_string()),
                        ]
                    />
                })}
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                    "Enregistrer les changements"
                </Bouton>
            </form>
        </details>
    }
}

#[component]
pub fn Dupliquer(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    view! {
        <details class="agd-duplication">
            <summary>"Refaire à une autre date"</summary>
            <ChampTexte id="agd-dup-jour" libelle="Nouvelle date" genre="date" valeur=jour/>
            <Bouton
                variante=Variante::Secondaire
                en_cours=ecriture.en_cours
                desactive=Signal::derive(move || jour.with(|j| lire_jour(j).is_none()))
                on_click=Callback::new(move |_| {
                    let Some(j) = lire_jour(&jour.get_untracked()) else {
                        return;
                    };
                    ecriture.lancer(async move {
                        session::client().agenda_dupliquer(id, j).await?;
                        Ok("Brouillon créé, sans les invités : retrouvez-le à sa date.".to_string())
                    });
                })
            >
                "Créer la copie"
            </Bouton>
        </details>
    }
}

fn libelle_fait(f: &FaitJournal) -> &'static str {
    match f.action.as_str() {
        "creer" => "Créé",
        "modifier" => "Modifié",
        "publier" => "Publié",
        "annuler" => "Annulé",
        "dupliquer" => "Copié",
        _ => "Mis à jour",
    }
}

#[component]
pub fn Historique(id: Uuid) -> impl IntoView {
    let faits = RwSignal::new(None::<Result<Vec<FaitJournal>, String>>);
    let lire = move |_| {
        spawn_local(async move {
            let r = session::client().agenda_historique(id).await;
            let _ = faits.try_set(Some(r.map_err(message_echec)));
        });
    };
    view! {
        <p>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(lire)>
                "Voir l'historique"
            </Bouton>
        </p>
        {move || faits.get().map(|r| match r {
            Err(m) => view! { <Alerte niveau=Niveau::Info titre=m/> }.into_any(),
            Ok(l) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|f| view! {
                        <li class="jvs-ligne">
                            {format!("{} : {}", date_heure_paris(f.le), libelle_fait(&f))}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        })}
    }
}

/// Retrouver un événement d'il y a ou dans moins d'un an, par son titre ou son lieu.
#[component]
pub fn Rechercher(ouvrir: Callback<Uuid>) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let resultats = RwSignal::new(None::<Result<Vec<ElementAgenda>, String>>);
    let occupe = RwSignal::new(false);
    view! {
        <details class="agd-recherche">
            <summary>"Rechercher un événement"</summary>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let q = texte.get_untracked().trim().to_string();
                if q.chars().count() < 2 {
                    return;
                }
                occupe.set(true);
                spawn_local(async move {
                    let r = session::client().agenda_rechercher(&q).await;
                    let _ = occupe.try_set(false);
                    let _ = resultats.try_set(Some(r.map_err(message_echec)));
                });
            }>
                <ChampTexte id="agd-recherche" libelle="Titre ou lieu" valeur=texte/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=occupe>"Rechercher"</Bouton>
            </form>
            {move || occupe.get().then(|| view! { <Squelette lignes=2 libelle="Recherche…"/> })}
            {move || resultats.get().map(|r| match r {
                Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                Ok(l) if l.is_empty() => view! { <p class="texte-attenue">"Rien trouvé sur les douze mois passés et à venir."</p> }.into_any(),
                Ok(l) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            view! {
                                <li class="jvs-ligne">
                                    <span><strong>{date_longue(e.jour)}</strong>{format!(" · {}", e.titre)}</span>
                                    {id.map(|id| view! {
                                        <Bouton variante=Variante::Discret taille=Taille::Compacte
                                            libelle_accessible=format!("Ouvrir {}", e.titre)
                                            on_click=Callback::new(move |_| ouvrir.run(id))>
                                            "Ouvrir"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            })}
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveTime, Utc};

    fn detail(serie: bool) -> EvenementDetail {
        EvenementDetail {
            id: Uuid::nil(),
            type_code: "reunion".into(),
            titre: "Conseil".into(),
            description: None,
            debut: Utc::now(),
            fin: Utc::now(),
            jour: NaiveDate::from_ymd_opt(2027, 3, 4).unwrap(),
            jour_fin: NaiveDate::from_ymd_opt(2027, 3, 4).unwrap(),
            heure_debut: NaiveTime::from_hms_opt(17, 0, 0),
            heure_fin: NaiveTime::from_hms_opt(18, 0, 0),
            journee_entiere: false,
            lieu: Some("Salle 1".into()),
            confidentialite: "participants".into(),
            statut: "publie".into(),
            motif_annulation: None,
            serie_id: serie.then(Uuid::nil),
            occurrence_detachee: false,
            version: 3,
            organisateur_user_id: Uuid::nil(),
            organisateur_nom: None,
            je_suis_organisateur: true,
            ma_reponse: None,
            participants: None,
            nb_oui: 0,
            nb_non: 0,
            nb_peut_etre: 0,
            nb_en_attente: 0,
            coupon: None,
        }
    }

    #[test]
    fn seuls_les_changements_partent_avec_la_version_lue() {
        let d = detail(false);
        assert_eq!(
            composer_modification(&d, "Conseil", "2027-03-04", "17:00", "18:00", "Salle 1", ""),
            Ok(None)
        );
        let m = composer_modification(&d, "Conseil", "2027-03-11", "17:00", "19:00", "Salle 1", "")
            .unwrap()
            .unwrap();
        assert_eq!(m.version, 3);
        assert_eq!(m.jour, NaiveDate::from_ymd_opt(2027, 3, 11));
        assert_eq!(m.heure_debut, None);
        assert_eq!(m.heure_fin, NaiveTime::from_hms_opt(19, 0, 0));
        assert_eq!(m.lieu_texte, None);
        assert_eq!(m.portee, None);
    }

    #[test]
    fn le_jour_d_une_serie_ne_se_change_que_date_par_date() {
        let d = detail(true);
        let r = composer_modification(&d, "Conseil", "2027-03-11", "17:00", "18:00", "", "toutes");
        assert!(r.is_err());
        let m = composer_modification(&d, "Bureau", "2027-03-04", "17:00", "18:00", "", "toutes")
            .unwrap()
            .unwrap();
        assert_eq!(m.portee.as_deref(), Some("toutes"));
    }

    #[test]
    fn une_serie_reprend_le_jour_de_la_semaine() {
        let modele = NouvelEvenement {
            type_code: "reunion".into(),
            titre: "Point".into(),
            description: None,
            jour: NaiveDate::from_ymd_opt(2027, 3, 4).unwrap(), // un jeudi
            jour_fin: None,
            heure_debut: None,
            heure_fin: None,
            salle_id: None,
            lieu_texte: None,
            confidentialite: None,
            invites: vec![],
            coupon: None,
        };
        let s = composer_serie(modele.clone(), "2027-04-01", "2").unwrap();
        assert_eq!(s.jours_semaine, vec![4]);
        assert_eq!(s.intervalle_semaines, Some(2));
        assert!(composer_serie(modele, "2027-03-04", "1").is_err());
    }
}

//! **Menus de la cantine** (socle 40, lot R5).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Composer et publier la semaine, catalogue des plats et allergènes | `/web/repas/menus` | `repas.gerer` |
//! | Lire les menus publiés | `/web/menus-cantine` | familles, élèves |
//!
//! Le serveur juge le droit, les allergènes manquants (publication bloquée), le choix végétarien de la semaine
//! (avertissement) et fige une version publiée ; la modifier demande un motif codé.

use chrono::{Datelike, Duration, NaiveDate};
use ent_web_api::menus_cantine::{
    JourMenuCuisine, LignePlatMenu, PlatCantine, PublicationMenuCantine,
};
use ent_web_api::restauration::ActiviteRepasDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

const ALLERGENES: [(&str, &str); 14] = [
    ("gluten", "Gluten"),
    ("crustaces", "Crustacés"),
    ("oeufs", "Œufs"),
    ("poisson", "Poisson"),
    ("arachides", "Arachides"),
    ("soja", "Soja"),
    ("lait", "Lait"),
    ("fruits_a_coque", "Fruits à coque"),
    ("celeri", "Céleri"),
    ("moutarde", "Moutarde"),
    ("sesame", "Sésame"),
    ("sulfites", "Sulfites"),
    ("lupin", "Lupin"),
    ("mollusques", "Mollusques"),
];

fn libelle_allergene(code: &str) -> &str {
    ALLERGENES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

fn libelle_categorie(c: &str) -> &'static str {
    match c {
        "entree" => "Entrée",
        "plat" => "Plat",
        "accompagnement" => "Accompagnement",
        "laitage" => "Laitage",
        "dessert" => "Dessert",
        _ => "Autre",
    }
}

fn libelle_option(o: Option<&str>) -> &'static str {
    match o {
        Some("a") => "Choix A",
        Some("b") => "Choix B",
        Some("vegetarien") => "Végétarien",
        Some("defaut") => "Par défaut",
        _ => "Pour tous",
    }
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// Le lundi de la semaine d'un jour.
pub(crate) fn lundi_de(jour: NaiveDate) -> NaiveDate {
    jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()))
}

/// Les allergènes à envoyer : ceux cochés « présent » ou « traces », tous les autres absents.
fn declaration(presents: &[&str], traces: &[&str]) -> Vec<(String, String)> {
    ALLERGENES
        .iter()
        .map(|(c, _)| {
            let presence = if presents.contains(c) {
                "present"
            } else if traces.contains(c) {
                "traces"
            } else {
                "absent"
            };
            (c.to_string(), presence.to_string())
        })
        .collect()
}

fn resume_allergenes(plat: &PlatCantine) -> String {
    if !plat.manquants.is_empty() {
        return "Allergènes à renseigner : ce plat ne peut pas être publié.".to_string();
    }
    let liste = |p: &str| {
        plat.allergenes
            .iter()
            .filter(|(_, presence)| presence == p)
            .map(|(c, _)| libelle_allergene(c))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (presents, traces) = (liste("present"), liste("traces"));
    match (presents.is_empty(), traces.is_empty()) {
        (true, true) => "Aucun des 14 allergènes.".to_string(),
        (false, true) => format!("Contient : {presents}."),
        (true, false) => format!("Traces : {traces}."),
        (false, false) => format!("Contient : {presents}. Traces : {traces}."),
    }
}

// ───────────────────────────────────── Familles et élèves ─────────────────────────────────────

/// Page « Menus de la cantine » : `/web/menus-cantine`.
#[component]
pub fn PageMenusFamille() -> impl IntoView {
    // Le jour est posé après l'hydratation : aucune date dans le HTML rendu côté serveur.
    let lundi = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| lundi.set(Some(lundi_de(aujourdhui()))));
    let menus = LocalResource::new(move || {
        let l = lundi.get();
        async move {
            match l {
                Some(l) => session::client()
                    .menus_du_jour(l, l + Duration::days(6))
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Menus de la cantine"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Menus de la cantine".to_string()
            sous_titre="Le menu du midi publié par la cuisine, avec ses allergènes.".to_string()
        />
        <ChoixSemaine lundi=lundi/>
        {move || match menus.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement des menus…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| menus.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! {
                <EtatVide titre="Pas encore de menu" message="Aucun menu n'est publié pour cette semaine."/>
            }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|m| view! {
                        <li class="ui-liste__element">
                            <div class="ui-liste__principal">
                                <span class="ui-liste__titre">{date_longue(m.jour)}</span>
                                {[m.entree, m.plat, m.dessert].into_iter().filter(|t| !t.is_empty()).map(|t| view! {
                                    <span class="ui-liste__detail">{t}</span>
                                }).collect_view()}
                                {(!m.notes.is_empty()).then(|| view! { <span class="ui-liste__detail">{m.notes}</span> })}
                            </div>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub(crate) fn ChoixSemaine(lundi: RwSignal<Option<NaiveDate>>) -> impl IntoView {
    let decaler = move |jours: i64| lundi.update(|l| *l = l.map(|l| l + Duration::days(jours)));
    view! {
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decaler(-7))>"Semaine précédente"</Bouton>
            <span>{move || lundi.get().map(|l| format!("Semaine du {}", date_longue(l)))}</span>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decaler(7))>"Semaine suivante"</Bouton>
        </div>
    }
}

// ───────────────────────────────────── Cuisine ─────────────────────────────────────

/// Page « Menus : composer et publier » : `/web/repas/menus`.
#[component]
pub fn PageMenusCuisine() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Menus de la cantine"/>
        <EnTetePage
            surtitre="Restauration".to_string()
            titre="Menus et plats".to_string()
            sous_titre="Composez la semaine, puis publiez : le menu du midi arrive sur les applications des familles.".to_string()
        />
        {move || if moteur.get().peut_gerer_repas() {
            view! { <Cuisine/> }.into_any()
        } else {
            view! {
                <EtatVide titre="Écran réservé" message="Les menus sont tenus par la gestion de la restauration."/>
            }.into_any()
        }}
    }
}

#[component]
fn Cuisine() -> impl IntoView {
    let plats = LocalResource::new(|| async { session::client().plats_cantine().await });
    let services = LocalResource::new(|| async { session::client().activites_repas().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| plats.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match (services.get(), plats.get()) {
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| services.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plats.refetch())/> }.into_any(),
            (Some(Ok(s)), Some(Ok(p))) => view! {
                <Semaine services=s plats=p.clone()/>
                <Catalogue plats=p ecriture=ecriture/>
            }.into_any(),
            _ => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
        }}
    }
}

#[component]
fn Semaine(services: Vec<ActiviteRepasDto>, plats: Vec<PlatCantine>) -> impl IntoView {
    let services: Vec<ActiviteRepasDto> = services.into_iter().filter(|s| s.actif).collect();
    let premier = services
        .iter()
        .find(|s| s.kind == "midi")
        .or(services.first())
        .map(|s| s.id.to_string())
        .unwrap_or_default();
    let service = RwSignal::new(premier);
    let lundi = RwSignal::new(None::<NaiveDate>);
    // La semaine suivante : on compose d'avance.
    Effect::new(move |_| lundi.set(Some(lundi_de(aujourdhui()) + Duration::days(7))));
    let menus = LocalResource::new(move || {
        let (s, l) = (service.get(), lundi.get());
        async move {
            match (Uuid::parse_str(&s), l) {
                (Ok(s), Some(l)) => session::client()
                    .menus_cuisine(s, l)
                    .await
                    .map(|m| Some((s, l, m))),
                _ => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| menus.refetch()));
    if services.is_empty() {
        return view! {
            <Alerte niveau=Niveau::Info titre="Créez d'abord un service de repas dans les réglages de la restauration.".to_string()/>
        }
        .into_any();
    }
    let choix = services
        .iter()
        .map(|s| (s.id.to_string(), s.libelle.clone()))
        .collect::<Vec<_>>();
    view! {
        <h2 class="vs-section-titre">"La semaine"</h2>
        <Selection id="menu-service" libelle="Service" valeur=service options=choix/>
        <ChoixSemaine lundi=lundi/>
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            let (s, l) = (service.get_untracked(), lundi.get_untracked());
            ecriture.lancer(async move {
                let (Ok(s), Some(l)) = (Uuid::parse_str(&s), l) else {
                    return Ok(String::new());
                };
                let r = session::client().repas_dupliquer_menus(s, l - Duration::days(7), l).await?;
                Ok(format!("{} jour(s) recopié(s) en brouillon, {} laissé(s) en l'état.", r.copies, r.ignores))
            })
        })>"Recopier la semaine précédente"</Bouton>
        {move || match menus.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=5 libelle="Chargement de la semaine…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| menus.refetch())/> }.into_any(),
            Some(Ok(Some((service, l, jours)))) => (0..5).map(|i| {
                let jour = l + Duration::days(i);
                let menu = jours.iter().find(|j| j.jour == jour).cloned();
                view! { <Jour service=service jour=jour menu=menu plats=plats.clone() ecriture=ecriture/> }
            }).collect_view().into_any(),
        }}
    }
    .into_any()
}

fn lignes_en_clair(lignes: &[LignePlatMenu], plats: &[PlatCantine]) -> Vec<String> {
    lignes
        .iter()
        .map(|l| {
            let nom = plats
                .iter()
                .find(|p| p.id == l.plat_id)
                .map_or("Plat retiré", |p| p.libelle.as_str());
            match l.option.as_deref() {
                Some(o) => format!("{nom} ({})", libelle_option(Some(o))),
                None => nom.to_string(),
            }
        })
        .collect()
}

#[component]
fn Jour(
    service: Uuid,
    jour: NaiveDate,
    menu: Option<JourMenuCuisine>,
    plats: Vec<PlatCantine>,
    ecriture: Ecriture,
) -> impl IntoView {
    let publiees = menu
        .as_ref()
        .map(|m| m.publiees.clone())
        .unwrap_or_default();
    let version = menu.as_ref().and_then(|m| m.version_publiee);
    let brouillon = menu.as_ref().and_then(|m| m.brouillon.clone());
    let a_publier = brouillon.is_some();
    // La saisie part du brouillon, sinon de ce qui est publié.
    let lignes = RwSignal::new(brouillon.clone().unwrap_or_else(|| publiees.clone()));
    let plat = RwSignal::new(String::new());
    let option = RwSignal::new(String::new());
    let motif = RwSignal::new("rupture".to_string());
    let menu_id = menu.as_ref().map(|m| m.menu_id);
    let mut choix_plats = vec![(String::new(), "Choisir un plat".to_string())];
    choix_plats.extend(plats.iter().filter(|p| p.actif).map(|p| {
        (
            p.id.to_string(),
            format!("{} : {}", libelle_categorie(&p.categorie), p.libelle),
        )
    }));
    let choix_options = options(&[
        ("", "Pour tous"),
        ("a", "Choix A"),
        ("b", "Choix B"),
        ("vegetarien", "Végétarien"),
    ]);
    let motifs = options(&[
        ("rupture", "Produit en rupture"),
        ("livraison", "Problème de livraison"),
        ("erreur", "Correction d'une erreur"),
        ("autre", "Autre raison"),
    ]);
    let noms = plats.clone();
    let etat = match (version, a_publier) {
        (Some(_), false) => ("Publié", TonEtat::Ok),
        (Some(_), true) => ("Publié, modification à publier", TonEtat::Avertissement),
        (None, true) => ("Brouillon", TonEtat::Avertissement),
        (None, false) => ("À composer", TonEtat::Neutre),
    };
    let ajouter = move |(): ()| {
        let Ok(plat_id) = Uuid::parse_str(&plat.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez un plat.".to_string()));
            return;
        };
        let option = Some(option.get_untracked()).filter(|o| !o.is_empty());
        lignes.update(|l| l.push(LignePlatMenu { option, plat_id }));
        plat.set(String::new());
    };
    let enregistrer = move |(): ()| {
        let l = lignes.get_untracked();
        ecriture.lancer(async move {
            session::client().menu_brouillon(service, jour, &l).await?;
            Ok("Brouillon enregistré.".to_string())
        });
    };
    // « Publier » enregistre d'abord ce qui est à l'écran : on publie toujours ce qu'on voit.
    let publier = move |(): ()| {
        let l = lignes.get_untracked();
        let m = version.map(|_| motif.get_untracked());
        ecriture.lancer(async move {
            let id = if l.is_empty() {
                menu_id.unwrap_or_default()
            } else {
                session::client().menu_brouillon(service, jour, &l).await?
            };
            let resultat = session::client().menu_publier(id, m.as_deref()).await?;
            Ok(message_publication(&resultat))
        });
    };
    view! {
        <details>
            <summary>
                <strong>{date_longue(jour)}</strong> " " <Badge libelle=etat.0 ton=etat.1/>
            </summary>
            {move || {
                let l = lignes.get();
                if l.is_empty() {
                    return view! { <p class="texte-attenue">"Aucun plat."</p> }.into_any();
                }
                let textes = lignes_en_clair(&l, &noms);
                view! {
                    <ul class="ui-liste">
                        {textes.into_iter().enumerate().map(|(i, t)| view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal">{t}</span>
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    lignes.update(|l| { if i < l.len() { l.remove(i); } });
                                })>"Enlever"</Bouton>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            <Selection id=format!("menu-plat-{jour}") libelle="Ajouter un plat" valeur=plat options=choix_plats/>
            <Selection id=format!("menu-option-{jour}") libelle="Pour" valeur=option options=choix_options/>
            {version.map(|_| view! {
                <Selection id=format!("menu-motif-{jour}") libelle="Motif de la modification" valeur=motif options=motifs/>
            })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer le brouillon"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(publier)>"Publier"</Bouton>
            </div>
        </details>
    }
}

fn message_publication(r: &PublicationMenuCantine) -> String {
    match r {
        PublicationMenuCantine::Publie { avertissements, .. } if avertissements.is_empty() => {
            "Menu publié.".to_string()
        }
        PublicationMenuCantine::Publie { .. } => {
            "Menu publié. Attention : aucun choix végétarien cette semaine.".to_string()
        }
        PublicationMenuCantine::Bloque { vide: true, .. } => {
            "Non publié : le menu est vide.".to_string()
        }
        PublicationMenuCantine::Bloque { plats, .. } => format!(
            "Non publié : allergènes à renseigner pour {}.",
            plats
                .iter()
                .map(|(nom, _)| nom.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

#[component]
fn Catalogue(plats: Vec<PlatCantine>, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let categorie = RwSignal::new("plat".to_string());
    let vegetarien = RwSignal::new(false);
    let categories = options(&[
        ("entree", "Entrée"),
        ("plat", "Plat"),
        ("accompagnement", "Accompagnement"),
        ("laitage", "Laitage"),
        ("dessert", "Dessert"),
        ("autre", "Autre"),
    ]);
    let creer = move |(): ()| {
        let (l, c, v) = (
            libelle.get_untracked(),
            categorie.get_untracked(),
            vegetarien.get_untracked(),
        );
        if l.trim().is_empty() {
            ecriture.erreur.set(Some("Nommez le plat.".to_string()));
            return;
        }
        ecriture.lancer(async move {
            session::client().plat_cantine_creer(&l, &c, v).await?;
            Ok("Plat ajouté. Renseignez ses allergènes.".to_string())
        });
    };
    view! {
        <h2 class="vs-section-titre">"Catalogue des plats"</h2>
        <details>
            <summary>"Nouveau plat"</summary>
            <ChampTexte id="plat-libelle" libelle="Nom du plat" valeur=libelle/>
            <Selection id="plat-categorie" libelle="Catégorie" valeur=categorie options=categories/>
            <Case id="plat-vegetarien" libelle="Végétarien" coche=vegetarien/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Ajouter au catalogue"</Bouton>
            </div>
        </details>
        {plats.is_empty().then(|| view! { <p class="texte-attenue">"Aucun plat pour l'instant."</p> })}
        {plats.into_iter().map(|p| view! { <Plat plat=p ecriture=ecriture/> }).collect_view()}
    }
}

#[component]
fn Plat(plat: PlatCantine, ecriture: Ecriture) -> impl IntoView {
    let id = plat.id;
    let actif = plat.actif;
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>, RwSignal<bool>)> = ALLERGENES
        .iter()
        .map(|(code, nom)| {
            let presence = plat
                .allergenes
                .iter()
                .find(|(c, _)| c == code)
                .map(|(_, p)| p.as_str());
            (
                *code,
                *nom,
                RwSignal::new(presence == Some("present")),
                RwSignal::new(presence == Some("traces")),
            )
        })
        .collect();
    let lues = cases.clone();
    let enregistrer = move |(): ()| {
        let presents: Vec<&str> = lues
            .iter()
            .filter(|c| c.2.get_untracked())
            .map(|c| c.0)
            .collect();
        let traces: Vec<&str> = lues
            .iter()
            .filter(|c| c.3.get_untracked())
            .map(|c| c.0)
            .collect();
        let d = declaration(&presents, &traces);
        ecriture.lancer(async move {
            session::client().plat_cantine_allergenes(id, d).await?;
            Ok("Allergènes enregistrés.".to_string())
        });
    };
    let resume = resume_allergenes(&plat);
    let copie = plat.clone();
    let basculer = move |(): ()| {
        let p = copie.clone();
        ecriture.lancer(async move {
            session::client().plat_cantine_modifier(&p, !actif).await?;
            Ok(if actif {
                "Plat retiré du catalogue."
            } else {
                "Plat remis au catalogue."
            }
            .to_string())
        });
    };
    view! {
        <details>
            <summary>
                <strong>{plat.libelle.clone()}</strong> " " {libelle_categorie(&plat.categorie)} " "
                {(!plat.manquants.is_empty()).then(|| view! { <Badge libelle="Allergènes à renseigner" ton=TonEtat::Avertissement/> })}
                {(!actif).then(|| view! { <Badge libelle="Retiré" ton=TonEtat::Neutre/> })}
            </summary>
            <p>{resume}</p>
            <p class="texte-attenue">"Cochez ce que le plat contient ou peut contenir : tout ce qui n'est pas coché est déclaré absent."</p>
            {cases.into_iter().map(|(code, nom, present, traces)| view! {
                <div class="fgc-actions">
                    <Case id=format!("all-{id}-{code}") libelle=format!("{nom} : présent") coche=present/>
                    <Case id=format!("tra-{id}-{code}") libelle=format!("{nom} : traces") coche=traces/>
                </div>
            }).collect_view()}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les allergènes"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(basculer)>{if actif { "Retirer du catalogue" } else { "Remettre au catalogue" }}</Bouton>
            </div>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_semaine_commence_le_lundi() {
        let dimanche = NaiveDate::from_ymd_opt(2026, 9, 6).unwrap();
        assert_eq!(
            lundi_de(dimanche),
            NaiveDate::from_ymd_opt(2026, 8, 31).unwrap()
        );
    }

    #[test]
    fn une_declaration_couvre_les_quatorze_allergenes() {
        let d = declaration(&["lait"], &["soja", "lait"]);
        assert_eq!(d.len(), 14);
        assert!(d.contains(&("lait".into(), "present".into())));
        assert!(d.contains(&("soja".into(), "traces".into())));
        assert!(d.contains(&("gluten".into(), "absent".into())));
    }

    #[test]
    fn un_menu_bloque_nomme_les_plats() {
        let r = PublicationMenuCantine::Bloque {
            vide: false,
            plats: vec![("Flan".into(), vec!["lait".into()])],
        };
        assert_eq!(
            message_publication(&r),
            "Non publié : allergènes à renseigner pour Flan."
        );
    }
}

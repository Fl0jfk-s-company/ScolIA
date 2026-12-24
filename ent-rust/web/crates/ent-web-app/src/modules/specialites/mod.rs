//! Découverte des spécialités : `/web/specialites`. L'élève ou son responsable choisit ses créneaux puis valide ;
//! la direction prépare la campagne et suit ceux qui n'ont pas fini. Le serveur juge chaque choix.

use ent_types::specialites::*;
use ent_types::transversaux::{ClasseTrvDto, PersonneTrvDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageSpecialites() -> impl IntoView {
    let ecran = LocalResource::new(|| async { session::client().specialites().await });
    let recharger = Callback::new(move |_| ecran.refetch());
    view! {
        <Title text="Découverte des spécialités"/>
        <EnTetePage
            surtitre="Orientation".to_string()
            titre="Découverte des spécialités".to_string()
            sous_titre="Choisir ses créneaux de présentation, puis valider.".to_string()
        />
        {move || match ecran.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(e)) => view! { <Corps ecran=e recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(ecran: EcranSpeDto, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharger.run(())));
    let admin = ecran.administre;
    let classes = StoredValue::new(ecran.classes);
    let personnels = StoredValue::new(ecran.personnels);
    let vide = ecran.campagnes.is_empty();
    view! {
        <RetourEcriture ecriture=ecriture/>
        {vide.then(|| view! { <EtatVide titre="Aucune campagne" message="Aucun choix n'est proposé pour le moment."/> })}
        {ecran.campagnes.into_iter().map(|c| view! {
            <Campagne c=c admin=admin classes=classes personnels=personnels ecriture=ecriture/>
        }).collect_view()}
        {admin.then(|| view! {
            <section class="ra-section" aria-labelledby="spe-nouvelle">
                <h2 id="spe-nouvelle" class="vs-section-titre">"Nouvelle campagne"</h2>
                <Reglages c=None classes=classes ecriture=ecriture/>
            </section>
        })}
    }
}

#[component]
fn Reglages(
    c: Option<CampagneSpeDto>,
    classes: StoredValue<Vec<ClasseTrvDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.as_ref().map(|c| c.id);
    let cle = id
        .map(|i| i.simple().to_string())
        .unwrap_or_else(|| "nouvelle".into());
    let titre = RwSignal::new(c.as_ref().map(|c| c.titre.clone()).unwrap_or_default());
    let description = RwSignal::new(
        c.as_ref()
            .map(|c| c.description.clone())
            .unwrap_or_default(),
    );
    let min = RwSignal::new(c.as_ref().map(|c| c.min_choix).unwrap_or(4).to_string());
    let max = RwSignal::new(c.as_ref().map(|c| c.max_choix).unwrap_or(4).to_string());
    let limite = RwSignal::new(
        c.as_ref()
            .and_then(|c| c.limite)
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let etat = RwSignal::new(
        c.as_ref()
            .map(|c| c.etat.clone())
            .unwrap_or_else(|| "brouillon".into()),
    );
    let cochees: Vec<(ClasseTrvDto, RwSignal<bool>)> = classes.with_value(|l| {
        l.iter()
            .map(|x| {
                let deja = c
                    .as_ref()
                    .is_some_and(|c| c.classes.iter().any(|y| y.classe_id == x.classe_id));
                (x.clone(), RwSignal::new(deja))
            })
            .collect()
    });
    let choisies = StoredValue::new(
        cochees
            .iter()
            .map(|(c, s)| (c.classe_id, *s))
            .collect::<Vec<_>>(),
    );
    let enregistrer = Callback::new(move |_| {
        let body = CampagneSpeBody {
            titre: titre.get_untracked(),
            description: description.get_untracked(),
            min_choix: min.get_untracked().trim().parse().unwrap_or(0),
            max_choix: max.get_untracked().trim().parse().unwrap_or(0),
            limite: limite.get_untracked().parse().ok(),
            etat: etat.get_untracked(),
            classes: choisies.with_value(|l| {
                l.iter()
                    .filter(|x| x.1.get_untracked())
                    .map(|x| x.0)
                    .collect()
            }),
        };
        ecriture.lancer(async move {
            session::client().spe_campagne(id, &body).await?;
            Ok("Campagne enregistrée.".to_string())
        });
    });
    let etats = vec![
        (
            "brouillon".to_string(),
            "Préparation (invisible des familles)".to_string(),
        ),
        ("ouverte".to_string(), "Ouverte aux choix".to_string()),
        ("close".to_string(), "Close".to_string()),
    ];
    view! {
        <div class="eva-formulaire">
            <ChampTexte id=format!("spe-t-{cle}") libelle="Titre" valeur=titre/>
            <ZoneTexte id=format!("spe-d-{cle}") libelle="Présentation" valeur=description/>
            <ChampTexte id=format!("spe-mi-{cle}") libelle="Choix au minimum" valeur=min genre="number"/>
            <ChampTexte id=format!("spe-ma-{cle}") libelle="Choix au maximum" valeur=max genre="number"/>
            <ChampTexte id=format!("spe-l-{cle}") libelle="Dernier jour pour choisir" valeur=limite genre="date"/>
            <Selection id=format!("spe-e-{cle}") libelle="État" valeur=etat options=etats/>
        </div>
        <fieldset>
            <legend>"Classes concernées"</legend>
            {cochees.into_iter().map(|(c, s)| view! { <Case id=format!("spe-c-{cle}-{}", c.classe_id.simple()) libelle=c.code coche=s/> }).collect_view()}
        </fieldset>
        <p class="eva-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer la campagne"</Bouton>
        </p>
    }
}

#[component]
fn NouveauxCreneaux(
    campagne: Uuid,
    personnels: StoredValue<Vec<PersonneTrvDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let p = campagne.simple().to_string();
    let spe = RwSignal::new(String::new());
    let qui = RwSignal::new(String::new());
    let salle = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new("9:00".to_string());
    let fin = RwSignal::new("12:00".to_string());
    let duree = RwSignal::new("60".to_string());
    let places = RwSignal::new("8".to_string());
    let mut choix = vec![(String::new(), "Sans animateur désigné".to_string())];
    choix.extend(personnels.with_value(|l| {
        l.iter()
            .map(|x| (x.user_id.to_string(), x.nom.clone()))
            .collect::<Vec<_>>()
    }));
    let ajouter = Callback::new(move |_| {
        let Ok(date) = jour.get_untracked().parse() else {
            ecriture.lancer(async move {
                Err(ent_web_api::ApiError::Invalide("Indiquez le jour.".into()))
            });
            return;
        };
        let body = CreneauxSpeBody {
            specialite: spe.get_untracked(),
            animateur_id: qui.get_untracked().parse().ok(),
            animateur: String::new(),
            salle: salle.get_untracked(),
            jour: date,
            debut: debut.get_untracked(),
            fin: fin.get_untracked(),
            duree_min: duree.get_untracked().trim().parse().ok(),
            places: places.get_untracked().trim().parse().unwrap_or(0),
        };
        ecriture.lancer(async move {
            session::client().spe_creneaux(campagne, &body).await?;
            Ok("Créneaux ajoutés.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Ajouter des créneaux"</summary>
            <div class="eva-formulaire">
                <ChampTexte id=format!("spe-ns-{p}") libelle="Spécialité" valeur=spe/>
                <Selection id=format!("spe-nq-{p}") libelle="Animateur" valeur=qui options=choix/>
                <ChampTexte id=format!("spe-nl-{p}") libelle="Salle" valeur=salle/>
                <ChampTexte id=format!("spe-nj-{p}") libelle="Jour" valeur=jour genre="date"/>
                <ChampTexte id=format!("spe-nd-{p}") libelle="De" valeur=debut/>
                <ChampTexte id=format!("spe-nf-{p}") libelle="À" valeur=fin/>
                <ChampTexte id=format!("spe-nm-{p}") libelle="Durée d'un créneau en minutes" valeur=duree genre="number" aide="Vide : un seul créneau sur toute la plage."/>
                <ChampTexte id=format!("spe-np-{p}") libelle="Places par créneau" valeur=places genre="number"/>
            </div>
            <p class="eva-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter"</Bouton>
            </p>
        </details>
    }
}

fn horaire(c: &CreneauSpeDto) -> String {
    let lieu = [c.salle.as_str(), c.animateur.as_str()]
        .iter()
        .filter(|x| !x.is_empty())
        .map(|x| format!(" · {x}"))
        .collect::<String>();
    format!(
        "{} le {} de {} à {}{lieu}",
        c.specialite,
        c.jour.format("%d/%m"),
        c.debut,
        c.fin
    )
}

#[component]
fn Campagne(
    c: CampagneSpeDto,
    admin: bool,
    classes: StoredValue<Vec<ClasseTrvDto>>,
    personnels: StoredValue<Vec<PersonneTrvDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.id;
    let titre_id = format!("spe-{}", id.simple());
    let (badge, ton) = if c.ouverte {
        ("Ouverte", TonEtat::Ok)
    } else if c.etat == "brouillon" {
        ("En préparation", TonEtat::Info)
    } else {
        ("Close", TonEtat::Neutre)
    };
    let regle = format!(
        "De {} à {} choix, jamais deux fois la même spécialité.{}",
        c.min_choix,
        c.max_choix,
        c.limite
            .map(|d| format!(" À faire avant le {} inclus.", d.format("%d/%m/%Y")))
            .unwrap_or_default()
    );
    let reglages = c.clone();
    let creneaux = StoredValue::new(c.creneaux.clone());
    let non_valides = c.eleves.iter().filter(|e| !e.valide).count();
    let suivi = admin.then(|| {
        format!(
            "{} élève(s) sur {} n'ont pas validé.",
            non_valides,
            c.eleves.len()
        )
    });
    let ouverte = c.ouverte;
    view! {
        <section class="ra-section" aria-labelledby=titre_id.clone()>
            <h2 id=titre_id.clone() class="vs-section-titre">{c.titre.clone()}</h2>
            <p><Badge libelle=badge.to_string() ton=ton/></p>
            <p>{c.description.clone()}</p>
            <p class="texte-attenue">{regle}</p>
            {suivi.map(|s| view! { <p>{s}</p> })}
            {(c.masques > 0).then(|| view! { <p class="texte-attenue">{format!("{} élève(s) non affiché(s).", c.masques)}</p> })}
            {c.eleves.into_iter().map(|e| view! {
                <Eleve e=e campagne=id creneaux=creneaux modifiable=ouverte || admin ecriture=ecriture/>
            }).collect_view()}
            <ul class="jvs-liste">
                {c.creneaux.into_iter().filter(|x| admin || !x.inscrits.is_empty()).map(|x| {
                    let sid = x.id;
                    let occupe = x.pris > 0;
                    let supprimer = Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().spe_supprimer_creneau(sid, occupe).await?;
                            Ok("Créneau supprimé.".to_string())
                        });
                    });
                    view! {
                        <li class="jvs-ligne">
                            <span>{horaire(&x)}</span>
                            <Badge libelle=format!("{} / {}", x.pris, x.places) ton=TonEtat::Neutre/>
                            {(!x.inscrits.is_empty()).then(|| view! { <p>{x.inscrits.join(", ")}</p> })}
                            {admin.then(|| view! {
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=supprimer
                                    libelle_accessible=format!("Supprimer {}", horaire(&x))>
                                    {if occupe { "Supprimer (désinscrit les élèves)" } else { "Supprimer" }}
                                </Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {admin.then(|| view! {
                <NouveauxCreneaux campagne=id personnels=personnels ecriture=ecriture/>
                <details>
                    <summary>"Réglages de la campagne"</summary>
                    <Reglages c=Some(reglages) classes=classes ecriture=ecriture/>
                </details>
            })}
        </section>
    }
}

#[component]
fn Eleve(
    e: EleveSpeDto,
    campagne: Uuid,
    creneaux: StoredValue<Vec<CreneauSpeDto>>,
    modifiable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let eleve_id = e.eleve_id;
    let valide = e.valide;
    let choix = RwSignal::new(String::new());
    let pris: Vec<CreneauSpeDto> = creneaux.with_value(|l| {
        l.iter()
            .filter(|c| e.choisis.contains(&c.id))
            .cloned()
            .collect()
    });
    let mut options = vec![(String::new(), "Choisir un créneau".to_string())];
    options.extend(creneaux.with_value(|l| {
        l.iter()
            .filter(|c| !e.choisis.contains(&c.id))
            .map(|c| {
                let reste = i64::from(c.places) - c.pris;
                let places = if reste <= 0 {
                    "complet".to_string()
                } else {
                    format!("{reste} place(s)")
                };
                (c.id.to_string(), format!("{} ({places})", horaire(c)))
            })
            .collect::<Vec<_>>()
    }));
    let ajouter = Callback::new(move |_| {
        let Ok(creneau_id) = choix.get_untracked().parse() else {
            ecriture.lancer(async move {
                Err(ent_web_api::ApiError::Invalide(
                    "Choisissez un créneau.".into(),
                ))
            });
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .spe_choisir(&ChoixSpeBody {
                    eleve_id,
                    creneau_id,
                })
                .await?;
            Ok("Choix enregistré.".to_string())
        });
    });
    let basculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .spe_valider(
                    campagne,
                    &ValidationSpeBody {
                        eleve_id,
                        valider: !valide,
                    },
                )
                .await?;
            Ok(if valide {
                "Choix rouverts."
            } else {
                "Choix validés."
            }
            .to_string())
        });
    });
    let tete = format!("{} ({})", e.nom, e.classe);
    view! {
        <details class="per-carte">
            <summary>
                {tete.clone()} " "
                <Badge libelle=(if valide { "Validé" } else { "À valider" }).to_string() ton=if valide { TonEtat::Ok } else { TonEtat::Avertissement }/>
                {format!(" {} choix", pris.len())}
            </summary>
            <ul class="jvs-liste">
                {pris.into_iter().map(|c| {
                    let creneau_id = c.id;
                    let retirer = Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().spe_retirer(&ChoixSpeBody { eleve_id, creneau_id }).await?;
                            Ok("Choix retiré.".to_string())
                        });
                    });
                    view! {
                        <li class="jvs-ligne">
                            <span>{horaire(&c)}</span>
                            {(modifiable && !valide).then(|| view! {
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=retirer
                                    libelle_accessible=format!("Retirer {}", horaire(&c))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {(modifiable && !valide).then(|| view! {
                <div class="eva-formulaire">
                    <Selection id=format!("spe-ch-{}-{}", campagne.simple(), eleve_id.simple()) libelle="Ajouter" valeur=choix options=options/>
                </div>
                <p class="eva-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter ce créneau"</Bouton>
                </p>
            })}
            {modifiable.then(|| view! {
                <p class="eva-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=basculer>
                        {if valide { "Rouvrir les choix" } else { "Valider les choix" }}
                    </Bouton>
                </p>
            })}
        </details>
    }
}

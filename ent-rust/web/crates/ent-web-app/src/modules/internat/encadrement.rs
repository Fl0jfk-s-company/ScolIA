//! **Encadrement de nuit** (socle 41, lot I6) : page `/web/internat/encadrement`. Trous du planning, astreinte,
//! planning de la nuit, prise et fin de service, besoins par bâtiment. Le serveur décide des droits (`internat.lire`
//! pour lire, `internat.gerer` pour tenir le planning, la personne planifiée seule pour sa prise de service).

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::internat_pilotage::{
    AstreinteDeclarationDto, BesoinEncadrementSaisieDto, HonorabiliteSaisieDto, ServiceNuitDto,
    ServiceNuitSaisieDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_commun::nuit_en_cours;
use super::modele_pilotage::{date_fr, date_saisie, FONCTIONS_NUIT, JOURS};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Bâtiments et personnels nommés (les routes d'encadrement ne rendent que des identifiants).
#[derive(Clone, Default)]
struct Noms {
    batiments: Vec<(Uuid, String)>,
    personnels: Vec<(Uuid, String)>,
}

impl Noms {
    fn de(l: &[(Uuid, String)], id: Uuid) -> String {
        l.iter()
            .find(|(i, _)| *i == id)
            .map_or_else(|| "Inconnu".to_string(), |(_, n)| n.clone())
    }

    fn options(l: &[(Uuid, String)]) -> Vec<(String, String)> {
        std::iter::once((String::new(), "Choisir…".to_string()))
            .chain(l.iter().map(|(i, n)| (i.to_string(), n.clone())))
            .collect()
    }
}

#[component]
pub fn PageEncadrementInternat() -> impl IntoView {
    let noms = LocalResource::new(|| async {
        let batiments = session::client()
            .structure_batiments(None)
            .await
            .map(|l| l.into_iter().map(|b| (b.id, b.libelle)).collect::<Vec<_>>())?;
        // Sans droit d'annuaire, l'écran reste lisible : les personnes sont alors affichées « Inconnu ».
        let personnels = session::client()
            .annuaire_personnel("", "actif")
            .await
            .map(|l| {
                l.into_iter()
                    .filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche)))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok::<_, ent_web_api::ApiError>(Noms {
            batiments,
            personnels,
        })
    });
    view! {
        <Title text="Internat : encadrement de nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Encadrement de nuit".to_string()
            sous_titre="Qui est de service, qui est d'astreinte, et les bâtiments sans assez de personnel.".to_string()
        />
        {move || match noms.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| noms.refetch())/> }.into_any(),
            Some(Ok(n)) => view! { <Corps noms=n/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(noms: Noms) -> impl IntoView {
    let nuit_texte = RwSignal::new(nuit_en_cours(chrono::Local::now().naive_local()).to_string());
    let noms = StoredValue::new(noms);
    let moteur = use_droits_moteur();
    view! {
        <ChampTexte id="enc-nuit" libelle="Nuit (date du soir)" valeur=nuit_texte genre="date"/>
        {move || match date_saisie(&nuit_texte.get()) {
            None => view! { <p class="texte-attenue">"Indiquez une date."</p> }.into_any(),
            Some(n) => view! { <Nuit nuit=n noms=noms/> }.into_any(),
        }}
        <AlertesAstreinte noms=noms/>
        <Astreinte noms=noms/>
        {move || moteur.get().a("internat.gerer").then(|| view! { <Besoins noms=noms/> })}
        {move || moteur.get().a("personnels.confidentiel.gerer").then(|| view! { <Honorabilite noms=noms/> })}
    }
}

#[component]
fn Nuit(nuit: NaiveDate, noms: StoredValue<Noms>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let etat = session::client().internat_etat_encadrement(nuit).await?;
            let planning = session::client().internat_planning_nuit(nuit).await?;
            Ok::<_, ent_web_api::ApiError>((etat, planning))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    view! {
        <section class="classe-section" aria-labelledby="enc-planning">
            <h2 id="enc-planning">{format!("Nuit du {}", date_fr(nuit))}</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du planning…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((etat, planning))) => {
                    let n = noms.get_value();
                    view! {
                        {(!etat.astreinte_complete).then(|| view! {
                            <Alerte niveau=Niveau::Avertissement titre="Astreinte incomplète">"Il faut au moins deux niveaux d'astreinte pour cette nuit."</Alerte>
                        })}
                        {etat.trous.iter().map(|t| {
                            let titre = if t.planifies == 0 {
                                format!("Bâtiment sans surveillant : {}", Noms::de(&n.batiments, t.batiment_id))
                            } else {
                                format!("{} : {} planifié(s) pour {} attendu(s)", Noms::de(&n.batiments, t.batiment_id), t.planifies, t.besoin)
                            };
                            view! { <Alerte niveau=Niveau::Erreur titre=titre/> }
                        }).collect_view()}
                        {planning.is_empty().then(|| view! { <p class="texte-attenue">"Personne n'est planifié."</p> })}
                        <ul class="ui-liste">
                            {planning.into_iter().map(|s| view! { <Service s=s noms=noms ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || moteur.get().a("internat.gerer").then(|| view! { <Planifier nuit=nuit noms=noms ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn Service(s: ServiceNuitDto, noms: StoredValue<Noms>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let n = noms.get_value();
    let fonction = FONCTIONS_NUIT
        .iter()
        .find(|(c, _)| *c == s.fonction)
        .map_or(s.fonction.clone(), |(_, l)| l.to_string());
    let (id, batiment) = (s.id, s.batiment_id);
    let geste = move |code: &'static str, message: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .internat_geste_service(code, batiment)
                .await?;
            Ok(message.to_string())
        });
    };
    let etat = if s.transmission_le.is_some() {
        "Transmission faite"
    } else if s.fin_le.is_some() {
        "Service terminé"
    } else if s.pris_le.is_some() {
        "En service"
    } else {
        "Planifié"
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{Noms::de(&n.personnels, s.user_id)}</span>
                <span class="ui-liste__detail">{format!("{} · {fonction}", Noms::de(&n.batiments, s.batiment_id))}</span>
                <span class="ui-liste__detail"><Badge libelle=etat ton=TonEtat::Neutre/></span>
            </div>
            <div class="ui-liste__actions">
                {s.pris_le.is_none().then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste("prise", "Prise de service enregistrée."))>"Prendre mon service"</Bouton>
                })}
                {(s.pris_le.is_some() && s.fin_le.is_none()).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste("fin", "Fin de service enregistrée."))>"Terminer mon service"</Bouton>
                })}
                {(s.fin_le.is_some() && s.transmission_le.is_none()).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste("transmission", "Transmission enregistrée."))>"Transmettre"</Bouton>
                })}
                {(s.pris_le.is_none() && moteur.get_untracked().a("internat.gerer")).then(|| view! {
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().internat_retirer_service(id).await?;
                            Ok("Service retiré.".to_string())
                        });
                    })>"Retirer"</Bouton>
                })}
            </div>
        </li>
    }
}

#[component]
fn Planifier(nuit: NaiveDate, noms: StoredValue<Noms>, ecriture: Ecriture) -> impl IntoView {
    let n = noms.get_value();
    let batiment = RwSignal::new(String::new());
    let personne = RwSignal::new(String::new());
    let fonction = RwSignal::new("aed".to_string());
    let fonctions: Vec<(String, String)> = FONCTIONS_NUIT
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let envoyer = move |(): ()| {
        let (Ok(b), Ok(u)) = (
            Uuid::parse_str(&batiment.get_untracked()),
            Uuid::parse_str(&personne.get_untracked()),
        ) else {
            return ecriture
                .erreur
                .set(Some("Choisissez le bâtiment et la personne.".to_string()));
        };
        let s = ServiceNuitSaisieDto {
            batiment_id: b,
            nuit,
            user_id: u,
            fonction: fonction.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().internat_planifier_service(&s).await?;
            Ok("Service planifié.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Planifier une personne"</summary>
            <Selection id="enc-bat" libelle="Bâtiment" valeur=batiment options=Noms::options(&n.batiments)/>
            <Selection id="enc-qui" libelle="Personne" valeur=personne options=Noms::options(&n.personnels)/>
            <Selection id="enc-fonction" libelle="Fonction" valeur=fonction options=fonctions/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Planifier"</Bouton>
        </details>
    }
}

#[component]
fn AlertesAstreinte(noms: StoredValue<Noms>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let alertes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_astreinte_alertes().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        {move || match alertes.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let n = noms.get_value();
                view! {
                    <section class="classe-section" aria-labelledby="enc-alertes">
                        <h2 id="enc-alertes">"Alertes d'astreinte"</h2>
                        <RetourEcriture ecriture=ecriture/>
                        <ul class="ui-liste">
                            {l.into_iter().map(|a| {
                                let quoi = if a.genre == "cas" { "Cas de nuit" } else { "Alerte critique" };
                                let texte = format!(
                                    "{quoi}, nuit du {}, niveau {} : {}",
                                    date_fr(a.nuit),
                                    a.niveau,
                                    Noms::de(&n.personnels, a.user_id)
                                );
                                let source = a.source_id;
                                view! {
                                    <li class="ui-liste__element">
                                        <span class="ui-liste__principal">{texte}</span>
                                        {match a.accusee_le {
                                            Some(_) => view! { <Badge libelle="Accusée" ton=TonEtat::Ok/> }.into_any(),
                                            None => view! {
                                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |()| {
                                                    ecriture.lancer(async move {
                                                        session::client().internat_astreinte_accuser(source).await?;
                                                        Ok("Réception accusée.".to_string())
                                                    });
                                                })>"J'accuse réception"</Bouton>
                                            }.into_any(),
                                        }}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Astreinte(noms: StoredValue<Noms>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let chaine = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_astreinte().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let niveaux: [RwSignal<String>; 3] = [
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    ];
    let envoyer = move |(): ()| {
        let (Some(d), Some(a)) = (
            date_saisie(&du.get_untracked()),
            date_saisie(&au.get_untracked()),
        ) else {
            return ecriture
                .erreur
                .set(Some("Indiquez la période.".to_string()));
        };
        let chaine: Vec<Uuid> = niveaux
            .iter()
            .filter_map(|s| Uuid::parse_str(&s.get_untracked()).ok())
            .collect();
        let s = AstreinteDeclarationDto {
            du: d,
            au: a,
            chaine,
        };
        ecriture.lancer(async move {
            session::client().internat_declarer_astreinte(&s).await?;
            Ok("Astreinte déclarée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="enc-astreinte">
            <h2 id="enc-astreinte">"Astreinte de cette nuit"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match chaine.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'astreinte…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| chaine.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune astreinte déclarée."</p> }.into_any(),
                Some(Ok(l)) => {
                    let n = noms.get_value();
                    view! {
                        <ol class="ui-liste">
                            {l.into_iter().map(|a| view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__principal">{format!("Niveau {} : {}", a.niveau, Noms::de(&n.personnels, a.user_id))}</span>
                                </li>
                            }).collect_view()}
                        </ol>
                    }.into_any()
                }
            }}
            {move || moteur.get().a("internat.gerer").then(|| {
                let options = Noms::options(&noms.get_value().personnels);
                view! {
                    <details>
                        <summary>"Déclarer la chaîne d'astreinte"</summary>
                        <ChampTexte id="ast-du" libelle="Du" valeur=du genre="date"/>
                        <ChampTexte id="ast-au" libelle="Au" valeur=au genre="date"/>
                        <Selection id="ast-1" libelle="Niveau 1" valeur=niveaux[0] options=options.clone()/>
                        <Selection id="ast-2" libelle="Niveau 2" valeur=niveaux[1] options=options.clone()/>
                        <Selection id="ast-3" libelle="Niveau 3 (facultatif)" valeur=niveaux[2] options=options/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
                    </details>
                }
            })}
        </section>
    }
}

#[component]
fn Besoins(noms: StoredValue<Noms>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let besoins = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_besoins().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let batiment = RwSignal::new(String::new());
    let jour = RwSignal::new("1".to_string());
    let effectif = RwSignal::new("1".to_string());
    let du = RwSignal::new(crate::noyau::temps::aujourdhui().to_string());
    let jours: Vec<(String, String)> = JOURS
        .iter()
        .enumerate()
        .map(|(i, j)| ((i + 1).to_string(), j.to_string()))
        .collect();
    let envoyer = move |(): ()| {
        let (Ok(b), Ok(j), Ok(e), Some(d)) = (
            Uuid::parse_str(&batiment.get_untracked()),
            jour.get_untracked().parse::<i16>(),
            effectif.get_untracked().trim().parse::<i16>(),
            date_saisie(&du.get_untracked()),
        ) else {
            return ecriture.erreur.set(Some(
                "Choisissez le bâtiment, le jour, l'effectif et la date.".to_string(),
            ));
        };
        let s = BesoinEncadrementSaisieDto {
            batiment_id: b,
            jour_semaine: j,
            effectif_min: e,
            du: d,
            au: None,
        };
        ecriture.lancer(async move {
            session::client().internat_declarer_besoin(&s).await?;
            Ok("Besoin enregistré.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="enc-besoins">
            <h2 id="enc-besoins">"Effectif minimal par bâtiment"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match besoins.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des besoins…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| besoins.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun besoin déclaré."</p> }.into_any(),
                Some(Ok(l)) => {
                    let n = noms.get_value();
                    let mut jour_de: HashMap<i16, &str> = HashMap::new();
                    for (i, j) in JOURS.iter().enumerate() {
                        jour_de.insert(i as i16 + 1, j);
                    }
                    view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|b| {
                                let periode = match b.au {
                                    Some(a) => format!("du {} au {}", date_fr(b.du), date_fr(a)),
                                    None => format!("depuis le {}", date_fr(b.du)),
                                };
                                let texte = format!("{} · {} : {} personne(s), {periode}", Noms::de(&n.batiments, b.batiment_id), jour_de.get(&b.jour_semaine).copied().unwrap_or("?"), b.effectif_min);
                                view! { <li class="ui-liste__element"><span class="ui-liste__principal">{texte}</span></li> }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <details>
                <summary>"Déclarer un besoin"</summary>
                <Selection id="bes-bat" libelle="Bâtiment" valeur=batiment options=Noms::options(&noms.get_value().batiments)/>
                <Selection id="bes-jour" libelle="Soir" valeur=jour options=jours/>
                <ChampTexte id="bes-eff" libelle="Effectif minimal" valeur=effectif genre="number"/>
                <ChampTexte id="bes-du" libelle="À partir du" valeur=du genre="date"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

/// Vérifications d'honorabilité (INT-219) : statut, date et échéance, rien d'autre. Affichées à la demande seulement,
/// car chaque lecture est journalisée.
#[component]
fn Honorabilite(noms: StoredValue<Noms>) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let voir = ouverte.get();
        async move {
            if voir {
                session::client().internat_honorabilite().await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let personne = RwSignal::new(String::new());
    let statut = RwSignal::new("valide".to_string());
    let verifie_le = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let statuts = vec![
        ("valide".to_string(), "Valide".to_string()),
        ("non_valide".to_string(), "Non valide".to_string()),
    ];
    let envoyer = move |(): ()| {
        let (Ok(u), Some(le), Some(fin)) = (
            Uuid::parse_str(&personne.get_untracked()),
            date_saisie(&verifie_le.get_untracked()),
            date_saisie(&echeance.get_untracked()),
        ) else {
            return ecriture.erreur.set(Some(
                "Choisissez la personne, la date de vérification et l'échéance.".to_string(),
            ));
        };
        let s = HonorabiliteSaisieDto {
            user_id: u,
            statut: statut.get_untracked(),
            verifie_le: le,
            echeance: fin,
        };
        ecriture.lancer(async move {
            session::client()
                .internat_enregistrer_honorabilite(&s)
                .await?;
            Ok("Vérification enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="enc-honorabilite">
            <h2 id="enc-honorabilite">"Vérification d'honorabilité"</h2>
            <p class="texte-attenue">"Seuls le statut, la date et l'échéance sont enregistrés. Ne saisissez et ne conservez ici aucun contenu de casier. Chaque consultation est journalisée."</p>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))>
                {move || if ouverte.get() { "Masquer les vérifications" } else { "Afficher les vérifications" }}
            </Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des vérifications…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune vérification enregistrée."</p> }.into_any(),
                Some(Ok(Some(l))) => {
                    let n = noms.get_value();
                    view! {
                        <table class="ui-table">
                            <caption>"Vérification en vigueur par personne"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Personne"</th>
                                    <th scope="col">"Statut"</th>
                                    <th scope="col">"Vérifiée le"</th>
                                    <th scope="col">"Échéance"</th>
                                    <th scope="col">"À jour"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {l.into_iter().map(|h| view! {
                                    <tr>
                                        <th scope="row">{Noms::de(&n.personnels, h.user_id)}</th>
                                        <td>{if h.statut == "valide" { "Valide" } else { "Non valide" }}</td>
                                        <td>{date_fr(h.verifie_le)}</td>
                                        <td>{date_fr(h.echeance)}</td>
                                        <td>{if h.a_jour { "Oui" } else { "Non" }}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                    }.into_any()
                }
            }}
            <details>
                <summary>"Enregistrer une vérification"</summary>
                <Selection id="hon-personne" libelle="Personne" valeur=personne options=Noms::options(&noms.get_value().personnels)/>
                <Selection id="hon-statut" libelle="Statut" valeur=statut options=statuts/>
                <ChampTexte id="hon-verifie" libelle="Vérifiée le" valeur=verifie_le genre="date"/>
                <ChampTexte id="hon-echeance" libelle="Échéance" valeur=echeance genre="date"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

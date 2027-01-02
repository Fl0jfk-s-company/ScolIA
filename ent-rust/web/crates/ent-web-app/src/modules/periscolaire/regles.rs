//! Périscolaire, PS1, PS7 et PS8 : organisateurs et mode d'attribution de l'établissement, règles d'une activité,
//! tirage (aperçu puis confirmation) et reconduction à la rentrée (aperçu puis confirmation).

use ent_types::periscolaire::ActiviteDto;
use ent_types::periscolaire_regles::{
    AttributionDto, CritereDto, OrganisateurDto, ReglagePeriscolaireDto, ReglesActiviteBody,
    ReglesActiviteDto, ResultatReconductionDto,
};
use ent_web_ui::{
    Bouton, Case, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::options;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const NATURES_ORGANISATEUR: [(&str, &str); 5] = [
    ("etablissement", "Établissement"),
    ("association", "Association"),
    ("ogec", "OGEC"),
    ("collectivite", "Collectivité"),
    ("prestataire", "Prestataire"),
];
const PAYEURS: [(&str, &str); 3] = [
    ("famille", "La famille (facturation de l'établissement)"),
    ("etablissement", "Pris en charge par l'établissement"),
    ("organisateur", "L'organisateur encaisse lui-même"),
];
const ATTRIBUTIONS: [(&str, &str); 2] = [
    ("arrivee", "Ordre d'arrivée"),
    ("tirage", "Priorités puis tirage au sort"),
];
const REGIMES: [(&str, &str); 3] = [
    ("demi_pensionnaire", "Demi-pensionnaires"),
    ("interne", "Internes"),
    ("externe", "Externes"),
];

pub(crate) fn libelle_refus_reconduction(code: &str) -> &'static str {
    match code {
        "annulee" => "activité annulée",
        "deja_reconduite" => "déjà reconduite",
        "code_pris" => "code déjà utilisé",
        _ => "introuvable",
    }
}

/// Critères saisis à l'écran ; ceux que l'écran n'édite pas (classes, groupes) sont conservés.
pub(crate) fn criteres_saisis(
    existants: &[CritereDto],
    age_min: &str,
    age_max: &str,
    regimes: &[String],
    niveaux: &[Uuid],
) -> Result<Vec<CritereDto>, String> {
    let mut v: Vec<CritereDto> = existants
        .iter()
        .filter(|c| c.nature == "classe" || c.nature == "groupe")
        .cloned()
        .collect();
    let valeur = |nature: &str, valeur: String| CritereDto {
        nature: nature.to_string(),
        reference_id: None,
        valeur: Some(valeur),
    };
    for (nature, saisie) in [("age_min", age_min), ("age_max", age_max)] {
        let s = saisie.trim();
        if s.is_empty() {
            continue;
        }
        match s.parse::<i32>() {
            Ok(a) if (2..=99).contains(&a) => v.push(valeur(nature, a.to_string())),
            _ => return Err("Âge attendu entre 2 et 99 ans.".to_string()),
        }
    }
    v.extend(regimes.iter().map(|r| valeur("regime", r.clone())));
    v.extend(niveaux.iter().map(|n| CritereDto {
        nature: "niveau".to_string(),
        reference_id: Some(*n),
        valeur: None,
    }));
    Ok(v)
}

/// Réglage d'attribution et organisateurs de l'établissement.
#[component]
pub fn ReglagesEtablissement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session::client();
            let r = c.periscolaire_reglage().await?;
            let o = c.periscolaire_organisateurs().await?;
            Ok::<_, ent_web_api::ApiError>((r, o))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="per-section" aria-labelledby="per-reglages">
            <h2 id="per-reglages" class="vs-section-titre">"Places et organisateurs"</h2>
            <crate::noyau::ecriture::RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((r, o))) => view! {
                    <FormulaireReglage r=r ecriture=ecriture/>
                    <Organisateurs liste=o ecriture=ecriture/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireReglage(r: ReglagePeriscolaireDto, ecriture: Ecriture) -> impl IntoView {
    let mode = RwSignal::new(r.attribution.clone());
    let reconduit = RwSignal::new(r.priorites.iter().any(|p| p == "reconduit"));
    let sans = RwSignal::new(r.priorites.iter().any(|p| p == "sans_autre_activite"));
    let enregistrer = move |_| {
        let mut priorites = Vec::new();
        if reconduit.get_untracked() {
            priorites.push("reconduit".to_string());
        }
        if sans.get_untracked() {
            priorites.push("sans_autre_activite".to_string());
        }
        let r = ReglagePeriscolaireDto {
            attribution: mode.get_untracked(),
            priorites,
        };
        ecriture.lancer(async move {
            session::client().periscolaire_definir_reglage(&r).await?;
            Ok("Attribution des places réglée.".to_string())
        });
    };
    view! {
        <Selection id="per-attribution" libelle="Quand les demandes dépassent les places" valeur=mode options=options(&ATTRIBUTIONS)/>
        <Case id="per-prio-reconduit" libelle="Priorité aux élèves déjà inscrits l'an passé" coche=reconduit/>
        <Case id="per-prio-sans" libelle="Priorité aux élèves sans autre activité" coche=sans/>
        <div class="per-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
        </div>
    }
}

#[component]
fn Organisateurs(liste: Vec<OrganisateurDto>, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("association".to_string());
    let creer = move |_| {
        let (c, l, n) = (
            code.get_untracked(),
            libelle.get_untracked(),
            nature.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .periscolaire_creer_organisateur(&c, &l, &n)
                .await?;
            Ok("Organisateur créé.".to_string())
        });
    };
    view! {
        <h3 class="vs-section-titre">"Organisateurs"</h3>
        <ul class="per-liste">
            {liste.into_iter().map(|o| view! { <li class="per-ligne">{o.libelle}</li> }).collect_view()}
        </ul>
        <ChampTexte id="per-org-code" libelle="Code (minuscules, chiffres, _)" valeur=code/>
        <ChampTexte id="per-org-libelle" libelle="Nom de l'organisateur" valeur=libelle/>
        <Selection id="per-org-nature" libelle="Nature" valeur=nature options=options(&NATURES_ORGANISATEUR)/>
        <div class="per-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Ajouter l'organisateur"</Bouton>
        </div>
    }
}

/// Règles d'une activité et, en mode tirage, attribution des places.
#[component]
pub fn ReglesActivite(a: ActiviteDto, gerer: bool, version: RwSignal<u32>) -> impl IntoView {
    let id = a.id;
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session::client();
            let r = c.periscolaire_regles(id).await?;
            let o = c.periscolaire_organisateurs().await?;
            // La liste des niveaux peut être fermée à ce profil : les autres règles restent utilisables.
            let n = c.niveaux().await.unwrap_or_default();
            Ok::<_, ent_web_api::ApiError>((r, o, n))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="per-section" aria-labelledby="per-regles">
            <h3 id="per-regles" class="vs-section-titre">"Accès, paiement et places"</h3>
            <crate::noyau::ecriture::RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des règles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((r, o, n))) => {
                    let niveaux: Vec<(Uuid, String)> = n.into_iter().map(|x| (x.id, x.libelle)).collect();
                    let tirage = r.attribution_effective == "tirage";
                    let attribuee = r.attribuee;
                    let accord = r.regles.accord_objet_code.is_some();
                    view! {
                        {gerer.then(|| view! { <FormulaireRegles r=r.clone() organisateurs=o.clone() niveaux=niveaux.clone() ecriture=ecriture/> })}
                        {(gerer && accord).then(|| view! {
                            <div class="per-actions">
                                <Bouton
                                    variante=Variante::Secondaire
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let n = session::client().periscolaire_actualiser_accords(id).await?;
                                            Ok(format!("{n} inscription(s) débloquée(s) par un accord reçu."))
                                        });
                                    })
                                >
                                    "Relire les accords reçus"
                                </Bouton>
                            </div>
                        })}
                        {(tirage && !attribuee && gerer).then(|| view! { <Tirage id=id ecriture=ecriture/> })}
                        {(tirage && attribuee).then(|| view! { <TraceTirage id=id/> })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn FormulaireRegles(
    r: ReglesActiviteDto,
    organisateurs: Vec<OrganisateurDto>,
    niveaux: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = r.activite_id;
    let g = r.regles;
    let organisateur = RwSignal::new(g.organisateur_id.map(|o| o.to_string()).unwrap_or_default());
    let payeur = RwSignal::new(g.payeur.clone());
    let attribution = RwSignal::new(g.attribution.clone().unwrap_or_default());
    let capacite = RwSignal::new(
        g.eleves_par_encadrant
            .map(|n| n.to_string())
            .unwrap_or_default(),
    );
    let accueil = RwSignal::new(g.accueil_mineurs.clone().unwrap_or_default());
    let objet = RwSignal::new(g.accord_objet_code.clone().unwrap_or_default());
    let usage = RwSignal::new(g.accord_usage_code.clone().unwrap_or_default());
    let borne = |n: &str| {
        g.criteres
            .iter()
            .find(|c| c.nature == n)
            .and_then(|c| c.valeur.clone())
            .unwrap_or_default()
    };
    let age_min = RwSignal::new(borne("age_min"));
    let age_max = RwSignal::new(borne("age_max"));
    let regimes: Vec<(&'static str, &'static str, RwSignal<bool>)> = REGIMES
        .iter()
        .map(|(c, l)| {
            let coche = g
                .criteres
                .iter()
                .any(|x| x.nature == "regime" && x.valeur.as_deref() == Some(*c));
            (*c, *l, RwSignal::new(coche))
        })
        .collect();
    let niveaux: Vec<(Uuid, String, RwSignal<bool>)> = niveaux
        .into_iter()
        .map(|(nid, l)| {
            let coche = g.criteres.iter().any(|x| x.reference_id == Some(nid));
            (nid, l, RwSignal::new(coche))
        })
        .collect();
    let existants = g.criteres.clone();
    let erreur = RwSignal::new(None::<String>);
    let (pour_regimes, pour_niveaux) = (regimes.clone(), niveaux.clone());
    let enregistrer = move |_| {
        let rg: Vec<String> = pour_regimes
            .iter()
            .filter(|x| x.2.get_untracked())
            .map(|x| x.0.to_string())
            .collect();
        // Niveaux non chargés : on garde ceux déjà posés.
        let nv: Vec<Uuid> = if pour_niveaux.is_empty() {
            existants
                .iter()
                .filter(|c| c.nature == "niveau")
                .filter_map(|c| c.reference_id)
                .collect()
        } else {
            pour_niveaux
                .iter()
                .filter(|x| x.2.get_untracked())
                .map(|x| x.0)
                .collect()
        };
        let criteres = match criteres_saisis(
            &existants,
            &age_min.get_untracked(),
            &age_max.get_untracked(),
            &rg,
            &nv,
        ) {
            Ok(c) => c,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        let non_vide = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        let corps = ReglesActiviteBody {
            organisateur_id: Uuid::parse_str(&organisateur.get_untracked()).ok(),
            payeur: payeur.get_untracked(),
            accord_objet_code: non_vide(objet.get_untracked()),
            accord_usage_code: non_vide(usage.get_untracked()),
            attribution: non_vide(attribution.get_untracked()),
            criteres,
            eleves_par_encadrant: capacite.get_untracked().trim().parse().ok(),
            accueil_mineurs: non_vide(accueil.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .periscolaire_definir_regles(id, &corps)
                .await?;
            Ok("Règles enregistrées.".to_string())
        });
    };
    let mut opts_org = vec![(String::new(), "Aucun organisateur désigné".to_string())];
    opts_org.extend(
        organisateurs
            .into_iter()
            .filter(|o| o.actif)
            .map(|o| (o.id.to_string(), o.libelle)),
    );
    let mut opts_attr = vec![(String::new(), "Réglage de l'établissement".to_string())];
    opts_attr.extend(options(&ATTRIBUTIONS));
    view! {
        <Selection id="per-r-organisateur" libelle="Organisateur" valeur=organisateur options=opts_org/>
        <Selection id="per-r-payeur" libelle="Qui paie" valeur=payeur options=options(&PAYEURS)/>
        <Selection id="per-r-attribution" libelle="Attribution des places" valeur=attribution options=opts_attr/>
        <ChampTexte id="per-r-age-min" libelle="Âge minimal (vide : aucun)" valeur=age_min genre="number"/>
        <ChampTexte id="per-r-age-max" libelle="Âge maximal (vide : aucun)" valeur=age_max genre="number"/>
        <ChampTexte id="per-r-capacite" libelle="Élèves par encadrant au maximum (vide : pas de limite)" valeur=capacite genre="number"/>
        <Selection id="per-r-accueil" libelle="Taux légal d'un accueil de loisirs (CASF R227-16)" valeur=accueil options=vec![
            (String::new(), "Ne s'applique pas".to_string()),
            ("acm".to_string(), "Accueil collectif de mineurs déclaré".to_string()),
            ("acm_pedt".to_string(), "Accueil déclaré avec projet éducatif territorial".to_string()),
        ]/>
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Régimes admis (aucun coché : tous)"</legend>
            {regimes.into_iter().map(|(c, l, coche)| view! { <Case id=format!("per-r-regime-{c}") libelle=l coche=coche/> }).collect_view()}
        </fieldset>
        {(!niveaux.is_empty()).then(|| view! {
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Niveaux admis (aucun coché : tous)"</legend>
                <div class="per-jours">
                    {niveaux.into_iter().map(|(n, l, coche)| view! { <Case id=format!("per-r-niveau-{n}") libelle=l coche=coche/> }).collect_view()}
                </div>
            </fieldset>
        })}
        <ChampTexte id="per-r-objet" libelle="Accord des titulaires : code de l'objet (vide : la demande suffit)" valeur=objet/>
        <ChampTexte id="per-r-usage" libelle="Code de l'usage de cet accord" valeur=usage/>
        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
        <div class="per-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les règles"</Bouton>
        </div>
    }
}

#[component]
fn Rangs(a: AttributionDto) -> impl IntoView {
    view! {
        <p class="texte-attenue">{format!("Graine du tirage : {}", a.graine)}</p>
        <ol class="per-liste">
            {a.rangs.into_iter().map(|r| {
                let sort = if r.retenu { "place" } else { "liste d'attente" };
                view! { <li class="per-ligne">{format!("{}. {} : {sort}", r.rang, r.eleve_libelle)}</li> }
            }).collect_view()}
        </ol>
    }
}

#[component]
fn Tirage(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let apercu = RwSignal::new(None::<AttributionDto>);
    let confirmer = RwSignal::new(false);
    // L'aperçu n'écrit rien : il ne doit pas recharger l'écran, ce qui effacerait son résultat.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    let voir = move |_| {
        lecture.lancer(async move {
            let r = session::client()
                .periscolaire_attribuer(id, true, None)
                .await?;
            apercu.set(Some(r));
            Ok("Aperçu du tirage : rien n'est encore attribué.".to_string())
        });
    };
    let tirer: Callback<()> = Callback::new(move |_| {
        let Some(graine) = apercu.get_untracked().map(|a| a.graine) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .periscolaire_attribuer(id, false, Some(graine))
                .await?;
            apercu.set(None);
            Ok("Places attribuées, familles prévenues.".to_string())
        });
    });
    view! {
        <div class="per-actions">
            <crate::noyau::ecriture::RetourEcriture ecriture=lecture/>
            <Bouton variante=Variante::Secondaire en_cours=lecture.en_cours on_click=Callback::new(voir)>"Aperçu du tirage"</Bouton>
            {move || apercu.get().is_some().then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>
                    "Attribuer les places"
                </Bouton>
            })}
        </div>
        {move || apercu.get().map(|a| view! { <Rangs a=a/> })}
        <Confirmation
            ouvert=confirmer
            id="per-confirme-tirage"
            titre="Attribuer les places"
            message="Le tirage ne se refait pas : les places sont attribuées dans l'ordre de l'aperçu et les familles sont prévenues."
            libelle_confirmer="Attribuer"
            on_confirmer=tirer
        />
    }
}

#[component]
fn TraceTirage(id: Uuid) -> impl IntoView {
    let trace =
        LocalResource::new(move || async move { session::client().periscolaire_tirage(id).await });
    view! {
        {move || match trace.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du tirage…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trace.refetch())/> }.into_any(),
            Some(Ok(a)) => view! {
                <p role="status">{if a.rejeu_conforme { "Tirage vérifié : le rejeu donne le même ordre." } else { "Attention : le rejeu ne redonne pas le même ordre." }}</p>
                <Rangs a=a/>
            }.into_any(),
        }}
    }
}

/// Reconduction à la rentrée : choix des activités, aperçu, confirmation.
#[component]
pub fn Reconduction(activites: Vec<ActiviteDto>, recharger: Callback<()>) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let inscriptions = RwSignal::new(true);
    let choix: Vec<(Uuid, String, RwSignal<bool>)> = activites
        .into_iter()
        .filter(|a| a.etat != "annulee")
        .map(|a| {
            (
                a.id,
                format!("{} ({})", a.libelle, a.au.format("%Y")),
                RwSignal::new(false),
            )
        })
        .collect();
    let apercu = RwSignal::new(None::<ResultatReconductionDto>);
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    // L'aperçu ne recharge pas la liste, ce qui effacerait le choix et son résultat.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    let pour_envoi = StoredValue::new(choix.clone());
    // Ce qui a été montré à l'aperçu : c'est cela, et rien d'autre, que la confirmation applique.
    let vu = StoredValue::new(None::<(Vec<Uuid>, String, String, bool)>);
    let envoyer = move |a_blanc: bool| {
        let ids: Vec<Uuid> = pour_envoi.with_value(|c| {
            c.iter()
                .filter(|x| x.2.get_untracked())
                .map(|x| x.0)
                .collect()
        });
        let saisie = (
            ids,
            du.get_untracked(),
            au.get_untracked(),
            inscriptions.get_untracked(),
        );
        let Some((ids, d, f, i)) = (if a_blanc {
            Some(saisie)
        } else {
            vu.get_value()
        }) else {
            return;
        };
        let canal = if a_blanc { lecture } else { ecriture };
        canal.lancer(async move {
            let r = session::client()
                .periscolaire_reconduire(&ids, &d, &f, i, a_blanc)
                .await?;
            if a_blanc {
                vu.set_value(Some((ids, d, f, i)));
            }
            apercu.set(a_blanc.then_some(r));
            Ok(if a_blanc {
                "Aperçu : rien n'est encore créé."
            } else {
                "Activités reconduites en brouillon."
            }
            .to_string())
        });
    };
    if choix.is_empty() {
        return view! { <EtatVide titre="Rien à reconduire"/> }.into_any();
    }
    view! {
        <section class="per-section" aria-labelledby="per-reconduction">
            <h2 id="per-reconduction" class="vs-section-titre">"Reconduire à la rentrée"</h2>
            <crate::noyau::ecriture::RetourEcriture ecriture=ecriture/>
            <crate::noyau::ecriture::RetourEcriture ecriture=lecture/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Activités à reconduire"</legend>
                {choix.into_iter().map(|(id, l, coche)| view! { <Case id=format!("per-rec-{id}") libelle=l coche=coche/> }).collect_view()}
            </fieldset>
            <ChampTexte id="per-rec-du" libelle="Nouvelle période : du" valeur=du genre="date"/>
            <ChampTexte id="per-rec-au" libelle="au" valeur=au genre="date"/>
            <Case id="per-rec-inscrits" libelle="Reprendre les inscrits (à autoriser de nouveau)" coche=inscriptions/>
            <div class="per-actions">
                <Bouton variante=Variante::Secondaire en_cours=lecture.en_cours on_click=Callback::new(move |_| envoyer(true))>"Aperçu"</Bouton>
                {move || apercu.get().is_some().then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Reconduire"</Bouton>
                })}
            </div>
            {move || apercu.get().map(|r| view! {
                <ul class="per-liste">
                    {r.activites.into_iter().map(|a| {
                        let detail = match a.refus {
                            Some(c) => format!("non reconduite ({})", libelle_refus_reconduction(&c)),
                            None => format!("{} inscrit(s) repris, {} écarté(s)", a.reprises, a.ecartes),
                        };
                        view! { <li class="per-ligne">{format!("{} : {detail}", a.libelle)}</li> }
                    }).collect_view()}
                </ul>
            })}
            <Confirmation
                ouvert=confirmer
                id="per-confirme-reconduction"
                titre="Reconduire les activités"
                message="Les activités de l'aperçu sont recréées en brouillon pour la nouvelle période."
                libelle_confirmer="Reconduire"
                on_confirmer=Callback::new(move |_| envoyer(false))
            />
        </section>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criteres_classes_conserves_et_ages_controles() {
        let classe = CritereDto {
            nature: "classe".into(),
            reference_id: Some(Uuid::from_u128(1)),
            valeur: None,
        };
        let v = criteres_saisis(
            std::slice::from_ref(&classe),
            " 10 ",
            "",
            &["interne".into()],
            &[],
        )
        .unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(v[0], classe);
        assert!(criteres_saisis(&[], "abc", "", &[], &[]).is_err());
    }
}

//! Bilan de fin de cycle (socle 22, C4) : suivi par classe, dossier d'un élève, saisie, avis de l'équipe, arrêt, visa,
//! prise de connaissance, et lecture par la famille. Aucun niveau n'est jamais pré-rempli (R-C9).

use ent_types::evaluations::{
    BilanCycleBody, BilanCycleDto, BilanDossierDto, ComposanteNiveauDto, DemandeAppuiBody,
};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const BASE: &str = "/web/evaluations/bilans-cycle";

pub fn libelle_niveau(n: i16) -> &'static str {
    match n {
        1 => "Maîtrise insuffisante",
        2 => "Maîtrise fragile",
        3 => "Maîtrise satisfaisante",
        4 => "Très bonne maîtrise",
        _ => "—",
    }
}

pub fn libelle_composante(code: &str) -> &'static str {
    match code {
        "CPD_FRA" => "Langue française, à l'oral et à l'écrit",
        "CPD_ETR" => "Langue étrangère ou régionale",
        "CPD_SCI" => "Langages mathématiques, scientifiques et informatiques",
        "CPD_ART" => "Langages des arts et du corps",
        "MET_APP" => "Méthodes et outils pour apprendre",
        "FRM_CIT" => "Formation de la personne et du citoyen",
        "SYS_NAT" => "Systèmes naturels et techniques",
        "REP_MND" => "Représentations du monde et activité humaine",
        _ => "Composante",
    }
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "brouillon" => "En préparation",
        "valide" => "Arrêté",
        "vise" => "Visé",
        _ => "Pas commencé",
    }
}

/// Colonnes du tableau de classe : code et en-tête court.
const COMPOSANTES: [(&str, &str); 8] = [
    ("CPD_FRA", "Français"),
    ("CPD_ETR", "Langues"),
    ("CPD_SCI", "Sciences"),
    ("CPD_ART", "Arts, corps"),
    ("MET_APP", "Méthodes"),
    ("FRM_CIT", "Citoyen"),
    ("SYS_NAT", "Systèmes"),
    ("REP_MND", "Monde"),
];

fn case_niveau(niveaux: &[(String, Option<i16>)], code: &str) -> String {
    match niveaux.iter().find(|n| n.0 == code) {
        Some((_, Some(n))) => n.to_string(),
        Some((_, None)) => "NE".to_string(),
        None => "·".to_string(),
    }
}

fn options_niveaux(avec_non_evaluable: bool) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "À choisir".to_string())];
    v.extend((1..=4).map(|n| (n.to_string(), libelle_niveau(n).to_string())));
    if avec_non_evaluable {
        v.push(("ne".into(), "Non évaluable".into()));
    }
    v
}

#[component]
pub fn PageBilansCycle() -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().bilans_classes().await });
    let choix = RwSignal::new(String::new());
    view! {
        <Title text="Bilans de fin de cycle"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Bilans de fin de cycle".to_string()
            sous_titre="CE2, 6e et 3e : préparer, arrêter en conseil, viser, suivre la prise de connaissance.".to_string()
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune classe" message="Aucune classe en fin de cycle ne vous concerne."/>
            }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir une classe".to_string())];
                options.extend(l.into_iter().map(|(id, n)| (id.to_string(), n)));
                view! { <Selection id="bc-classe" libelle="Classe" valeur=choix options=options/> }.into_any()
            }
        }}
        {move || Uuid::parse_str(&choix.get()).ok().map(|c| view! { <Classe classe=c/> })}
    }
}

#[component]
fn Classe(classe: Uuid) -> impl IntoView {
    let tableau =
        LocalResource::new(move || async move { session::client().bilans_classe(classe).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des bilans…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => {
                let peut_viser = t.peut_viser;
                let nb_a_viser = t.lignes.iter().filter(|l| l.statut == "valide").count();
                view! {
                    <table class="ui-tableau">
                        <caption class="ui-sr">"Bilans de la classe"</caption>
                        <thead><tr>
                            <th scope="col">"Élève"</th><th scope="col">"État"</th>
                            {COMPOSANTES.iter().map(|c| view! { <th scope="col" title=libelle_composante(c.0)>{c.1}</th> }).collect_view()}
                            <th scope="col">"Avis"</th><th scope="col">"Lus"</th>
                        </tr></thead>
                        <tbody>
                            {t.lignes.into_iter().map(|l| view! {
                                <tr>
                                    <th scope="row"><a href=format!("{BASE}/{}", l.eleve_id)>{l.nom.clone()}</a></th>
                                    <td>{libelle_statut(&l.statut)}</td>
                                    {COMPOSANTES.iter().map(|c| view! { <td>{case_niveau(&l.niveaux, c.0)}</td> }).collect_view()}
                                    <td>{l.avis}</td>
                                    <td>{l.connaissances}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                    <p class="texte-attenue">"Niveaux : 1 insuffisante, 2 fragile, 3 satisfaisante, 4 très bonne ; NE non évaluable."</p>
                    {(peut_viser && nb_a_viser > 0).then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let r = session::client().bilans_viser_classe(classe).await?;
                            let exclus = r.exclus.iter().map(|(e, m)| format!("{e} ({m})")).collect::<Vec<_>>().join(", ");
                            Ok(if exclus.is_empty() {
                                format!("{} bilan(s) visé(s).", r.vises)
                            } else {
                                format!("{} bilan(s) visé(s). À regarder un par un : {exclus}.", r.vises)
                            })
                        }))>{format!("Viser en lot ({nb_a_viser} arrêté(s))")}</Bouton>
                    })}
                    {peut_viser.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let n = session::client().bilans_relancer(classe).await?;
                            Ok(format!("{n} avis de relance préparé(s)."))
                        }))>"Relancer les familles qui n'ont pas lu"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
pub fn PageBilanEleve() -> impl IntoView {
    let p = use_params_map();
    let id = Memo::new(move |_| {
        p.with(|p| p.get("id"))
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    view! {
        <Title text="Bilan de fin de cycle"/>
        <p><a href=BASE>"Tous les bilans"</a></p>
        {move || match id.get() {
            Some(e) => view! { <Dossier eleve=e/> }.into_any(),
            None => view! { <EtatVide titre="Élève introuvable" message="Adresse invalide."/> }.into_any(),
        }}
    }
}

#[component]
fn Dossier(eleve: Uuid) -> impl IntoView {
    let dossier =
        LocalResource::new(move || async move { session::client().bilan_dossier(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| dossier.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Contenu d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

/// Ce que la saisie envoie : les composantes choisies, les « non évaluables », la synthèse.
pub fn corps_saisie(
    eleve: Uuid,
    cycle: i16,
    choix: &[(String, String)],
    synthese: &str,
) -> BilanCycleBody {
    BilanCycleBody {
        eleve_id: eleve,
        cycle,
        composantes: choix
            .iter()
            .filter_map(|(c, v)| {
                v.parse::<i16>().ok().map(|niveau| ComposanteNiveauDto {
                    composante: c.clone(),
                    niveau,
                })
            })
            .collect(),
        non_evaluables: choix
            .iter()
            .filter(|(_, v)| v == "ne")
            .map(|(c, _)| c.clone())
            .collect(),
        synthese: synthese.trim().to_string(),
    }
}

fn valeur_initiale(b: Option<&BilanCycleDto>, composante: &str) -> String {
    let Some(b) = b else { return String::new() };
    if b.non_evaluables.iter().any(|c| c == composante) {
        return "ne".into();
    }
    b.composantes
        .iter()
        .find(|c| c.composante == composante)
        .map_or_else(String::new, |c| c.niveau.to_string())
}

#[component]
fn Contenu(d: BilanDossierDto, ecriture: Ecriture) -> impl IntoView {
    let (eleve, cycle) = (d.eleve_id, d.cycle);
    let statut = d
        .bilan
        .as_ref()
        .map_or("aucun", |b| b.statut.as_str())
        .to_string();
    let id = d.bilan.as_ref().map(|b| b.id);
    let choix: Vec<(String, RwSignal<String>)> = d
        .composantes
        .iter()
        .map(|(c, _)| {
            (
                c.clone(),
                RwSignal::new(valeur_initiale(d.bilan.as_ref(), c)),
            )
        })
        .collect();
    let synthese = RwSignal::new(
        d.bilan
            .as_ref()
            .map(|b| b.synthese.clone())
            .unwrap_or_default(),
    );
    let motif = RwSignal::new(String::new());
    let signataire = RwSignal::new(String::new());
    let saisie = d.peut_saisir;
    let lignes = choix.clone();
    let enregistrer = move || {
        let valeurs: Vec<(String, String)> = lignes
            .iter()
            .map(|(c, s)| (c.clone(), s.get_untracked()))
            .collect();
        let corps = corps_saisie(eleve, cycle, &valeurs, &synthese.get_untracked());
        ecriture.lancer(async move {
            session::client().bilan_saisir(&corps).await?;
            Ok("Bilan enregistré.".to_string())
        });
    };
    let composantes = choix
        .into_iter()
        .map(|(code, valeur)| {
            let avis: Vec<_> = d.avis.iter().filter(|a| a.composante == code).cloned().collect();
            let appuis: Vec<_> = d.appuis.iter().filter(|a| a.composante == code).cloned().collect();
            let mien = avis.iter().find(|a| a.de_moi);
            let mon_niveau = RwSignal::new(mien.and_then(|a| a.niveau_suggere).map(|n| n.to_string()).unwrap_or_default());
            let mon_texte = RwSignal::new(mien.map(|a| a.texte.clone()).unwrap_or_default());
            let c = code.clone();
            let lu = valeur.get_untracked();
            let proposition = d.propositions.iter().find(|p| p.composante == code).cloned();
            let demandes: Vec<_> = d.demandes.iter().filter(|x| x.composante == code).cloned().collect();
            let collegues = d.collegues.clone();
            let c_demande = code.clone();
            view! {
                <section class="ra-section" aria-label=libelle_composante(&code)>
                    <h3>{libelle_composante(&code)}</h3>
                    {if saisie {
                        view! { <Selection id=format!("bc-{code}") libelle="Niveau" valeur=valeur options=options_niveaux(true)/> }.into_any()
                    } else {
                        let texte = match lu.as_str() {
                            "ne" => "Non évaluable".to_string(),
                            v => v.parse::<i16>().map_or_else(|_| "Non renseigné".to_string(), |n| libelle_niveau(n).to_string()),
                        };
                        view! { <p>{texte}</p> }.into_any()
                    }}
                    {proposition.map(|p| view! {
                        <p class="texte-attenue">{format!("Proposition calculée : {}. {}", libelle_niveau(p.niveau), p.explication)}</p>
                    })}
                    {(!demandes.is_empty()).then(|| view! {
                        <ul>{demandes.into_iter().map(|x| view! {
                            <li>{format!("Appui demandé à {} pour le {} : {}", x.destinataire, x.echeance.format("%d/%m"), if x.repondue { "reçu" } else { "attendu" })}</li>
                        }).collect_view()}</ul>
                    })}
                    {(!collegues.is_empty() && statut_est_brouillon_ou_vide(d.bilan.as_ref())).then(|| view! {
                        <DemandeAppui eleve=eleve composante=c_demande collegues=collegues ecriture=ecriture/>
                    })}
                    {(!appuis.is_empty()).then(|| view! {
                        <details>
                            <summary>"Derniers positionnements"</summary>
                            <ul>{appuis.into_iter().map(|a| view! {
                                <li>{format!("{} · {} · {}", a.le.format("%d/%m"), a.element, a.niveau)}</li>
                            }).collect_view()}</ul>
                        </details>
                    })}
                    {(!avis.is_empty()).then(|| view! {
                        <ul>{avis.into_iter().map(|a| view! {
                            <li>{format!("{} : {}{}", a.auteur, a.niveau_suggere.map(|n| format!("{} ", libelle_niveau(n))).unwrap_or_default(), a.texte)}</li>
                        }).collect_view()}</ul>
                    })}
                    {(statut_est_brouillon_ou_vide(d.bilan.as_ref())).then(|| view! {
                        <details>
                            <summary>"Donner mon avis (interne)"</summary>
                            <Selection id=format!("bc-avis-niveau-{code}") libelle="Niveau suggéré" valeur=mon_niveau options=options_niveaux(false)/>
                            <ChampTexte id=format!("bc-avis-{code}") libelle="Remarque" valeur=mon_texte/>
                            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let c = c.clone();
                                ecriture.lancer(async move {
                                    let niveau = mon_niveau.get_untracked().parse::<i16>().ok();
                                    session::client().bilan_avis(eleve, &c, niveau, &mon_texte.get_untracked()).await?;
                                    Ok("Avis enregistré.".to_string())
                                })
                            })>"Enregistrer mon avis"</Bouton>
                        </details>
                    })}
                </section>
            }
        })
        .collect_view();
    view! {
        <EnTetePage surtitre=format!("Cycle {cycle}") titre=d.eleve.clone() sous_titre="Bilan de fin de cycle".to_string()/>
        <p><Badge ton=TonEtat::Info libelle=libelle_statut(&statut)/></p>
        {composantes}
        {if saisie {
            view! {
                <ZoneTexte id="bc-synthese" libelle="Synthèse" valeur=synthese/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer())>"Enregistrer"</Bouton>
            }.into_any()
        } else {
            view! { <h3>"Synthèse"</h3><p>{synthese.get_untracked()}</p> }.into_any()
        }}
        {id.filter(|_| d.peut_arreter).map(|id| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().bilan_arreter(id).await?;
                Ok("Bilan arrêté.".to_string())
            }))>"Arrêter le bilan (conseil)"</Bouton>
        })}
        {id.filter(|_| d.peut_viser && statut == "valide").map(|id| view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().bilan_viser(id).await?;
                Ok("Bilan visé.".to_string())
            }))>"Viser"</Bouton>
        })}
        {id.filter(|_| d.peut_viser && (statut == "valide" || statut == "vise")).map(|id| view! {
            <details>
                <summary>"Rouvrir pour corriger"</summary>
                <ChampTexte id="bc-motif" libelle="Motif" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().bilan_rouvrir(id, &motif.get_untracked()).await?;
                    Ok("Bilan rouvert : une nouvelle version est à arrêter.".to_string())
                }))>"Rouvrir"</Bouton>
            </details>
        })}
        {id.filter(|_| statut == "valide" || statut == "vise").map(|id| view! {
            <p><a href=format!("/web/api/evaluations/eleves/{eleve}/bilans-cycle/{id}/document") download>"Document du bilan (PDF)"</a></p>
        })}
        {id.filter(|_| statut == "valide" || statut == "vise").map(|id| view! {
            <h3>"Prise de connaissance des responsables"</h3>
            {d.connaissances.is_empty().then(|| view! { <p class="texte-attenue">"Personne pour le moment."</p> })}
            <ul>{d.connaissances.iter().map(|c| view! { <li>{c.clone()}</li> }).collect_view()}</ul>
            {d.peut_viser.then(|| view! {
                <details>
                    <summary>"Enregistrer un retour papier"</summary>
                    <ChampTexte id="bc-signataire" libelle="Qui a signé" valeur=signataire/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().bilan_papier(id, &signataire.get_untracked()).await?;
                        Ok("Retour papier enregistré.".to_string())
                    }))>"Enregistrer"</Bouton>
                </details>
            })}
        })}
    }
}

/// CMP-248 : demander à un collègue de la classe de positionner ou de donner son avis.
#[component]
fn DemandeAppui(
    eleve: Uuid,
    composante: String,
    collegues: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let qui = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Choisir un collègue".to_string())];
    options.extend(collegues.into_iter().map(|(i, n)| (i.to_string(), n)));
    let code = StoredValue::new(composante.clone());
    let envoyer = Callback::new(move |_| {
        let (Ok(user_id), Ok(echeance)) = (
            Uuid::parse_str(&qui.get_untracked()),
            echeance.get_untracked().parse::<chrono::NaiveDate>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez un collègue et une échéance.".into()));
            return;
        };
        let b = DemandeAppuiBody {
            composante: code.get_value(),
            user_id,
            echeance,
        };
        ecriture.lancer(async move {
            session::client().bilan_demander(eleve, &b).await?;
            Ok("Demande envoyée.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Demander un appui"</summary>
            <Selection id=format!("bc-dem-{composante}") libelle="Collègue" valeur=qui options=options/>
            <ChampTexte id=format!("bc-ech-{composante}") libelle="Pour le" genre="date" valeur=echeance/>
            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=envoyer>"Envoyer la demande"</Bouton>
        </details>
    }
}

fn statut_est_brouillon_ou_vide(b: Option<&BilanCycleDto>) -> bool {
    b.is_none_or(|b| b.statut == "brouillon")
}

/// Famille et élève : les bilans visibles, avec la prise de connaissance du responsable. Rien s'il n'y en a pas.
#[component]
pub fn MesBilansCycle(eleve: Uuid, responsable: bool) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bilans_eleve(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="fam-bilans">
                    <h2 id="fam-bilans" class="vs-section-titre">"Bilan de fin de cycle"</h2>
                    {l.into_iter().map(|b| {
                        let id = b.id;
                        view! {
                            <h3>{format!("Cycle {}", b.cycle)}</h3>
                            <ul>{b.composantes.iter().map(|c| view! {
                                <li>{format!("{} : {}", libelle_composante(&c.composante), libelle_niveau(c.niveau))}</li>
                            }).collect_view()}</ul>
                            <p>{b.synthese.clone()}</p>
                            <p><a href=format!("/web/api/evaluations/eleves/{eleve}/bilans-cycle/{id}/document") download>"Document du bilan (PDF)"</a></p>
                            {if b.pris_connaissance {
                                view! { <p class="texte-attenue">"Vous avez pris connaissance de ce bilan."</p> }.into_any()
                            } else if responsable {
                                view! {
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().bilan_prendre_connaissance(eleve, id).await?;
                                        Ok("Prise de connaissance enregistrée.".to_string())
                                    }))>"J'en ai pris connaissance"</Bouton>
                                }.into_any()
                            } else {
                                ().into_any()
                            }}
                        }
                    }).collect_view()}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_saisie_separe_niveaux_et_non_evaluables() {
        let choix = vec![
            ("CPD_FRA".to_string(), "3".to_string()),
            ("CPD_ETR".to_string(), "ne".to_string()),
            ("CPD_SCI".to_string(), String::new()),
        ];
        let b = corps_saisie(Uuid::nil(), 4, &choix, "  Bien. ");
        assert_eq!(b.composantes.len(), 1);
        assert_eq!(b.non_evaluables, vec!["CPD_ETR".to_string()]);
        assert_eq!(b.synthese, "Bien.");
        assert_eq!(libelle_statut("aucun"), "Pas commencé");
    }
}

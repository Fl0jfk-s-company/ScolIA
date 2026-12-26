//! Argent d'un voyage (socle 42, V2a) : versements, aides et situation des familles, dans la fiche du voyage.
//! Le serveur décide de tout (droit `voyages.argent`, seuils de double validation, montants) ; l'écran n'en suppose
//! aucun : un refus de droit masque le panneau, les autres refus s'affichent tels quels. Les montants partent en texte
//! français (`125,50`), jamais en nombre.

use ent_web_api::{AideVoyage, ApiError, LignePaiementVoyage, VersementVoyage};
use ent_web_ui::{Badge, Bouton, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::argent_suite;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) const MOYENS: [(&str, &str); 4] = [
    ("cheque", "Chèque"),
    ("especes", "Espèces"),
    ("virement", "Virement"),
    ("cheques_vacances", "Chèques-vacances"),
];

pub(crate) const SOURCES_AIDE: [(&str, &str); 6] = [
    ("apel", "APEL"),
    ("fonds_social", "Fonds social"),
    ("collectivite", "Collectivité"),
    ("entreprise", "Entreprise"),
    ("don_affecte", "Don affecté"),
    ("autre", "Autre"),
];

pub(crate) fn euros(c: i64) -> String {
    let signe = if c < 0 { "-" } else { "" };
    format!("{signe}{},{:02} €", c.abs() / 100, c.abs() % 100)
}

pub(crate) fn libelle_moyen(code: &str) -> &'static str {
    MOYENS
        .iter()
        .find(|m| m.0 == code)
        .map_or("Autre moyen", |m| m.1)
}

pub(crate) fn libelle_source(code: &str) -> &'static str {
    SOURCES_AIDE
        .iter()
        .find(|m| m.0 == code)
        .map_or("Autre", |m| m.1)
}

pub(crate) fn libelle_etat(code: &str) -> &'static str {
    match code {
        "solde" => "Soldé",
        "a_jour" => "À jour",
        "plan" | "plan_en_cours" => "Plan en cours",
        "en_retard" => "En retard",
        "a_definir" => "À définir",
        _ => "À suivre",
    }
}

/// Texte d'un montant en euros pour le serveur : le champ est déjà au format français, on ne le réécrit pas.
pub(crate) fn montant_renseigne(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && t.chars().any(|c| c.is_ascii_digit())
}

/// Panneau « Argent du voyage » : masqué si le serveur refuse l'accès à l'argent (droit `voyages.argent`).
#[component]
pub fn PanneauArgent(id: Uuid) -> impl IntoView {
    let paiements =
        LocalResource::new(
            move || async move { session::client().voyage_argent_paiements(id).await },
        );
    let versements =
        LocalResource::new(
            move || async move { session::client().voyage_argent_versements(id).await },
        );
    let aides =
        LocalResource::new(move || async move { session::client().voyage_argent_aides(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        paiements.refetch();
        versements.refetch();
        aides.refetch();
    }));
    view! {
        {move || match paiements.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de l'argent du voyage…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| paiements.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <section aria-labelledby="voy-argent">
                    <h2 id="voy-argent" class="vs-section-titre">"Argent du voyage"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <Etat id=id/>
                    <Situation lignes=l.clone()/>
                    <FormulaireVersement id=id lignes=l.clone() ecriture=ecriture/>
                    <ListeVersements id=id versements=versements ecriture=ecriture/>
                    <FormulaireAide id=id lignes=l.clone() ecriture=ecriture/>
                    <ListeAides id=id aides=aides ecriture=ecriture/>
                    <argent_suite::PanneauReports id=id lignes=l.clone()/>
                    <argent_suite::PanneauAvoirs id=id/>
                    <argent_suite::PanneauAcomptes id=id/>
                    <argent_suite::PanneauBordereaux id=id/>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Etat(id: Uuid) -> impl IntoView {
    let etat =
        LocalResource::new(move || async move { session::client().voyage_argent_etat(id).await });
    view! {
        {move || etat.get().and_then(|r| r.ok()).map(|e| view! {
            <p class="voy-note">
                {if e.gratuite {
                    "Sortie gratuite : rien n'est dû.".to_string()
                } else if e.masque {
                    "Effectif trop petit : les compteurs sont masqués.".to_string()
                } else {
                    format!(
                        "{} payant(s) : dû {}, versé {}, reste {}. {} soldé(s), {} à jour, {} en plan, {} en retard.",
                        e.participants_payants, euros(e.du_total_centimes), euros(e.verse_total_centimes),
                        euros(e.reste_total_centimes), e.soldes, e.a_jour, e.plans_en_cours, e.en_retard
                    )
                }}
            </p>
        })}
    }
}

#[component]
fn Situation(lignes: Vec<LignePaiementVoyage>) -> impl IntoView {
    if lignes.is_empty() {
        return view! { <p class="voy-note">"Aucune part à régler pour l'instant."</p> }.into_any();
    }
    view! {
        <div class="tableau-defilant"><table class="vs-table">
            <caption class="sr-only">"Situation des familles"</caption>
            <thead><tr>
                <th scope="col">"Élève"</th><th scope="col">"Payeur"</th><th scope="col">"Part"</th>
                <th scope="col">"Versé"</th><th scope="col">"Aides"</th><th scope="col">"Reste"</th><th scope="col">"État"</th>
            </tr></thead>
            <tbody>
                {lignes.into_iter().map(|l| {
                    let ton = if l.retard_centimes > 0 { ent_web_ui::TonEtat::Mal } else { ent_web_ui::TonEtat::Neutre };
                    view! {
                    <tr>
                        <th scope="row">{format!("{} {}", l.eleve_prenom, l.eleve_nom)}</th>
                        <td>{l.payeur.clone()}</td>
                        <td>{euros(l.part_centimes)}</td>
                        <td>{euros(l.verse_centimes)}</td>
                        <td>{euros(l.aides_centimes)}</td>
                        <td>{euros(l.reste_centimes)}</td>
                        <td><Badge libelle=libelle_etat(&l.etat).to_string() ton=ton/></td>
                    </tr>
                }}).collect_view()}
            </tbody>
        </table></div>
    }.into_any()
}

/// Choix d'une part (participant et compte) : les deux identifiants voyagent ensemble.
pub(crate) fn options_parts(lignes: &[LignePaiementVoyage]) -> Vec<(String, String)> {
    lignes
        .iter()
        .map(|l| {
            (
                format!("{}|{}", l.participant_id, l.compte_id),
                format!(
                    "{} {} — {} (reste {})",
                    l.eleve_prenom,
                    l.eleve_nom,
                    l.payeur,
                    euros(l.reste_centimes)
                ),
            )
        })
        .collect()
}

pub(crate) fn lire_part(v: &str) -> Option<(Uuid, Uuid)> {
    let (p, c) = v.split_once('|')?;
    Some((p.parse().ok()?, c.parse().ok()?))
}

#[component]
fn FormulaireVersement(
    id: Uuid,
    lignes: Vec<LignePaiementVoyage>,
    ecriture: Ecriture,
) -> impl IntoView {
    let part = RwSignal::new(String::new());
    let moyen = RwSignal::new("cheque".to_string());
    let montant = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let choix = options_parts(&lignes);
    let moyens: Vec<(String, String)> = MOYENS
        .iter()
        .map(|m| (m.0.to_string(), m.1.to_string()))
        .collect();
    view! {
        <h3 class="vs-section-titre">"Enregistrer un versement"</h3>
        <Selection id="voy-vers-part" libelle="Élève et payeur" valeur=part options=choix/>
        <Selection id="voy-vers-moyen" libelle="Moyen de paiement" valeur=moyen options=moyens/>
        <ChampTexte id="voy-vers-montant" libelle="Montant en euros (ex. 125,50)" valeur=montant requis=true inputmode="decimal"/>
        <ChampTexte id="voy-vers-ref" libelle="Référence (numéro de chèque, libellé du virement)" valeur=reference/>
        <Bouton
            variante=Variante::Primaire
            en_cours=ecriture.en_cours
            libelle_accessible="Enregistrer le versement".to_string()
            on_click=Callback::new(move |_| {
                let Some((p, c)) = lire_part(&part.get_untracked()) else {
                    ecriture.erreur.set(Some("Choisissez l'élève et le payeur.".into()));
                    return;
                };
                if !montant_renseigne(&montant.get_untracked()) {
                    ecriture.erreur.set(Some("Saisissez le montant du versement.".into()));
                    return;
                }
                let (m, mt, r) = (moyen.get_untracked(), montant.get_untracked(), reference.get_untracked());
                ecriture.lancer(async move {
                    let r = if r.trim().is_empty() { None } else { Some(r) };
                    session::client().voyage_argent_verser(id, p, c, &m, &mt, r).await?;
                    Ok("Versement enregistré.".to_string())
                });
            })
        >
            "Enregistrer le versement"
        </Bouton>
    }
}

#[component]
fn ListeVersements(
    id: Uuid,
    versements: LocalResource<Result<Vec<VersementVoyage>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <h3 class="vs-section-titre">"Versements enregistrés"</h3>
        {move || match versements.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versements.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => view! { <p class="voy-note">"Aucun versement."</p> }.into_any(),
            Some(Ok(v)) => {
                let annules: Vec<Uuid> = v.iter().filter_map(|x| x.annule_id).collect();
                view! {
                    <ChampTexte id="voy-vers-motif" libelle="Motif d'une annulation (obligatoire)" valeur=motif/>
                    <ul class="voy-liste">
                        {v.into_iter().map(|x| {
                            let vid = x.id;
                            let annulable = x.sens == "versement" && !annules.contains(&vid);
                            view! {
                                <li class="voy-carte">
                                    <span>{format!("{} · {} · {}{}", x.date_valeur.format("%d/%m/%Y"), libelle_moyen(&x.moyen), euros(x.montant_centimes),
                                        if x.sens == "versement" { "" } else { " (annulation)" })}</span>
                                    {annulable.then(|| view! {
                                        <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                                            libelle_accessible="Annuler ce versement".to_string()
                                            on_click=Callback::new(move |_| {
                                                let m = motif.get_untracked();
                                                if m.trim().is_empty() {
                                                    ecriture.erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                                                    return;
                                                }
                                                ecriture.lancer(async move {
                                                    session::client().voyage_argent_annuler_versement(id, vid, &m).await?;
                                                    Ok("Versement annulé par contre-passation.".to_string())
                                                });
                                            })>
                                            "Annuler"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn FormulaireAide(id: Uuid, lignes: Vec<LignePaiementVoyage>, ecriture: Ecriture) -> impl IntoView {
    let part = RwSignal::new(String::new());
    let source = RwSignal::new("fonds_social".to_string());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let choix = options_parts(&lignes);
    let sources: Vec<(String, String)> = SOURCES_AIDE
        .iter()
        .map(|m| (m.0.to_string(), m.1.to_string()))
        .collect();
    view! {
        <h3 class="vs-section-titre">"Accorder une aide"</h3>
        <p class="voy-note">"Le motif reste neutre : jamais le détail d'une situation sociale. Au-delà du seuil de l'établissement, une seconde personne doit valider."</p>
        <Selection id="voy-aide-part" libelle="Élève et payeur" valeur=part options=choix/>
        <Selection id="voy-aide-source" libelle="Source de l'aide" valeur=source options=sources/>
        <ChampTexte id="voy-aide-montant" libelle="Montant en euros (ex. 80,00)" valeur=montant requis=true inputmode="decimal"/>
        <ChampTexte id="voy-aide-motif" libelle="Motif (neutre)" valeur=motif requis=true/>
        <Bouton
            variante=Variante::Secondaire
            en_cours=ecriture.en_cours
            libelle_accessible="Accorder l'aide".to_string()
            on_click=Callback::new(move |_| {
                let Some((p, c)) = lire_part(&part.get_untracked()) else {
                    ecriture.erreur.set(Some("Choisissez l'élève et le payeur.".into()));
                    return;
                };
                let (s, mt, mo) = (source.get_untracked(), montant.get_untracked(), motif.get_untracked());
                if !montant_renseigne(&mt) || mo.trim().is_empty() {
                    ecriture.erreur.set(Some("Le montant et le motif sont obligatoires.".into()));
                    return;
                }
                // Clé d'idempotence (8 à 64 caractères) ; un second clic est déjà ignoré tant que l'écriture court.
                let cle = format!("aide-{}-{}", p.simple(), chrono::Utc::now().timestamp_micros());
                ecriture.lancer(async move {
                    let d = session::client().voyage_argent_accorder_aide(id, p, c, &s, &mt, &mo, &cle).await?;
                    Ok(if d.statut == "en_attente" {
                        "Aide au-delà du seuil : elle attend la validation d'une seconde personne.".to_string()
                    } else {
                        "Aide accordée.".to_string()
                    })
                });
            })
        >
            "Accorder l'aide"
        </Bouton>
    }
}

#[component]
fn ListeAides(
    id: Uuid,
    aides: LocalResource<Result<Vec<AideVoyage>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <h3 class="vs-section-titre">"Aides accordées"</h3>
        {move || match aides.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| aides.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => view! { <p class="voy-note">"Aucune aide."</p> }.into_any(),
            Some(Ok(v)) => {
                let annulees: Vec<Uuid> = v.iter().filter_map(|x| x.annule_id).collect();
                view! {
                    <ChampTexte id="voy-aide-motif-annul" libelle="Motif d'une annulation (obligatoire)" valeur=motif/>
                    <ul class="voy-liste">
                        {v.into_iter().map(|x| {
                            let aid = x.id;
                            let annulable = x.sens == "aide" && !annulees.contains(&aid);
                            view! {
                                <li class="voy-carte">
                                    <span>{format!("{} · {}{}", libelle_source(&x.source), euros(x.montant_centimes),
                                        if x.a_restituer { " · à restituer à sa source ou à réaffecter" } else { "" })}</span>
                                    {annulable.then(|| view! {
                                        <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                                            libelle_accessible="Annuler cette aide".to_string()
                                            on_click=Callback::new(move |_| {
                                                let m = motif.get_untracked();
                                                if m.trim().is_empty() {
                                                    ecriture.erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                                                    return;
                                                }
                                                ecriture.lancer(async move {
                                                    session::client().voyage_argent_annuler_aide(id, aid, &m).await?;
                                                    Ok("Aide annulée.".to_string())
                                                });
                                            })>
                                            "Annuler"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_montants_sont_en_euros_avec_virgule() {
        assert_eq!(euros(12_550), "125,50 €");
        assert_eq!(euros(5), "0,05 €");
        assert_eq!(euros(-1_000), "-10,00 €");
    }

    #[test]
    fn une_part_se_relit_participant_et_compte() {
        let (p, c) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(lire_part(&format!("{p}|{c}")), Some((p, c)));
        assert_eq!(lire_part("rien"), None);
    }

    #[test]
    fn un_montant_vide_est_refuse_avant_l_envoi() {
        assert!(!montant_renseigne("  "));
        assert!(montant_renseigne("125,50"));
    }
}

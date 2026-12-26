//! Argent d'un voyage, suite (socle 42, V2a, mode suivi) : avoirs proposés, reports entre enfants d'un même payeur,
//! acomptes aux prestataires et bordereaux de chèques collectés. Le serveur décide (droits, seuils, états) ; l'écran
//! transporte et affiche ses refus. Aucune facturation ici : elle reste hors d'ScolIA tant que D-034 le décide.

use ent_web_api::{
    AcompteVoyage, ApiError, AvoirVoyage, BordereauVoyage, LignePaiementVoyage, ReportVoyage,
};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::argent::{euros, lire_part, montant_renseigne, options_parts};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) fn libelle_statut_avoir(code: &str) -> &'static str {
    match code {
        "retenu" => "Retenu",
        "ecarte" => "Écarté",
        _ => "À décider",
    }
}

pub(crate) fn libelle_statut_acompte(code: &str) -> &'static str {
    match code {
        "paye" => "Payé",
        "annule" => "Annulé",
        "en_retard" => "En retard",
        "bientot" => "Bientôt dû",
        _ => "À payer",
    }
}

/// Avoirs proposés : l'organisateur retient (au montant proposé) ou écarte, toujours avec un motif.
#[component]
pub fn PanneauAvoirs(id: Uuid) -> impl IntoView {
    let l =
        LocalResource::new(move || async move { session::client().voyage_argent_avoirs(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    let motif = RwSignal::new(String::new());
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des avoirs…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => ().into_any(),
            Some(Ok(v)) => view! {
                <h3 class="vs-section-titre">"Avoirs proposés"</h3>
                <RetourEcriture ecriture=ecriture/>
                <ChampTexte id="voy-avoir-motif" libelle="Motif de votre décision (obligatoire)" valeur=motif/>
                <ul class="voy-liste">
                    {v.into_iter().map(|a| view! { <CarteAvoir id=id a=a motif=motif ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteAvoir(
    id: Uuid,
    a: AvoirVoyage,
    motif: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = a.id;
    let a_decider = a.statut == "propose";
    let propose = a.montant_propose_centimes;
    let decider = move |decision: &'static str| {
        Callback::new(move |_| {
            let m = motif.get_untracked();
            if m.trim().is_empty() {
                ecriture
                    .erreur
                    .set(Some("Indiquez le motif de la décision.".into()));
                return;
            }
            ecriture.lancer(async move {
                session::client()
                    .voyage_argent_decider_avoir(id, aid, decision, None, None, &m)
                    .await?;
                Ok(if decision == "retenu" {
                    "Avoir retenu au montant proposé."
                } else {
                    "Avoir écarté."
                }
                .to_string())
            });
        })
    };
    view! {
        <li class="voy-carte">
            <span>{format!(
                "Payé net {} · frais retenus {} · avoir proposé {} · {}",
                euros(a.paye_net_centimes), euros(a.frais_retenus_centimes), euros(propose), libelle_statut_avoir(&a.statut)
            )}</span>
            {a.montant_retenu_centimes.map(|m| view! { <span>{format!(" · retenu : {}", euros(m))}</span> })}
            {a_decider.then(|| view! {
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible="Retenir l'avoir proposé".to_string() on_click=decider("retenu")>"Retenir"</Bouton>
                <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible="Écarter l'avoir proposé".to_string() on_click=decider("ecarte")>"Écarter"</Bouton>
            })}
        </li>
    }
}

/// Reports : l'argent versé pour un enfant passe à un autre enfant du même payeur (jamais d'un payeur à un autre).
#[component]
pub fn PanneauReports(id: Uuid, lignes: Vec<LignePaiementVoyage>) -> impl IntoView {
    let l = LocalResource::new(
        move || async move { session::client().voyage_argent_reports(id).await },
    );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    let de = RwSignal::new(String::new());
    let vers = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let choix = options_parts(&lignes);
    let choix2 = choix.clone();
    view! {
        <h3 class="vs-section-titre">"Reporter un versement d'un enfant à un autre"</h3>
        <RetourEcriture ecriture=ecriture/>
        <Selection id="voy-rep-de" libelle="Depuis (enfant et payeur)" valeur=de options=choix/>
        <Selection id="voy-rep-vers" libelle="Vers (même payeur)" valeur=vers options=choix2/>
        <ChampTexte id="voy-rep-montant" libelle="Montant en euros (ex. 50,00)" valeur=montant requis=true inputmode="decimal"/>
        <ChampTexte id="voy-rep-motif" libelle="Motif" valeur=motif requis=true/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible="Reporter le versement".to_string()
            on_click=Callback::new(move |_| {
                let (Some((p1, c1)), Some((p2, c2))) = (lire_part(&de.get_untracked()), lire_part(&vers.get_untracked())) else {
                    ecriture.erreur.set(Some("Choisissez les deux enfants.".into()));
                    return;
                };
                if c1 != c2 || p1 == p2 {
                    ecriture.erreur.set(Some("Un report se fait entre deux enfants différents d'un même payeur.".into()));
                    return;
                }
                let (mt, mo) = (montant.get_untracked(), motif.get_untracked());
                if !montant_renseigne(&mt) || mo.trim().is_empty() {
                    ecriture.erreur.set(Some("Le montant et le motif sont obligatoires.".into()));
                    return;
                }
                let cle = format!("report-{}-{}", p1.simple(), chrono::Utc::now().timestamp_micros());
                ecriture.lancer(async move {
                    let d = session::client().voyage_argent_reporter(id, p1, p2, c1, &mt, &mo, &cle).await?;
                    Ok(if d.statut == "en_attente" { "Report au-delà du seuil : il attend la validation d'une seconde personne." } else { "Report effectué." }.to_string())
                });
            })>"Reporter"</Bouton>
        <ListeReports id=id l=l ecriture=ecriture/>
    }
}

#[component]
fn ListeReports(
    id: Uuid,
    l: LocalResource<Result<Vec<ReportVoyage>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        {move || match l.get() {
            Some(Ok(v)) if !v.is_empty() => {
                let annules: Vec<Uuid> = v.iter().filter_map(|x| x.annule_id).collect();
                view! {
                    <ChampTexte id="voy-rep-annul" libelle="Motif d'une annulation (obligatoire)" valeur=motif/>
                    <ul class="voy-liste">
                        {v.into_iter().map(|x| {
                            let rid = x.id;
                            let annulable = x.sens == "report" && !annules.contains(&rid);
                            view! {
                                <li class="voy-carte">
                                    <span>{format!("{} · {}{}", euros(x.montant_centimes), x.motif, if x.sens == "report" { "" } else { " (annulation)" })}</span>
                                    {annulable.then(|| view! {
                                        <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                                            libelle_accessible="Annuler ce report".to_string()
                                            on_click=Callback::new(move |_| {
                                                let m = motif.get_untracked();
                                                if m.trim().is_empty() {
                                                    ecriture.erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                                                    return;
                                                }
                                                ecriture.lancer(async move {
                                                    session::client().voyage_argent_annuler_report(id, rid, &m).await?;
                                                    Ok("Report annulé.".to_string())
                                                });
                                            })>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

/// Acomptes aux prestataires : créer, constater le paiement, annuler avec motif.
#[component]
pub fn PanneauAcomptes(id: Uuid) -> impl IntoView {
    let l =
        LocalResource::new(
            move || async move { session::client().voyage_argent_acomptes(id).await },
        );
    let prestataires = LocalResource::new(|| async { session::client().prestataires().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    let presta = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des acomptes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) => view! {
                <h3 class="vs-section-titre">"Acomptes aux prestataires"</h3>
                <RetourEcriture ecriture=ecriture/>
                {(!v.is_empty()).then(|| view! {
                    <ChampTexte id="voy-acompte-motif" libelle="Motif d'une annulation (obligatoire)" valeur=motif/>
                })}
                <ul class="voy-liste">
                    {v.into_iter().map(|a| view! { <CarteAcompte id=id a=a motif=motif ecriture=ecriture/> }).collect_view()}
                </ul>
                {move || prestataires.get().and_then(|r| r.ok()).map(|p| {
                    let choix: Vec<(String, String)> = p.into_iter().filter(|x| x.actif).map(|x| (x.id.to_string(), x.raison_sociale)).collect();
                    view! { <Selection id="voy-acompte-presta" libelle="Prestataire" valeur=presta options=choix/> }
                })}
                <ChampTexte id="voy-acompte-libelle" libelle="Libellé (ex. acompte de 30 % à la réservation)" valeur=libelle requis=true/>
                <ChampTexte id="voy-acompte-montant" libelle="Montant en euros" valeur=montant requis=true inputmode="decimal"/>
                <ChampTexte id="voy-acompte-echeance" libelle="Échéance" valeur=echeance genre="date" requis=true/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible="Prévoir l'acompte".to_string()
                    on_click=Callback::new(move |_| {
                        let Ok(pid) = presta.get_untracked().parse::<Uuid>() else {
                            ecriture.erreur.set(Some("Choisissez le prestataire.".into()));
                            return;
                        };
                        let Ok(jour) = chrono::NaiveDate::parse_from_str(echeance.get_untracked().trim(), "%Y-%m-%d") else {
                            ecriture.erreur.set(Some("Indiquez l'échéance.".into()));
                            return;
                        };
                        let (li, mt) = (libelle.get_untracked(), montant.get_untracked());
                        if li.trim().is_empty() || !montant_renseigne(&mt) {
                            ecriture.erreur.set(Some("Le libellé et le montant sont obligatoires.".into()));
                            return;
                        }
                        ecriture.lancer(async move {
                            session::client().voyage_argent_creer_acompte(id, pid, &li, &mt, jour).await?;
                            Ok("Acompte prévu.".to_string())
                        });
                    })>"Prévoir l'acompte"</Bouton>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteAcompte(
    id: Uuid,
    a: AcompteVoyage,
    motif: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = a.id;
    let a_payer = matches!(a.statut.as_str(), "a_payer" | "bientot" | "en_retard");
    let paye = a.statut == "paye";
    view! {
        <li class="voy-carte">
            <span>{format!("{} · {} · {} · échéance {} · {}", a.raison_sociale, a.libelle, euros(a.montant_centimes),
                a.echeance.format("%d/%m/%Y"), libelle_statut_acompte(&a.statut))}</span>
            {a.paye_centimes.map(|m| view! { <span>{format!(" · payé {}", euros(m))}</span> })}
            {a_payer.then(|| view! {
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible=format!("Constater le paiement de l'acompte {}", a.libelle)
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().voyage_argent_payer_acompte(id, aid, None).await?;
                            Ok("Paiement de l'acompte constaté.".to_string())
                        });
                    })>"Constater le paiement"</Bouton>
            })}
            {(a_payer || paye).then(|| view! {
                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible=format!("Annuler l'acompte {}", a.libelle)
                    on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        if m.trim().is_empty() {
                            ecriture.erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                            return;
                        }
                        ecriture.lancer(async move {
                            session::client().voyage_argent_annuler_acompte(id, aid, &m).await?;
                            Ok("Acompte annulé.".to_string())
                        });
                    })>"Annuler"</Bouton>
            })}
        </li>
    }
}

/// Bordereaux de chèques : l'organisateur les remet à l'établissement ; la comptabilité coche ce qu'elle a reçu.
#[component]
pub fn PanneauBordereaux(id: Uuid) -> impl IntoView {
    let l =
        LocalResource::new(
            move || async move { session::client().voyage_argent_bordereaux(id).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des bordereaux…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => ().into_any(),
            Some(Ok(v)) => view! {
                <h3 class="vs-section-titre">"Bordereaux de chèques"</h3>
                <RetourEcriture ecriture=ecriture/>
                {v.into_iter().map(|b| view! { <CarteBordereau id=id b=b ecriture=ecriture/> }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn CarteBordereau(id: Uuid, b: BordereauVoyage, ecriture: Ecriture) -> impl IntoView {
    let bid = b.id;
    let remis = b.remise.is_some();
    let cases: Vec<(Uuid, RwSignal<bool>, String)> = b
        .lignes
        .iter()
        .map(|x| {
            (
                x.id,
                RwSignal::new(true),
                format!(
                    "{} {} · chèque {} · {}",
                    x.eleve_prenom,
                    x.eleve_nom,
                    x.numero_cheque,
                    euros(x.montant_centimes)
                ),
            )
        })
        .collect();
    let a_cocher = cases.clone();
    let note = RwSignal::new(String::new());
    view! {
        <section class="voy-carte">
            <p>{format!("Collecte du {} : {} chèque(s), {}", b.jour_collecte.format("%d/%m/%Y"), b.nb_cheques, euros(b.total_centimes))}</p>
            {b.remise.as_ref().map(|r| view! {
                <p>{format!("Remis : {} reçu(s), {}{}", r.nb_recus, euros(r.total_recu_centimes), if r.ecart { " — écart avec le bordereau" } else { "" })}</p>
            })}
            {(!remis && b.en_attente).then(|| view! { <p class="texte-attenue">"Pas encore remis : à relancer."</p> })}
            {(!remis).then(|| view! {
                <p class="texte-attenue">"Cochez les chèques effectivement reçus ; les autres seront signalés manquants."</p>
                {cases.into_iter().map(|(cid, coche, lib)| view! {
                    <Case id=format!("voy-bord-{cid}") libelle=lib coche=coche/>
                }).collect_view()}
                <ChampTexte id=format!("voy-bord-note-{bid}") libelle="Note (facultative)" valeur=note/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours libelle_accessible="Enregistrer la remise du bordereau".to_string()
                    on_click=Callback::new(move |_| {
                        let recues: Vec<Uuid> = a_cocher.iter().filter(|c| c.1.get_untracked()).map(|c| c.0).collect();
                        let n = note.get_untracked();
                        let n = if n.trim().is_empty() { None } else { Some(n) };
                        ecriture.lancer(async move {
                            session::client().voyage_argent_remettre_bordereau(id, bid, &recues, n).await?;
                            Ok("Remise enregistrée.".to_string())
                        });
                    })>"Enregistrer la remise"</Bouton>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_statuts_se_lisent_en_clair() {
        assert_eq!(libelle_statut_avoir("propose"), "À décider");
        assert_eq!(libelle_statut_avoir("retenu"), "Retenu");
        assert_eq!(libelle_statut_acompte("paye"), "Payé");
        assert_eq!(libelle_statut_acompte("autre"), "À payer");
    }
}

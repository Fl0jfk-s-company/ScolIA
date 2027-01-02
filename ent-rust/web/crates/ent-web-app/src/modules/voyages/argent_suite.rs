//! Argent d'un voyage, suite (socle 42, V2a, mode suivi) : avoirs proposés, reports entre enfants d'un même payeur,
//! acomptes aux prestataires et bordereaux de chèques collectés. Le serveur décide (droits, seuils, états) ; l'écran
//! transporte et affiche ses refus. Aucune facturation ici : elle reste hors d'ScolIA tant que D-034 le décide.

use ent_web_api::{
    AcompteVoyage, ApiError, AvoirVoyage, BordereauVoyage, ContournementVoyage,
    LigneBordereauVoyage, LignePaiementVoyage, ReportVoyage,
};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::argent::{
    euros, lire_part, montant_renseigne, nom_de, noms_des_parts, options_parts, sans_doublon, Noms,
};
use super::argent_gestes::autorisation;
use crate::noyau::cle_envoi::CleEnvoi;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) fn libelle_statut_avoir(code: &str) -> &'static str {
    match code {
        "retenu" => "Retenu",
        "ecarte" => "Écarté",
        "a_revoir" => "À revoir (les versements ont changé)",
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

/// Un avoir se décide tant qu'il est proposé, ou à revoir parce que la situation a changé depuis.
pub(crate) fn avoir_a_decider(statut: &str) -> bool {
    matches!(statut, "propose" | "a_revoir")
}

/// Avoirs proposés : la comptabilité retient (au montant proposé) ou écarte, toujours avec un motif.
#[component]
pub fn PanneauAvoirs(id: Uuid, noms: StoredValue<Noms>, ecriture: Ecriture) -> impl IntoView {
    let l =
        LocalResource::new(move || async move { session::client().voyage_argent_avoirs(id).await });
    let motif = RwSignal::new(String::new());
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des avoirs…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => ().into_any(),
            Some(Ok(v)) => view! {
                <h3 class="vs-section-titre">"Avoirs proposés"</h3>
                <ChampTexte id="voy-avoir-motif" libelle="Motif de votre décision (obligatoire)" valeur=motif/>
                <ul class="voy-liste">
                    {v.into_iter().map(|a| view! { <CarteAvoir id=id nom=nom_de(&noms.get_value(), a.participant_id) a=a motif=motif ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteAvoir(
    id: Uuid,
    nom: String,
    a: AvoirVoyage,
    motif: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = a.id;
    let a_decider = avoir_a_decider(&a.statut);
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
                "{nom} · payé net {} · frais retenus {} · avoir proposé {} · {}",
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
pub fn PanneauReports(
    id: Uuid,
    lignes: Vec<LignePaiementVoyage>,
    ecriture: Ecriture,
) -> impl IntoView {
    let noms = StoredValue::new(noms_des_parts(&lignes));
    // Gardée tant que le report n'est pas enregistré : un nouvel essai après une coupure n'en crée pas un second.
    let cle = CleEnvoi::nouvelle();
    let envoye = StoredValue::new(None::<(Uuid, Uuid, Uuid, String, String)>);
    let l = LocalResource::new(
        move || async move { session::client().voyage_argent_reports(id).await },
    );
    let de = RwSignal::new(String::new());
    let vers = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let choix = options_parts(&lignes);
    let choix2 = choix.clone();
    view! {
        <h3 class="vs-section-titre">"Reporter un versement d'un enfant à un autre"</h3>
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
                let contenu = (p1, p2, c1, mt.clone(), mo.clone());
                if envoye.with_value(|e| e.as_ref().is_some_and(|x| *x != contenu)) {
                    cle.renouveler();
                }
                envoye.set_value(Some(contenu));
                let Some(k) = cle.courante() else {
                    ecriture.erreur.set(Some("Votre navigateur ne permet pas cet envoi : mettez-le à jour.".into()));
                    return;
                };
                ecriture.lancer(async move {
                    let d = session::client().voyage_argent_reporter(id, p1, p2, c1, &mt, &mo, &k.to_string()).await?;
                    cle.renouveler();
                    Ok(if d.statut == "en_attente" { "Report au-delà du seuil : il attend la validation d'une seconde personne." } else { "Report effectué." }.to_string())
                });
            })>"Reporter"</Bouton>
        <ListeReports id=id noms=noms l=l ecriture=ecriture/>
    }
}

#[component]
fn ListeReports(
    id: Uuid,
    noms: StoredValue<Noms>,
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
                                    <span>{format!("{} vers {} · {} · {}{}", nom_de(&noms.get_value(), x.de_participant_id), nom_de(&noms.get_value(), x.vers_participant_id), euros(x.montant_centimes), x.motif, if x.sens == "report" { "" } else { " (annulation)" })}</span>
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
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Acomptes aux prestataires : créer, constater le paiement, annuler avec motif.
#[component]
pub fn PanneauAcomptes(
    id: Uuid,
    version: RwSignal<u32>,
    /// Autorisations de seconde personne : employées au moment du geste.
    autorisations: RwSignal<Vec<ContournementVoyage>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let l =
        LocalResource::new(
            move || async move { session::client().voyage_argent_acomptes(id).await },
        );
    let prestataires = LocalResource::new(|| async { session::client().prestataires().await });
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
                {(!v.is_empty()).then(|| view! {
                    <ChampTexte id="voy-acompte-motif" libelle="Motif d'une annulation (obligatoire)" valeur=motif/>
                })}
                <ul class="voy-liste">
                    {v.into_iter().map(|a| view! { <CarteAcompte id=id a=a motif=motif autorisations=autorisations ecriture=ecriture/> }).collect_view()}
                </ul>
                {move || prestataires.get().map(|r| match r {
                    Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| prestataires.refetch())/> }.into_any(),
                    Ok(p) => {
                        let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                            .chain(p.into_iter().filter(|x| x.actif).map(|x| (x.id.to_string(), x.raison_sociale)))
                            .collect();
                        view! { <Selection id="voy-acompte-presta" libelle="Prestataire" valeur=presta options=choix/> }.into_any()
                    }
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
                        let c = autorisation(&autorisations.get_untracked(), "acompte_creer", None, Some(pid));
                        ecriture.lancer(async move {
                            sans_doublon(session::client().voyage_argent_creer_acompte(id, pid, &li, &mt, jour, c).await, version)?;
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
    autorisations: RwSignal<Vec<ContournementVoyage>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = a.id;
    let a_payer = matches!(a.statut.as_str(), "a_payer" | "bientot" | "en_retard");
    view! {
        <li class="voy-carte">
            <span>{format!("{} · {} · {} · échéance {} · {}", a.raison_sociale, a.libelle, euros(a.montant_centimes),
                a.echeance.format("%d/%m/%Y"), libelle_statut_acompte(&a.statut))}</span>
            {a.paye_centimes.map(|m| view! { <span>{format!(" · payé {}", euros(m))}</span> })}
            {a_payer.then(|| view! {
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible=format!("Constater le paiement de l'acompte {}", a.libelle)
                    on_click=Callback::new(move |_| {
                        let c = autorisation(&autorisations.get_untracked(), "acompte_payer", Some(aid), None);
                        ecriture.lancer(async move {
                            session::client().voyage_argent_payer_acompte(id, aid, None, c).await?;
                            Ok("Paiement de l'acompte constaté.".to_string())
                        });
                    })>"Constater le paiement"</Bouton>
            })}
            // Un acompte payé ne s'annule plus (le serveur le refuse).
            {a_payer.then(|| view! {
                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible=format!("Annuler l'acompte {}", a.libelle)
                    on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        if m.trim().is_empty() {
                            ecriture.erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                            return;
                        }
                        let c = autorisation(&autorisations.get_untracked(), "acompte_annuler", Some(aid), None);
                        ecriture.lancer(async move {
                            session::client().voyage_argent_annuler_acompte(id, aid, &m, c).await?;
                            Ok("Acompte annulé.".to_string())
                        });
                    })>"Annuler"</Bouton>
            })}
        </li>
    }
}

/// Bordereaux de chèques : l'organisateur les remet à l'établissement ; le secrétariat ou la comptabilité coche ce qui
/// est reçu, puis chaque chèque reçu devient le versement d'un payeur. `lignes` est vide pour qui ne voit pas les
/// paiements : la réception reste possible, le versement revient à la comptabilité.
#[component]
pub fn PanneauBordereaux(
    id: Uuid,
    lignes: Vec<LignePaiementVoyage>,
    recevoir: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let parts = StoredValue::new(lignes);
    let l =
        LocalResource::new(
            move || async move { session::client().voyage_argent_bordereaux(id).await },
        );
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des bordereaux…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => ().into_any(),
            Some(Ok(v)) => view! {
                <h3 class="vs-section-titre">"Bordereaux de chèques"</h3>
                {v.into_iter().map(|b| view! { <CarteBordereau id=id b=b parts=parts recevoir=recevoir ecriture=ecriture/> }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn CarteBordereau(
    id: Uuid,
    b: BordereauVoyage,
    parts: StoredValue<Vec<LignePaiementVoyage>>,
    recevoir: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let recus: Vec<LigneBordereauVoyage> = b
        .lignes
        .iter()
        .filter(|x| x.recue == Some(true))
        .cloned()
        .collect();
    let bid = b.id;
    let remis = b.remise.is_some();
    let cases: Vec<(Uuid, RwSignal<bool>, String)> = b
        .lignes
        .iter()
        .map(|x| {
            (
                x.id,
                // Jamais coché d'avance : une réception se constate chèque par chèque.
                RwSignal::new(false),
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
    let tout = cases.clone();
    let note = RwSignal::new(String::new());
    view! {
        <section class="voy-carte">
            <p>{format!("Collecte du {} : {} chèque(s), {}", b.jour_collecte.format("%d/%m/%Y"), b.nb_cheques, euros(b.total_centimes))}</p>
            {b.remise.as_ref().map(|r| view! {
                <p>{format!("Remis : {} reçu(s), {}{}", r.nb_recus, euros(r.total_recu_centimes), if r.ecart { " — écart avec le bordereau" } else { "" })}</p>
            })}
            {(!remis && b.en_attente).then(|| view! { <p class="texte-attenue">"Pas encore remis : à relancer."</p> })}
            {(!remis && recevoir).then(|| view! {
                <p class="texte-attenue">"Cochez les chèques effectivement reçus ; les autres seront signalés manquants."</p>
                {cases.into_iter().map(|(cid, coche, lib)| view! {
                    <Case id=format!("voy-bord-{cid}") libelle=lib coche=coche/>
                }).collect_view()}
                <Bouton variante=Variante::Discret taille=Taille::Compacte
                    on_click=Callback::new(move |_| tout.iter().for_each(|c| c.1.set(true)))>"Tout cocher"</Bouton>
                <ChampTexte id=format!("voy-bord-note-{bid}") libelle="Note (obligatoire s'il manque un chèque)" valeur=note/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours libelle_accessible="Enregistrer la remise du bordereau".to_string()
                    on_click=Callback::new(move |_| {
                        let recues: Vec<Uuid> = a_cocher.iter().filter(|c| c.1.get_untracked()).map(|c| c.0).collect();
                        let n = note.get_untracked();
                        let n = if n.trim().is_empty() { None } else { Some(n) };
                        if recues.len() < a_cocher.len() && n.is_none() {
                            ecriture.erreur.set(Some("Il manque un chèque : expliquez-le dans la note.".into()));
                            return;
                        }
                        ecriture.lancer(async move {
                            session::client().voyage_argent_remettre_bordereau(id, bid, &recues, n).await?;
                            Ok("Remise enregistrée.".to_string())
                        });
                    })>"Enregistrer la remise"</Bouton>
            })}
            {(remis && !recus.is_empty()).then(|| view! {
                <ul class="voy-liste">
                    {recus.into_iter().map(|x| {
                        let lid = x.id;
                        let payeurs = if x.pointee { Vec::new() } else { payeurs_de(&parts.get_value(), x.participant_id) };
                        view! {
                            <li>
                                <span>{format!("{} {} · chèque {} · {}{}", x.eleve_prenom, x.eleve_nom, x.numero_cheque, euros(x.montant_centimes),
                                    if x.pointee { " · versement enregistré" } else { " · versement à enregistrer" })}</span>
                                {payeurs.into_iter().map(|(compte, payeur)| view! {
                                    <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().voyage_argent_pointer_cheque(id, lid, compte).await?;
                                            Ok("Versement enregistré.".to_string())
                                        }))>
                                        {format!("Enregistrer pour {payeur}")}
                                    </Bouton>
                                }).collect_view()}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
}

/// Texte d'un montant en euros pour le serveur (`125,50`), depuis des centimes.
pub(crate) fn texte_euros(c: i64) -> String {
    format!("{},{:02}", c / 100, c % 100)
}

/// Une ligne de la saisie : (participant, numéro de chèque, montant saisi).
type LigneSaisie = (RwSignal<String>, RwSignal<String>, RwSignal<String>);

/// Le serveur n'accepte un bordereau que du porteur, pour une sortie payante en cours de collecte.
pub(crate) fn collecte_ouverte(porteur: bool, nature: &str, etat: &str) -> bool {
    porteur && nature != "obligatoire" && matches!(etat, "ouverte" | "prete" | "en_cours")
}

/// Participants dont un chèque est attendu : inscrits, jamais un désistement ni une liste d'attente.
pub(crate) fn paie_encore(etat: &str) -> bool {
    matches!(
        etat,
        "inscrit"
            | "pret"
            | "bloque"
            | "parti"
            | "absent_depart"
            | "rentre"
            | "remis"
            | "parti_seul_autorise"
    )
}

/// Nombre et total des lignes saisies (montants vides ignorés) ; `Err` au premier montant illisible.
pub(crate) fn totaux_bordereau(montants: &[String]) -> Result<(i32, i64), String> {
    let mut total = 0_i64;
    let mut n = 0_i32;
    for m in montants.iter().filter(|m| !m.trim().is_empty()) {
        total += crate::modules::finances::modele::centimes_depuis_saisie(m)?;
        n += 1;
    }
    Ok((n, total))
}

/// Saisie d'un bordereau par l'organisateur : un chèque par ligne (élève, numéro, montant) ; le nombre et le total sont
/// calculés ici puis revérifiés par le serveur. Masquée quand le réglage « collecte par l'organisateur » est coupé
/// (si l'organisateur ne peut pas lire le réglage, le serveur reste juge).
#[component]
pub fn SaisieBordereau(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let reglage =
        LocalResource::new(|| async { session::client().reglages_argent_sorties().await });
    let participants =
        LocalResource::new(move || async move { session::client().voyage_participants(id).await });
    let lignes = RwSignal::new(Vec::<LigneSaisie>::new());
    let nouvelle = move || {
        (
            RwSignal::new(String::new()),
            RwSignal::new(String::new()),
            RwSignal::new(String::new()),
        )
    };
    lignes.set(vec![nouvelle()]);
    view! {
        {move || {
            if matches!(reglage.get(), Some(Ok(r)) if !r.collecte_organisateur) {
                return ().into_any();
            }
            let p = match participants.get() {
                None => return view! { <Squelette lignes=2 libelle="Chargement des élèves…"/> }.into_any(),
                Some(Err(e)) => return view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| participants.refetch())/> }.into_any(),
                Some(Ok(p)) => p,
            };
            let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string())).chain(p.into_iter().filter(|x| paie_encore(&x.etat)).map(|x| (x.id.to_string(), format!("{} {}", x.prenom, x.nom)))).collect();
            view! {
                <h3 class="vs-section-titre">"Saisir un bordereau de chèques"</h3>
                <p class="texte-attenue">"Un chèque par ligne : l'élève concerné, le numéro du chèque et son montant. À remettre ensuite à l'établissement."</p>
                {move || lignes.get().into_iter().enumerate().map(|(i, (p, n, m))| view! {
                    <div class="voy-actions">
                        <Selection id=format!("voy-bs-p-{i}") libelle="Élève" valeur=p options=choix.clone()/>
                        <ChampTexte id=format!("voy-bs-n-{i}") libelle="Numéro du chèque" valeur=n requis=true/>
                        <ChampTexte id=format!("voy-bs-m-{i}") libelle="Montant en euros" valeur=m requis=true inputmode="decimal"/>
                    </div>
                }).collect_view()}
                <p>{move || {
                    let montants: Vec<String> = lignes.get().iter().map(|l| l.2.get()).collect();
                    match totaux_bordereau(&montants) {
                        Ok((n, t)) => format!("{n} chèque(s), total {}", euros(t)),
                        Err(m) => m,
                    }
                }}</p>
                <Bouton variante=Variante::Discret taille=Taille::Compacte
                    on_click=Callback::new(move |_| lignes.update(|v| v.push(nouvelle())))>"Ajouter un chèque"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours libelle_accessible="Enregistrer le bordereau".to_string()
                    on_click=Callback::new(move |_| {
                        let saisies: Vec<(String, String, String)> = lignes.get_untracked().iter()
                            .map(|l| (l.0.get_untracked(), l.1.get_untracked(), l.2.get_untracked()))
                            .filter(|l| !(l.1.trim().is_empty() && l.2.trim().is_empty()))
                            .collect();
                        let montants: Vec<String> = saisies.iter().map(|l| l.2.clone()).collect();
                        let (nb, total) = match totaux_bordereau(&montants) {
                            Ok(t) if t.0 > 0 => t,
                            Ok(_) => { ecriture.erreur.set(Some("Ajoutez au moins un chèque.".into())); return; }
                            Err(m) => { ecriture.erreur.set(Some(m)); return; }
                        };
                        let mut envoi = Vec::new();
                        for (p, n, m) in saisies {
                            let Ok(pid) = p.parse::<Uuid>() else {
                                ecriture.erreur.set(Some("Choisissez l'élève de chaque chèque.".into()));
                                return;
                            };
                            if n.trim().is_empty() {
                                ecriture.erreur.set(Some("Indiquez le numéro de chaque chèque.".into()));
                                return;
                            }
                            // Montant réécrit : le serveur n'accepte pas les espaces (« 1 250,50 »).
                            let montant = match crate::modules::finances::modele::centimes_depuis_saisie(&m) {
                                Ok(c) if c > 0 => texte_euros(c),
                                _ => {
                                    ecriture.erreur.set(Some(format!("Indiquez le montant du chèque {}.", n.trim())));
                                    return;
                                }
                            };
                            envoi.push((pid, n.trim().to_string(), montant));
                        }
                        ecriture.lancer(async move {
                            sans_doublon(session::client().voyage_argent_saisir_bordereau(id, nb, &texte_euros(total), &envoi).await, version)?;
                            lignes.set(vec![nouvelle()]);
                            Ok("Bordereau enregistré : il reste à le remettre à l'établissement.".to_string())
                        });
                    })>"Enregistrer le bordereau"</Bouton>
            }.into_any()
        }}
    }
}

/// Payeurs d'un participant : à qui attribuer le chèque reçu.
pub(crate) fn payeurs_de(parts: &[LignePaiementVoyage], participant: Uuid) -> Vec<(Uuid, String)> {
    parts
        .iter()
        .filter(|l| l.participant_id == participant)
        .map(|l| (l.compte_id, l.payeur.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_total_du_bordereau_suit_les_lignes() {
        let m = vec!["125,50".to_string(), "".to_string(), "74.50".to_string()];
        assert_eq!(totaux_bordereau(&m), Ok((2, 20_000)));
        assert!(totaux_bordereau(&["abc".to_string()]).is_err());
        assert_eq!(texte_euros(20_005), "200,05");
    }

    #[test]
    fn seul_l_organisateur_d_une_sortie_payante_ouverte_saisit() {
        assert!(collecte_ouverte(true, "facultative", "ouverte"));
        assert!(!collecte_ouverte(false, "facultative", "ouverte"));
        assert!(!collecte_ouverte(true, "obligatoire", "ouverte"));
        assert!(!collecte_ouverte(true, "facultative", "brouillon"));
        assert!(paie_encore("inscrit") && !paie_encore("desiste"));
    }

    #[test]
    fn un_avoir_a_revoir_se_decide_encore() {
        assert!(avoir_a_decider("propose") && avoir_a_decider("a_revoir"));
        assert!(!avoir_a_decider("retenu") && !avoir_a_decider("ecarte"));
    }

    #[test]
    fn un_cheque_se_rattache_aux_seuls_payeurs_de_l_eleve() {
        let l = |p: u128, c: u128, payeur: &str| LignePaiementVoyage {
            participant_id: Uuid::from_u128(p),
            eleve_nom: "Martin".into(),
            eleve_prenom: "Léa".into(),
            compte_id: Uuid::from_u128(c),
            payeur: payeur.into(),
            part_centimes: 10_000,
            verse_centimes: 0,
            aides_centimes: 0,
            reste_centimes: 10_000,
            retard_centimes: 0,
            etat: "a_jour".into(),
        };
        let v = [
            l(1, 11, "Foyer A"),
            l(1, 12, "Foyer B"),
            l(2, 13, "Foyer C"),
        ];
        let p = payeurs_de(&v, Uuid::from_u128(1));
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|x| x.1 != "Foyer C"));
        assert!(payeurs_de(&[], Uuid::from_u128(1)).is_empty());
    }

    #[test]
    fn les_statuts_se_lisent_en_clair() {
        assert_eq!(libelle_statut_avoir("propose"), "À décider");
        assert_eq!(libelle_statut_avoir("retenu"), "Retenu");
        assert_eq!(libelle_statut_acompte("paye"), "Payé");
        assert_eq!(libelle_statut_acompte("autre"), "À payer");
    }
}

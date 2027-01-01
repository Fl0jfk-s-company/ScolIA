//! Argent d'un voyage (socle 42, V2a) : versements, aides et situation des familles, dans la fiche du voyage.
//! Le serveur décide de tout (droit `voyages.argent`, seuils de double validation, montants) ; l'écran n'en suppose
//! aucun : les refus s'affichent tels quels. Les montants partent en texte
//! français (`125,50`), jamais en nombre.

use ent_web_api::{
    AideVoyage, ApiError, DemandeArgentVoyage, EtatArgentVoyage, LignePaiementVoyage,
    VersementVoyage,
};
use ent_web_ui::{Badge, Bouton, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::argent_gestes;
use super::argent_suite;
use crate::noyau::cle_envoi::CleEnvoi;
use crate::noyau::coquille::use_droits_moteur;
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

/// Noms des élèves par participant : versements, aides et demandes ne portent que des identifiants.
pub(crate) type Noms = Vec<(Uuid, String)>;

pub(crate) fn noms_des_parts(lignes: &[LignePaiementVoyage]) -> Noms {
    lignes
        .iter()
        .map(|l| {
            (
                l.participant_id,
                format!("{} {}", l.eleve_prenom, l.eleve_nom),
            )
        })
        .collect()
}

pub(crate) fn nom_de(noms: &Noms, participant: Uuid) -> String {
    noms.iter()
        .find(|n| n.0 == participant)
        .map_or_else(|| "Élève retiré du voyage".to_string(), |n| n.1.clone())
}

/// Création sans clé d'idempotence côté serveur : si la réponse s'est perdue, la ligne est peut-être écrite. On
/// recharge les listes au lieu d'inviter à la saisir une seconde fois.
pub(crate) fn sans_doublon<T>(
    r: Result<T, ApiError>,
    version: RwSignal<u32>,
) -> Result<T, ApiError> {
    if matches!(r, Err(ApiError::Reseau(_) | ApiError::Decodage(_))) {
        version.update(|v| *v += 1);
        return Err(ApiError::Invalide(
            "la réponse s'est perdue. Vérifiez dans la liste avant de saisir à nouveau".into(),
        ));
    }
    r
}

/// Panneau « Argent du voyage ». Les totaux (sans nom) d'abord ; le détail par famille est nominatif et chaque
/// consultation est inscrite au journal des accès : il ne se charge qu'à la demande.
#[component]
pub fn PanneauArgent(
    id: Uuid,
    /// L'organisateur suit ses bordereaux de chèques sans droit sur l'argent de l'établissement.
    porteur: bool,
    /// Il peut encore en saisir (voir [`argent_suite::collecte_ouverte`]).
    collecte: bool,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ouvert = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let etat = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_etat(id).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        {move || match etat.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de l'argent du voyage…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(e)) => view! {
                <h2 class="vs-section-titre">"Argent du voyage"</h2>
                <p class="voy-note">{phrase_etat(&e)}</p>
            }.into_any(),
        }}
        {move || {
            let argent = moteur.get().a_etablissement("voyages.argent");
            // Le secrétariat reçoit les bordereaux de chèques sans voir les paiements des familles.
            let remise = moteur.get().a_etablissement("voyages.remise");
            if !(argent || remise || porteur) {
                return ().into_any();
            }
            if !ouvert.get() {
                return view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>
                        {if argent { "Voir le détail par famille" } else { "Voir les bordereaux de chèques" }}
                    </Bouton>
                }.into_any();
            }
            view! {
                <RetourEcriture ecriture=ecriture/>
                // Hors des listes rechargées : une réponse perdue ne fait pas ressaisir tout le bordereau.
                {collecte.then(|| view! { <argent_suite::SaisieBordereau id=id version=version ecriture=ecriture/> })}
                {moteur.get().a_etablissement("voyages.autoriser").then(|| view! { <argent_gestes::PanneauNominatif id=id ecriture=ecriture/> })}
                {if argent {
                    view! { <Detail id=id version=version ecriture=ecriture/> }.into_any()
                } else {
                    view! {
                        {move || {
                            version.get();
                            view! { <argent_suite::PanneauBordereaux id=id lignes=Vec::new() recevoir=remise ecriture=ecriture/> }
                        }}
                    }.into_any()
                }}
            }.into_any()
        }}
    }
}

/// Vue nominative de la comptabilité et de la direction (droit `voyages.argent`).
#[component]
fn Detail(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let paiements = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_paiements(id).await }
    });
    let versements = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_versements(id).await }
    });
    let aides = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_aides(id).await }
    });
    let demandes = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_demandes(id).await }
    });
    let autorisations = RwSignal::new(Vec::new());
    view! {
        {move || match paiements.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du détail…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| paiements.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let noms = StoredValue::new(noms_des_parts(&l));
                view! {
                    <Situation lignes=l.clone()/>
                    <FormulaireVersement id=id lignes=l.clone() version=version ecriture=ecriture/>
                    <ListeVersements id=id noms=noms versements=versements ecriture=ecriture/>
                    <FormulaireAide id=id lignes=l.clone() ecriture=ecriture/>
                    <ListeDemandes id=id noms=noms demandes=demandes ecriture=ecriture/>
                    <ListeAides id=id noms=noms aides=aides ecriture=ecriture/>
                    <argent_suite::PanneauReports id=id lignes=l.clone() ecriture=ecriture/>
                    <argent_suite::PanneauAvoirs id=id noms=noms ecriture=ecriture/>
                    <argent_gestes::PanneauPlan id=id lignes=l.clone() ecriture=ecriture/>
                    <argent_gestes::PanneauFrais id=id lignes=l.clone() noms=noms version=version ecriture=ecriture/>
                    <argent_suite::PanneauAcomptes id=id version=version autorisations=autorisations ecriture=ecriture/>
                    <argent_gestes::PanneauContournements id=id version=version autorisations=autorisations ecriture=ecriture/>
                    <argent_gestes::PanneauExport id=id ecriture=ecriture/>
                    <argent_suite::PanneauBordereaux id=id lignes=l recevoir=true ecriture=ecriture/>
                }.into_any()
            }
        }}
    }
}

pub(crate) fn phrase_etat(e: &EtatArgentVoyage) -> String {
    if e.gratuite {
        return "Sortie gratuite : rien n'est dû.".to_string();
    }
    if e.masque {
        return "Effectif trop petit : les compteurs sont masqués.".to_string();
    }
    let mut p = format!(
        "{} payant(s) : dû {}, versé {}, reste {}. {} soldé(s), {} à jour, {} en plan, {} en retard",
        e.participants_payants,
        euros(e.du_total_centimes),
        euros(e.verse_total_centimes),
        euros(e.reste_total_centimes),
        e.soldes,
        e.a_jour,
        e.plans_en_cours,
        e.en_retard
    );
    if e.a_definir > 0 {
        p.push_str(&format!(", {} part(s) à définir", e.a_definir));
    }
    p.push('.');
    p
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
    std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(lignes.iter().map(|l| {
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
        }))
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
    version: RwSignal<u32>,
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
                    sans_doublon(session::client().voyage_argent_verser(id, p, c, &m, &mt, r).await, version)?;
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
    noms: StoredValue<Noms>,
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
                                    <span>{format!("{} · {} · {} · {}{}", nom_de(&noms.get_value(), x.participant_id), x.date_valeur.format("%d/%m/%Y"), libelle_moyen(&x.moyen), euros(x.montant_centimes),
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
    // Gardée tant que l'aide n'est pas enregistrée : un nouvel essai après une coupure n'en crée pas une seconde.
    let cle = CleEnvoi::nouvelle();
    let envoyee = StoredValue::new(None::<(Uuid, Uuid, String, String, String)>);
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
        <p class="voy-note">"N'écrivez aucun détail de situation sociale, de revenus ou de santé : un motif général suffit (« décision de la commission », « report entre frères »)."</p>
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
                let contenu = (p, c, s.clone(), mt.clone(), mo.clone());
                if envoyee.with_value(|e| e.as_ref().is_some_and(|x| *x != contenu)) {
                    cle.renouveler();
                }
                envoyee.set_value(Some(contenu));
                let Some(k) = cle.courante() else {
                    ecriture.erreur.set(Some("Votre navigateur ne permet pas cet envoi : mettez-le à jour.".into()));
                    return;
                };
                ecriture.lancer(async move {
                    let d = session::client().voyage_argent_accorder_aide(id, p, c, &s, &mt, &mo, &k.to_string()).await?;
                    cle.renouveler();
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

/// Demandes qui attendent une seconde personne : sans cette liste, une aide au-delà du seuil resterait bloquée.
#[component]
fn ListeDemandes(
    id: Uuid,
    noms: StoredValue<Noms>,
    demandes: LocalResource<Result<Vec<DemandeArgentVoyage>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        {move || match demandes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(v)) => {
                let v = demandes_ouvertes(v);
                if v.is_empty() {
                    return ().into_any();
                }
                view! {
                    <h3 class="vs-section-titre">"Demandes à valider par une seconde personne"</h3>
                    <ChampTexte id="voy-dem-motif" libelle="Motif d'un refus ou d'un retrait (obligatoire)" valeur=motif/>
                    <ul class="voy-liste">
                        {v.into_iter().map(|x| {
                            let did = x.id;
                            let expiree = x.statut == "expiree";
                            view! {
                                <li class="voy-carte">
                                    <span>{phrase_demande(&x, &noms.get_value())}</span>
                                    {(!expiree).then(|| view! {
                                        <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().voyage_argent_valider_demande(id, did).await?;
                                                Ok("Demande validée et appliquée.".to_string())
                                            }))>
                                            "Valider"
                                        </Bouton>
                                    })}
                                    <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| {
                                            let m = motif.get_untracked();
                                            if m.trim().is_empty() {
                                                ecriture.erreur.set(Some("Indiquez le motif du refus ou du retrait.".into()));
                                                return;
                                            }
                                            ecriture.lancer(async move {
                                                let s = session::client().voyage_argent_refuser_demande(id, did, &m).await?;
                                                Ok(if s == "retiree" { "Demande retirée." } else { "Demande refusée." }.to_string())
                                            });
                                        })>
                                        "Refuser ou retirer"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

pub(crate) fn demandes_ouvertes(v: Vec<DemandeArgentVoyage>) -> Vec<DemandeArgentVoyage> {
    v.into_iter()
        .filter(|d| matches!(d.statut.as_str(), "en_attente" | "expiree"))
        .collect()
}

pub(crate) fn phrase_demande(d: &DemandeArgentVoyage, noms: &Noms) -> String {
    let quoi = match d.vers_participant_id {
        Some(v) => format!("report vers {}", nom_de(noms, v)),
        None => format!(
            "aide, {}",
            libelle_source(d.source.as_deref().unwrap_or("autre"))
        ),
    };
    format!(
        "{} · {quoi} · {} · {}{}",
        nom_de(noms, d.participant_id),
        euros(d.montant_centimes),
        d.motif,
        if d.statut == "expiree" {
            " · expirée (plus de 30 jours) : à refuser ou à retirer, puis à redéposer"
        } else {
            ""
        }
    )
}

#[component]
fn ListeAides(
    id: Uuid,
    noms: StoredValue<Noms>,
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
                                    <span>{format!("{} · {} · {}{}", nom_de(&noms.get_value(), x.participant_id), libelle_source(&x.source), euros(x.montant_centimes),
                                        if x.sens != "aide" { " (annulation)" } else if x.a_restituer { " · à restituer à sa source ou à réaffecter" } else { "" })}</span>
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
    fn une_demande_en_attente_reste_visible_avec_le_nom_de_l_eleve() {
        let d = |statut: &str| DemandeArgentVoyage {
            id: Uuid::from_u128(9),
            nature: "aide".into(),
            participant_id: Uuid::from_u128(1),
            vers_participant_id: None,
            source: Some("apel".into()),
            montant_centimes: 30_000,
            motif: "participation".into(),
            demande_par_user_id: Uuid::nil(),
            statut: statut.into(),
        };
        let v = demandes_ouvertes(vec![d("appliquee"), d("en_attente"), d("refusee")]);
        assert_eq!(v.len(), 1);
        let noms = vec![(Uuid::from_u128(1), "Léa Martin".to_string())];
        assert_eq!(
            phrase_demande(&v[0], &noms),
            "Léa Martin · aide, APEL · 300,00 € · participation"
        );
        assert_eq!(nom_de(&noms, Uuid::from_u128(2)), "Élève retiré du voyage");
    }

    #[test]
    fn un_montant_vide_est_refuse_avant_l_envoi() {
        assert!(!montant_renseigne("  "));
        assert!(montant_renseigne("125,50"));
    }
}

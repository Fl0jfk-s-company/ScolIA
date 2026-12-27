//! Procédure disciplinaire (socle 13, lot D3c) : preuves de remise des pièces et demandes de saisine du conseil.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Remises à suivre | `/web/discipline/remises` | `discipline.pieces.remettre` |
//! | Demandes de saisine | `/web/discipline/saisines` | `discipline.procedures.engager` |
//!
//! Règles d'écran : la date de la remise est celle du fait constaté (l'heure du serveur à défaut, jamais celle d'un
//! clic supposé), l'état d'une remise est dit sans détour (« non réclamée », « refusée »), et la réponse à une demande
//! de saisine est motivée si elle est refusée. Le serveur contrôle les droits, la cohérence de l'état avec le mode de
//! remise (un refus exige un témoin) et le délai de réponse : l'écran montre son refus tel quel.

use ent_types::discipline_d3::{DemandeSaisineDto, ExemplaireDto, ProcedureEnCoursDto};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele_d3::{
    corps_remise, corps_reponse_saisine, date_optionnelle, libelle_etat_remise,
    libelle_mode_remise, libelle_nature_piece, options, ETATS_REMISE,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

fn ton_remise(code: &str) -> TonEtat {
    match code {
        "distribuee" | "presentee" => TonEtat::Ok,
        "avisee" | "emise" => TonEtat::Avertissement,
        "non_reclamee" | "retournee" | "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

// ═══════════════════════════════════ Remises ═══════════════════════════════════

#[component]
pub fn PageRemises() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_exemplaires_a_suivre().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Remises à suivre"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Remises à suivre".to_string()
            sous_titre="Les pièces de procédure dont la preuve de remise manque encore.".to_string()
        >
            <LienBouton href="/web/discipline/procedures" variante=Variante::Secondaire>"Procédures"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des remises…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune remise à suivre" message="Toutes les pièces émises ont leur preuve de remise."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <Bordereau exemplaires=l.clone() ecriture=ecriture/>
                <ul class="dis-personnes">
                    {l.into_iter().map(|x| view! { <LigneRemise x=x ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// Dépôt groupé des recommandés pas encore déposés : un numéro d'envoi par pli, les champs vides restent à déposer.
#[component]
fn Bordereau(exemplaires: Vec<ExemplaireDto>, ecriture: Ecriture) -> impl IntoView {
    let a_deposer: Vec<ExemplaireDto> = exemplaires
        .into_iter()
        .filter(|x| x.mode == "recommande" && x.etat == "emise" && x.bordereau_id.is_none())
        .collect();
    (!a_deposer.is_empty()).then(|| {
        let ouvert = RwSignal::new(false);
        let depose_le = RwSignal::new(String::new());
        let bureau = RwSignal::new(String::new());
        let plis: Vec<(ExemplaireDto, RwSignal<String>)> = a_deposer
            .into_iter()
            .map(|x| {
                let numero = RwSignal::new(x.numero_envoi.clone().unwrap_or_default());
                (x, numero)
            })
            .collect();
        let champs = StoredValue::new(plis.iter().map(|(x, n)| (x.id, *n)).collect::<Vec<_>>());
        let confirmer = move |_| {
            let le = match date_optionnelle(&depose_le.get()) {
                Ok(Some(d)) => d,
                _ => {
                    ecriture.erreur.set(Some("Indiquez la date du dépôt.".to_string()));
                    return;
                }
            };
            let envois: Vec<_> = champs
                .get_value()
                .into_iter()
                .filter_map(|(id, n)| {
                    let n = n.get().trim().to_string();
                    (!n.is_empty()).then_some((id, n))
                })
                .collect();
            if envois.is_empty() {
                ecriture
                    .erreur
                    .set(Some("Saisissez au moins un numéro d'envoi.".to_string()));
                return;
            }
            let b = bureau.get().trim().to_string();
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_deposer_bordereau(le, (!b.is_empty()).then_some(b.as_str()), &envois)
                    .await
                    .map(|_| format!("Bordereau enregistré : {} envoi(s).", envois.len()))
            });
        };
        view! {
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Déposer un bordereau de recommandés"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre="Bordereau de recommandés".to_string() id="rem-bordereau".to_string()>
                <ChampTexte id="rem-bord-date".to_string() libelle="Déposés le".to_string() valeur=depose_le genre="date" requis=true/>
                <ChampTexte id="rem-bord-bureau".to_string() libelle="Bureau de poste (facultatif)".to_string() valeur=bureau/>
                {plis.into_iter().map(|(x, numero)| {
                    let libelle = format!(
                        "Numéro d'envoi : {}, {}",
                        libelle_nature_piece(&x.nature),
                        x.nom.clone().unwrap_or_default()
                    );
                    view! { <ChampTexte id=format!("rem-bord-{}", x.id) libelle=libelle valeur=numero/> }
                }).collect_view()}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Enregistrer le dépôt"</Bouton>
                </div>
            </Dialogue>
        }
    })
}

#[component]
fn LigneRemise(x: ExemplaireDto, ecriture: Ecriture) -> impl IntoView {
    let id = x.id;
    let ouvert = RwSignal::new(false);
    let etat = RwSignal::new(String::new());
    let envoi = RwSignal::new(String::new());
    let confirmer = move |_| match corps_remise(&etat.get(), &envoi.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_enregistrer_remise(id, &corps)
                    .await
                    .map(|e| format!("Remise enregistrée : {}.", libelle_etat_remise(&e.etat)))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(options(ETATS_REMISE))
        .collect();
    let nom = x.nom.clone().unwrap_or_default();
    view! {
        <li class="dis-personne">
            <p>
                <strong>{libelle_nature_piece(&x.nature)}</strong>" — "{nom}" "
                <Badge libelle=libelle_etat_remise(&x.etat) ton=ton_remise(&x.etat)/>
            </p>
            <p class="texte-attenue">
                {format!("{} · émise le {}", libelle_mode_remise(&x.mode), date_heure_paris(x.emise_le))}
                {x.numero_envoi.clone().map(|n| format!(" · envoi {n}"))}
            </p>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Enregistrer la remise"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre="Enregistrer la remise".to_string() id=format!("rem-dialogue-{id}")>
                <p>"La date retenue est celle du serveur, à l'instant. La preuve (accusé, suivi) se joint depuis l'espace documents."</p>
                <Selection id=format!("rem-etat-{id}") libelle="Ce qui s'est passé".to_string() valeur=etat options=choix requis=true/>
                <ChampTexte id=format!("rem-envoi-{id}") libelle="Numéro d'envoi (facultatif)".to_string() valeur=envoi/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

// ═══════════════════════════════════ Saisines ═══════════════════════════════════

#[component]
pub fn PageSaisines() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_saisines().await }
    });
    let procedures =
        LocalResource::new(|| async { session::client().discipline_procedures_en_cours().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Demandes de saisine"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Demandes de saisine du conseil".to_string()
            sous_titre="Une demande écrite d'un membre de la communauté éducative appelle une réponse : saisir le conseil ou refuser, motif à l'appui.".to_string()
        >
            <LienBouton href="/web/discipline/procedures" variante=Variante::Secondaire>"Procédures"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des demandes de saisine…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune demande de saisine" message="Personne n'a demandé la saisine du conseil."/>
            }.into_any(),
            Some(Ok(l)) => {
                let procs = match procedures.get() {
                    Some(Ok(p)) => p,
                    _ => Vec::new(),
                };
                let procs = StoredValue::new(procs);
                view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|d| view! { <LigneSaisine d=d procedures=procs ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn LigneSaisine(
    d: DemandeSaisineDto,
    procedures: StoredValue<Vec<ProcedureEnCoursDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = d.id;
    let eleve = d.eleve_id;
    let ouvert = RwSignal::new(false);
    let procedure = RwSignal::new(String::new());
    let motivation = RwSignal::new(String::new());
    let repondue = d.reponse.is_some();
    let choix: Vec<(String, String)> = std::iter::once((
        String::new(),
        "Refuser la demande (motif obligatoire)".to_string(),
    ))
    .chain(procedures.with_value(|l| {
        l.iter()
            .filter(|p| p.eleve_id == eleve)
            .map(|p| {
                (
                    p.id.to_string(),
                    format!("Saisir le conseil : {} ({})", p.numero, p.eleve),
                )
            })
            .collect::<Vec<_>>()
    }))
    .collect();
    let confirmer = move |_| match corps_reponse_saisine(&procedure.get(), &motivation.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_repondre_saisine(id, &corps)
                    .await
                    .map(|_| "Réponse enregistrée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <li class="dis-personne">
            <p>{d.objet.clone()}</p>
            <p class="texte-attenue">
                {format!("Demandée le {} · réponse due le {}", date_heure_paris(d.demandee_le), date_longue(d.reponse_due_le))}
            </p>
            {d.reponse.clone().map(|r| view! { <p><Badge libelle=r ton=TonEtat::Neutre/></p> })}
            {d.motivation.clone().map(|m| view! { <p class="texte-attenue">{m}</p> })}
            {(!repondue).then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Répondre"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Répondre à la demande".to_string() id=format!("sai-dialogue-{id}")>
                <Selection id=format!("sai-proc-{id}") libelle="Réponse".to_string() valeur=procedure options=choix/>
                <ZoneTexte id=format!("sai-motiv-{id}") libelle="Motivation".to_string() valeur=motivation/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Répondre"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

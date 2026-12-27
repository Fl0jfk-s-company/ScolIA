//! « Mon service » (socle 6, lot P8, PRS-127, PRS-129 à PRS-131) : `/web/personnels/mon-service`. L'enseignant dépose
//! ses vœux, lit ses cours à venir, vérifie son service et signe son état. Rien sur ses collègues.
//! La gestion (`/web/personnels/service-du`) est dans [`gestion`].

pub mod gestion;
pub mod modele;

use ent_types::personnels_prevision::{
    DeposerVoeuxBody, EtatServiceDto, MaCampagneDto, MaPrevisionDto, MesVoeuxDto, MonServiceDto,
    ReservesBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau,
    Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::preparation_annee::modele::{changement, heures, lire_heures, saisie_heures};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::PREPARATION_ANNEE;
use crate::noyau::temps::{date_heure_paris, date_longue};
use crate::noyau::{session, webauthn};
use modele::{phrase_composante, phrase_etat, phrase_service, statut_etat};

#[component]
pub fn PageMonService() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Mon service"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Mon service".to_string()
            sous_titre="Mes vœux, mes cours à venir, mes heures et mon état de service.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! {
                <MesVoeux/>
                <MaPrevision/>
                <MesHeures/>
            }.into_any(),
        }}
    }
}

#[component]
fn MesVoeux() -> impl IntoView {
    let mes = LocalResource::new(|| async { session::client().mes_voeux().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mes.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match mes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos vœux…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
            Some(Ok(m)) => {
                let coordonne = !m.disciplines.is_empty();
                let choix = StoredValue::new(m.clone());
                view! {
                    {coordonne.then(|| view! {
                        <Alerte niveau=Niveau::Info titre="Vous coordonnez une discipline.">
                            <LienBouton href=PREPARATION_ANNEE.to_string() variante=Variante::Secondaire>"Lire les vœux et proposer la répartition"</LienBouton>
                        </Alerte>
                    })}
                    {m.campagnes.into_iter().map(|c| view! { <Campagne c=c choix=choix ecriture=ecriture/> }).collect_view()}
                }.into_any()
            }
        }}
    }
}

/// Une case par choix possible, cochée si elle est déjà dans ma réponse.
fn cases(
    l: &[ent_types::personnels_prevision::ReferenceDto],
    choisis: &[Uuid],
) -> Vec<(Uuid, String, RwSignal<bool>)> {
    l.iter()
        .map(|r| {
            (
                r.id,
                r.libelle.clone(),
                RwSignal::new(choisis.contains(&r.id)),
            )
        })
        .collect()
}

#[component]
fn Campagne(
    c: MaCampagneDto,
    choix: StoredValue<MesVoeuxDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let annee = c.campagne.annee_id;
    let titre_id = format!("mse-voeux-{annee}");
    let titre_h = titre_id.clone();
    let v = c.mon_voeu;
    let ids = |l: Option<&Vec<ent_types::personnels_prevision::ReferenceDto>>| {
        l.map(|l| l.iter().map(|r| r.id).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let niveaux = choix.with_value(|m| cases(&m.niveaux, &ids(v.as_ref().map(|v| &v.niveaux))));
    let matieres = choix.with_value(|m| cases(&m.matieres, &ids(v.as_ref().map(|v| &v.matieres))));
    let options = RwSignal::new(
        v.as_ref()
            .and_then(|v| v.options.clone())
            .unwrap_or_default(),
    );
    let sup = RwSignal::new(saisie_heures(
        v.as_ref().and_then(|v| v.heures_sup_acceptees),
    ));
    let commentaire = RwSignal::new(
        v.as_ref()
            .and_then(|v| v.commentaire.clone())
            .unwrap_or_default(),
    );
    let ferme = !c.campagne.ouverte;
    let desactive = Signal::derive(move || ferme);
    let (n, m) = (
        StoredValue::new(niveaux.clone()),
        StoredValue::new(matieres.clone()),
    );
    let deposer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let coches = |s: StoredValue<Vec<(Uuid, String, RwSignal<bool>)>>| {
                s.get_value()
                    .into_iter()
                    .filter(|x| x.2.get_untracked())
                    .map(|x| x.0)
                    .collect::<Vec<_>>()
            };
            let b = DeposerVoeuxBody {
                niveau_ids: coches(n),
                matiere_ids: coches(m),
                options: Some(options.get_untracked()),
                heures_sup_acceptees: lire_heures(&sup.get_untracked())
                    .map_err(|m| ApiError::Invalide(m.into()))?,
                commentaire: Some(commentaire.get_untracked()),
            };
            session::client().deposer_voeux(annee, &b).await?;
            Ok(
                "Vœux enregistrés. Vous pouvez les modifier jusqu'à la fin de la campagne."
                    .to_string(),
            )
        });
    });
    let groupe = |titre: &'static str,
                  prefixe: &'static str,
                  l: Vec<(Uuid, String, RwSignal<bool>)>| {
        view! {
            <fieldset class="vis-lectures">
                <legend>{titre}</legend>
                {l.into_iter().map(|(id, nom, coche)| view! {
                    <Case id=format!("mse-{prefixe}-{annee}-{id}") libelle=nom coche=coche desactive=desactive/>
                }).collect_view()}
            </fieldset>
        }
    };
    view! {
        <section class="rva-section" aria-labelledby=titre_id>
            <h2 id=titre_h class="vs-section-titre">{format!("Mes vœux pour {}", c.campagne.annee)}</h2>
            <p class="texte-attenue">
                {match c.campagne.ouverte {
                    true => format!("À déposer avant le {} inclus. Seules la direction et votre coordination les lisent.", date_longue(c.campagne.ouverte_au)),
                    false => format!("Campagne du {} au {}.", date_longue(c.campagne.ouverte_du), date_longue(c.campagne.ouverte_au)),
                }}
            </p>
            {c.campagne.consigne.map(|t| view! { <p class="vis-texte">{t}</p> })}
            {v.map(|v| view! { <p>{format!("Déposés le {}.", date_heure_paris(v.depose_le))}</p> })}
            <div class="vis-formulaire">
                {groupe("Niveaux souhaités", "n", niveaux)}
                {groupe("Matières souhaitées", "m", matieres)}
            </div>
            <div class="vis-formulaire">
                <ChampTexte id=format!("mse-o-{annee}") libelle="Options ou dispositifs" valeur=options desactive=desactive/>
                <ChampTexte id=format!("mse-h-{annee}") libelle="Heures supplémentaires acceptées, par semaine" valeur=sup inputmode="decimal" desactive=desactive/>
            </div>
            <ZoneTexte id=format!("mse-c-{annee}") libelle="Commentaire" valeur=commentaire desactive=desactive/>
            {(!ferme).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=deposer>"Enregistrer mes vœux"</Bouton>
            })}
        </section>
    }
}

/// Rien si aucune répartition n'est publiée pour moi.
#[component]
fn MaPrevision() -> impl IntoView {
    let p = LocalResource::new(|| async { session::client().ma_prevision().await });
    view! {
        {move || match p.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| p.refetch())/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| view! { <Prevision p=p/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Prevision(p: MaPrevisionDto) -> impl IntoView {
    let id = format!("mse-prevision-{}", p.annee_id);
    let titre_h = id.clone();
    view! {
        <section class="rva-section" aria-labelledby=id>
            <h2 id=titre_h class="vs-section-titre">{format!("Mes cours prévus en {}", p.annee)}</h2>
            <p class="texte-attenue">
                {format!("Prévisionnel, publié le {}. Peut encore changer ; les listes d'élèves viendront à la rentrée.", date_heure_paris(p.publiee_le))}
            </p>
            <ul class="rva-lignes">
                {p.cours.into_iter().map(|c| view! {
                    <li class="rva-ligne">
                        <strong>{c.libelle.clone()}</strong>
                        {c.heures_hebdo.map(|h| view! { <span class="texte-attenue">{format!(" {}", heures(h))}</span> })}
                        {changement(&c).map(|(libelle, ton)| view! { " " <Badge libelle=libelle ton=ton/> })}
                    </li>
                }).collect_view()}
            </ul>
            <p>{format!("Total : {} par semaine.", heures(p.heures))}</p>
        </section>
    }
}

#[component]
fn MesHeures() -> impl IntoView {
    let s = LocalResource::new(|| async { session::client().mon_service().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| s.refetch()));
    view! {
        <section class="rva-section" aria-labelledby="mse-heures">
            <h2 id="mse-heures" class="vs-section-titre">"Mes heures et mon état de service"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match s.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de votre service…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| s.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun service" message="Aucun cours ne vous est confié pour l'instant."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rva-lignes">
                        {l.into_iter().map(|m| view! { <Annee m=m ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Annee(m: MonServiceDto, ecriture: Ecriture) -> impl IntoView {
    let (phrase, ton) = phrase_service(&m.service);
    view! {
        <li class="rva-ligne">
            <div class="rva-ligne__tete">
                <strong>{m.annee}</strong>
                <Badge libelle=phrase ton=ton/>
            </div>
            <ul class="rva-constats">
                {m.service.obligation_hebdo.map(|o| view! { <li>{format!("Obligation : {}", heures(o))}</li> })}
                {m.service.composantes.iter().map(|c| view! { <li>{phrase_composante(c)}</li> }).collect_view()}
                <li>{format!("Cours confiés : {}", heures(m.service.attribuees))}</li>
            </ul>
            {m.service.etat.map(|e| view! { <Etat e=e ecriture=ecriture/> })}
        </li>
    }
}

/// Signature par passkey d'un état de service, pour l'agent comme pour la direction.
pub(crate) fn signer(id: Uuid, ecriture: Ecriture) {
    ecriture.lancer(async move {
        let client = session::client();
        let defi = client.etat_service_defi(id).await?;
        let preuve = webauthn::signer_defi(&defi.options)
            .await
            .map_err(|m| ApiError::Invalide(format!("passkey non validée : {m}")))?;
        client.etat_service_signer(id, defi.defi_id, preuve).await?;
        Ok("État de service signé.".to_string())
    });
}

#[component]
fn Etat(e: EtatServiceDto, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let (libelle, ton) = statut_etat(&e.statut);
    let a_signer = e.statut == "a_signer";
    let reserves = RwSignal::new(String::new());
    let inscrire = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = ReservesBody {
                reserves: reserves.get_untracked(),
            };
            session::client().etat_service_reserves(id, &b).await?;
            Ok("Réserve inscrite. Vous pouvez signer.".to_string())
        });
    });
    let deja = e.reserves.is_some();
    view! {
        <div class="rva-ligne__tete">
            <span>{format!("État de service, {}", phrase_etat(&e).to_lowercase())}</span>
            <Badge libelle=libelle ton=ton/>
        </div>
        {e.reserves.map(|r| view! { <p class="vis-texte">{format!("Votre réserve : {r}")}</p> })}
        <div class="rva-ligne__actions">
            <a class="ui-btn ui-btn--secondaire" target="_blank" rel="noopener" href=format!("/web/api/mon-service/etats/{id}/pdf")>"Lire le document (nouvel onglet)"</a>
            {a_signer.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| signer(id, ecriture))>"Signer avec ma passkey"</Bouton>
            })}
        </div>
        {(a_signer && !deja).then(|| view! {
            <details class="vis-ouvrir">
                <summary>"Ajouter une réserve avant de signer"</summary>
                <ZoneTexte id=format!("mse-r-{id}") libelle="Ma réserve" valeur=reserves aide="Une seule fois, 1 000 caractères au plus. Elle n'empêche pas de signer."/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=inscrire>"Inscrire ma réserve"</Bouton>
            </details>
        })}
    }
}
